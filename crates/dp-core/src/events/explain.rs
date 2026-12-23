//! Discovery with its working shown, and events from curves a person drew. `trace` runs the same steps as
//! `discover_refined` and keeps what each one produced.

use super::candidate::{Cand, analyze};
use super::comb::{Comb, harmonic_shift};
use super::discover::{check_shape, confident, event, join, judge, number, peel_tracks};
use super::fit::{cv_freq, fit_cv_with};
use super::merge::ridge_of;
use super::refine::refined_ridge;
use super::stats::quantile;
use super::{DiscoverConfig, DiscoverParams, Dropped, Event, Ridge};
use crate::audio::{Audio, IfRefiner, LogSpectrogram};

/// A line on the picture, at its strongest harmonic.
#[derive(Clone, Debug)]
pub struct Line {
    pub ridge: Ridge,
    pub score: f64,
}

pub struct Trace {
    /// Overtones stacked onto their fundamental: the image the tracker follows.
    pub stacked: LogSpectrogram,
    /// Every piece the tracker followed.
    pub pieces: Vec<Line>,
    /// Lines that turned out not to be a pass, strongest first.
    pub dropped: Vec<(Line, Dropped)>,
    /// Identical to `discover_refined`.
    pub events: Vec<Event>,
}

fn line(spec: &LogSpectrogram, c: &Cand) -> Line {
    Line { ridge: ridge_of(spec, c, c.strongest as f64), score: c.score }
}

pub fn trace(audio: &Audio, spec: &LogSpectrogram, cfg: &DiscoverConfig) -> Trace {
    let p = &cfg.params;
    if spec.n_t < 8 || spec.n_f < 8 {
        return Trace { stacked: spec.clone(), pieces: vec![], dropped: vec![], events: vec![] };
    }
    let clamped: Vec<f32> = spec.data.iter().map(|x| x.clamp(-2.0, 6.0)).collect();
    let stacked = Comb::new(spec.bins_per_octave, p.harmonics, spec.n_f).image(&clamped, spec.n_t);
    let refiner = IfRefiner::new(audio, cfg.front.f_max, &cfg.front.wins_s);
    let cands = peel_tracks(spec, p);
    let pieces = cands.iter().map(|c| line(spec, c)).collect();
    let (mut dropped, mut events) = (Vec::new(), Vec::new());
    for (c, e) in judge(spec, join(cands, spec, p), Some(&refiner), p) {
        match e {
            Ok(e) => events.push(e),
            Err(why) => dropped.push((line(spec, &c), why)),
        }
    }
    dropped.sort_by(|a, b| b.0.score.total_cmp(&a.0.score));
    Trace { stacked: LogSpectrogram { data: stacked, ..spec.clone() }, pieces, dropped, events: number(events) }
}

/// Bins either side of a drawn curve that snapping searches (about a tone and a half at 96 bins per octave).
const SNAP_BINS: usize = 12;
const FOLLOW_BINS: usize = 4;
/// Cost per bin of moving off the curve between frames, in z.
const FOLLOW_BEND: f32 = 1.5;
/// Shortest curve that has a shape to fit.
pub const MIN_DRAWN_S: f64 = 3.0;

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum DrawError {
    #[error("Draw a longer curve: it needs to cover at least {MIN_DRAWN_S} seconds of the recording.")]
    TooShort,
    #[error("Part of the curve is outside the pitch range being analysed.")]
    OutOfRange,
    #[error("No flyby shape fits that curve. A passing aircraft starts high and ends lower.")]
    NoFit,
}

/// An event from a curve drawn over `spec`: `points` are (s, Hz) along any one visible line. With `snap` the curve
/// is moved onto the strongest line near it and re-measured; without, it is used as drawn. The second value is the
/// test it would have failed, had the engine traced it.
pub fn event_from_curve(
    audio: &Audio,
    spec: &LogSpectrogram,
    cfg: &DiscoverConfig,
    points: &[[f64; 2]],
    snap: bool,
) -> Result<(Event, Option<Dropped>), DrawError> {
    let p = &cfg.params;
    let (start, mut bins) = on_grid(spec, points)?;
    if snap {
        slide_flyby(spec, start, &mut bins, p);
        follow_line(spec, start, &mut bins);
    }
    let frames = bins.len();
    let drawn = Ridge {
        t: (0..frames).map(|i| spec.time_of(start + i)).collect(),
        f_hz: bins.iter().map(|&b| spec.freq_of(b as f64)).collect(),
        snr: (0..frames).map(|i| at(spec, start + i, bins[i])).collect(),
    };
    let cand = analyze(spec, start, &bins, p).map(|c| on_drawn_harmonic(spec, c, &drawn));
    let e = match cand {
        Some(c) => {
            let ridge = if snap { refined_ridge(spec, &c, &IfRefiner::new(audio, cfg.front.f_max, &cfg.front.wins_s)) } else { drawn };
            let kept = if snap { confident(&ridge) } else { ridge.clone() };
            let fit = fit_cv_with(&kept, p.c, &p.fit);
            event(ridge, fit, &c)
        }
        // Nothing stands out along the curve; take the person's word for it.
        None => {
            let fit = fit_cv_with(&drawn, p.c, &p.fit);
            let c = Cand { start, base: bins, harmonics: vec![1], strongest: 1, score: 0.0, fund_hz: vec![], peak_z: vec![] };
            event(drawn, fit, &c)
        }
    };
    let b = &e.fit.best;
    if !(e.fit.rmse_hz.is_finite() && b.f0.is_finite() && b.v.is_finite() && b.d_cpa.is_finite()) || b.v < 1.0 {
        return Err(DrawError::NoFit);
    }
    let failed = engine_objection(&e, p);
    Ok((e, failed))
}

fn engine_objection(e: &Event, p: &DiscoverParams) -> Option<Dropped> {
    let len = e.ridge.t.last()? - e.ridge.t.first()?;
    if len < p.min_duration_s {
        return Some(Dropped::TooShort(len));
    }
    if e.snr < p.min_snr {
        return Some(Dropped::TooFaint(e.snr));
    }
    check_shape(&e.ridge, &e.fit, p).err()
}

fn at(spec: &LogSpectrogram, frame: usize, bin: f32) -> f32 {
    spec.row(frame).get(bin.round().max(0.0) as usize).copied().unwrap_or(0.0)
}

/// The drawn curve as one log-frequency bin per frame, straight between points.
fn on_grid(spec: &LogSpectrogram, points: &[[f64; 2]]) -> Result<(usize, Vec<f32>), DrawError> {
    let mut pts: Vec<[f64; 2]> = points.iter().copied().filter(|q| q[0].is_finite() && q[1].is_finite() && q[1] > 0.0).collect();
    pts.sort_by(|a, b| a[0].total_cmp(&b[0]));
    pts.dedup_by(|a, b| a[0] == b[0]);
    let (Some(first), Some(last)) = (pts.first(), pts.last()) else { return Err(DrawError::TooShort) };
    let lo = spec.frame_of(first[0]).ceil().max(0.0) as usize;
    let hi = (spec.frame_of(last[0]).floor().max(0.0) as usize).min(spec.n_t.saturating_sub(1));
    if hi <= lo || (hi - lo) as f64 * spec.dt < MIN_DRAWN_S {
        return Err(DrawError::TooShort);
    }
    let mut k = 0;
    let bins: Vec<f32> = (lo..=hi)
        .map(|f| {
            let t = spec.time_of(f);
            while k + 2 < pts.len() && pts[k + 1][0] < t {
                k += 1;
            }
            let (a, b) = (pts[k], pts[k + 1]);
            let w = ((t - a[0]) / (b[0] - a[0])).clamp(0.0, 1.0);
            (spec.bin_of(a[1]) * (1.0 - w) + spec.bin_of(b[1]) * w) as f32
        })
        .collect();
    let inside = |b: &f32| *b >= 1.0 && *b <= spec.n_f as f32 - 2.0;
    if bins.iter().all(inside) { Ok((lo, bins)) } else { Err(DrawError::OutOfRange) }
}

/// A flyby as the bins it levels off at before and after, the time of closest approach and ln(distance): moving one
/// of these moves one part of the curve.
type Flyby = [f64; 4];

fn flyby_bins(spec: &LogSpectrogram, c: f64, q: &Flyby, t: impl Iterator<Item = f64>) -> Vec<f32> {
    let (hi, lo) = (spec.freq_of(q[0]), spec.freq_of(q[1]));
    let v = c * (hi - lo) / (hi + lo);
    let f0 = hi * (c - v) / c;
    t.map(|t| spec.bin_of(cv_freq(f0, v, q[3].exp(), q[2], c, t)) as f32).collect()
}

/// Moves `bins` onto the flyby curve, among those near it, that has the most sound along it. A whole curve is
/// matched at once, so faint stretches follow from loud ones.
fn slide_flyby(spec: &LogSpectrogram, start: usize, bins: &mut [f32], p: &DiscoverParams) {
    let t = || (start..start + bins.len()).map(|i| spec.time_of(i));
    let f_hz = bins.iter().map(|&b| spec.freq_of(b as f64)).collect();
    let b = fit_cv_with(&Ridge { t: t().collect(), f_hz, snr: vec![1.0; bins.len()] }, p.c, &p.fit.point_only()).best;
    let first: Flyby = [spec.bin_of(b.f0 * p.c / (p.c - b.v)), spec.bin_of(b.f0 * p.c / (p.c + b.v)), b.t_cpa_arrive, b.d_cpa.ln()];
    if !first.iter().all(|x| x.is_finite()) {
        return;
    }
    let far = 1.5 * SNAP_BINS as f32;
    let loudness = |q: &Flyby, pool: i32| -> f32 {
        if q[0] <= q[1] + 1.0 {
            return f32::MIN;
        }
        let along = flyby_bins(spec, p.c, q, t());
        let mut sum = 0.0;
        for (i, (&x, &drawn)) in along.iter().zip(bins.iter()).enumerate() {
            if !x.is_finite() || (x - drawn).abs() > far {
                return f32::MIN;
            }
            sum += (-pool..=pool).map(|k| at(spec, start + i, x + k as f32)).fold(f32::MIN, f32::max).clamp(-2.0, 6.0);
        }
        sum
    };
    let shifts = || (-(SNAP_BINS as i32)..=SNAP_BINS as i32).step_by(3).map(f64::from);
    let mut best = (loudness(&first, 1), first);
    for (hi, lo) in shifts().flat_map(|a| shifts().map(move |b| (a, b))) {
        for dt in [-4.0, 0.0, 4.0] {
            for dd in [-0.5, 0.0, 0.5] {
                let q = [first[0] + hi, first[1] + lo, first[2] + dt, first[3] + dd];
                let s = loudness(&q, 1);
                if s > best.0 {
                    best = (s, q);
                }
            }
        }
    }
    let mut step = [2.0, 2.0, 2.0, 0.25];
    let mut q = (loudness(&best.1, 0), best.1);
    for _ in 0..6 {
        loop {
            let tries = (0..4).flat_map(|k| [1.0, -1.0].map(|s| (k, s)));
            let next = tries.map(|(k, s)| { let mut r = q.1; r[k] += s * step[k]; (loudness(&r, 0), r) }).max_by(|a, b| a.0.total_cmp(&b.0));
            match next {
                Some(n) if n.0 > q.0 => q = n,
                _ => break,
            }
        }
        step.iter_mut().for_each(|s| *s *= 0.5);
    }
    if q.0 > f32::MIN {
        let along = flyby_bins(spec, p.c, &q.1, t());
        bins.iter_mut().zip(along).for_each(|(b, x)| *b = x.clamp(1.0, spec.n_f as f32 - 2.0));
    }
}

/// Real flights aren't quite straight: the brightest path (Viterbi) within a few bins that doesn't jump about.
fn follow_line(spec: &LogSpectrogram, start: usize, bins: &mut [f32]) {
    let w = 2 * FOLLOW_BINS + 1;
    let off = |k: usize| k as f32 - FOLLOW_BINS as f32;
    let mut v = vec![0f32; w];
    let mut back: Vec<Vec<usize>> = Vec::with_capacity(bins.len());
    for (i, &b) in bins.iter().enumerate() {
        let (mut next, mut from) = (vec![0f32; w], vec![0usize; w]);
        for k in 0..w {
            let reach = k.saturating_sub(3)..(k + 4).min(w);
            let best = reach.map(|j| (j, v[j] - FOLLOW_BEND * j.abs_diff(k) as f32)).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((k, v[k]));
            // The slight pull to the centre decides between equals: stay where it was drawn.
            next[k] = best.1 + at(spec, start + i, b + off(k)).clamp(-2.0, 6.0) - 0.03 * off(k).abs();
            from[k] = best.0;
        }
        v = next;
        back.push(from);
    }
    let mut k = (0..w).max_by(|&a, &b| v[a].total_cmp(&v[b])).unwrap_or(FOLLOW_BINS);
    for i in (0..bins.len()).rev() {
        bins[i] = (bins[i] + off(k)).clamp(1.0, spec.n_f as f32 - 2.0);
        k = back[i][k];
    }
}

/// Keeps the ridge on the overtone that was drawn, when that is one of those found.
fn on_drawn_harmonic(spec: &LogSpectrogram, mut c: Cand, drawn: &Ridge) -> Cand {
    let ratios: Vec<f64> = drawn.f_hz.iter().zip(&c.fund_hz).map(|(d, f)| d / f).collect();
    let r = quantile(&ratios, 0.5);
    let near = |h: u32| (harmonic_shift(spec.bins_per_octave, r / h as f64)).abs() <= 2.0;
    if let Some(&h) = c.harmonics.iter().find(|&&h| near(h)) {
        c.strongest = h;
    }
    c
}
