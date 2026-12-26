//! Tones of a turning aircraft. Discovery cuts a line wherever it rises, because a straight flyby can only fall, so
//! one aircraft that turns within earshot leaves several pieces, each fitted as its own straight pass with a wrong
//! time and distance. Pieces that carry on from one another are joined back into one tone here. The search then
//! compares the whole tone with each flight's logged path (`search::path`) and uses no straight fit.

use super::candidate::{Cand, measure};
use super::comb::harmonic_shift;
use super::ends::without_faint_ends;
use super::merge::{ridge_of, union_base};
use super::refine::refined_ridge;
use super::stats::quantile;
use super::{DiscoverParams, Dropped, Event};
use crate::audio::{IfRefiner, LogSpectrogram};

/// A piece may start this long after (or before) the previous one ends.
const MAX_GAP_S: f64 = 4.0;
const MAX_OVERLAP_S: f64 = 2.0;
/// Seconds of each end that say where the line is heading.
const END_S: f64 = 3.0;
/// Largest pitch step between two pieces, in log bins, and what each second of gap adds.
const MAX_STEP_BINS: f64 = 1.5;
const STEP_BINS_PER_S: f64 = 0.75;
/// The same line is preferred to a jump between overtones by this many bins.
const OVERTONE_BINS: f64 = 0.75;
const RATIOS: [f64; 7] = [1.0, 2.0, 0.5, 1.5, 2.0 / 3.0, 3.0, 1.0 / 3.0];

type Judged = (Cand, Result<Event, Dropped>);

/// Replaces each run of joined pieces with one event. A run needs at least one piece that is a pass by itself, so a
/// steady hum or an engine that never passes is not promoted.
pub(super) fn join_turns(mut all: Vec<Judged>, spec: &LogSpectrogram, refiner: Option<&IfRefiner>, p: &DiscoverParams) -> Vec<Judged> {
    let joined: Vec<(Vec<usize>, Judged)> = chains(&all, spec, p)
        .into_iter()
        .filter_map(|run| {
            let j = join(&run.iter().map(|&i| &all[i]).collect::<Vec<_>>(), spec, refiner, p)?;
            Some((run, j))
        })
        .collect();
    let mut gone = vec![false; all.len()];
    joined.iter().flat_map(|(run, _)| run).for_each(|&i| gone[i] = true);
    let mut it = gone.into_iter();
    all.retain(|_| !it.next().unwrap_or(false));
    all.extend(joined.into_iter().map(|(_, j)| j));
    all
}

/// Level (bins) and slope (bins/s) of a fundamental at one end, at time `t` (s).
fn end_line(spec: &LogSpectrogram, c: &Cand, last: bool) -> (f64, f64, f64) {
    let n = ((END_S / spec.dt).round() as usize).clamp(4, c.fund_hz.len().max(4)).min(c.fund_hz.len());
    let i0 = if last { c.fund_hz.len() - n } else { 0 };
    let pts: Vec<(f64, f64)> = (i0..i0 + n).map(|i| (spec.time_of(c.start + i), spec.bin_of(c.fund_hz[i]))).collect();
    let half = n / 2;
    let mid = |q: &[(f64, f64)]| {
        let (t, y): (Vec<f64>, Vec<f64>) = q.iter().copied().unzip();
        (quantile(&t, 0.5), quantile(&y, 0.5))
    };
    let ((ta, ya), (tb, yb)) = (mid(&pts[..half.max(1)]), mid(&pts[half.min(n - 1)..]));
    let slope = if tb > ta { (yb - ya) / (tb - ta) } else { 0.0 };
    (0.5 * (ta + tb), 0.5 * (ya + yb), slope)
}

/// Pitch step (bins) between the end of `a` and the start of `b`, if one can carry on from the other.
fn step(spec: &LogSpectrogram, a: &Cand, b: &Cand) -> Option<f64> {
    let gap = (b.start as f64 - a.end() as f64) * spec.dt;
    if !(-MAX_OVERLAP_S..=MAX_GAP_S).contains(&gap) || b.end() <= a.end() || b.start <= a.start {
        return None;
    }
    let ((ta, ya, sa), (tb, yb, sb)) = (end_line(spec, a, true), end_line(spec, b, false));
    let t = 0.5 * (spec.time_of(a.end()) + spec.time_of(b.start));
    let d = ya + sa * (t - ta) - (yb + sb * (t - tb));
    let miss = RATIOS
        .iter()
        .map(|&r| (d - harmonic_shift(spec.bins_per_octave, r)).abs() + if r == 1.0 { 0.0 } else { OVERTONE_BINS })
        .fold(f64::INFINITY, f64::min);
    (miss <= MAX_STEP_BINS + STEP_BINS_PER_S * gap.abs()).then_some(miss)
}

/// Runs of two or more pieces, each the closest continuation of the one before.
fn chains(all: &[Judged], spec: &LogSpectrogram, p: &DiscoverParams) -> Vec<Vec<usize>> {
    let usable: Vec<usize> = (0..all.len())
        .filter(|&i| !all[i].0.fund_hz.is_empty() && all[i].0.score >= p.min_snr && !matches!(all[i].1, Err(Dropped::TooFaint(_) | Dropped::SameSource)))
        .collect();
    let mut links: Vec<(f64, usize, usize)> = usable
        .iter()
        .flat_map(|&i| usable.iter().map(move |&j| (i, j)))
        .filter(|(i, j)| i != j)
        .filter_map(|(i, j)| step(spec, &all[i].0, &all[j].0).map(|m| (m, i, j)))
        .collect();
    links.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut next, mut prev) = (vec![None; all.len()], vec![None; all.len()]);
    for (_, i, j) in links {
        if next[i].is_none() && prev[j].is_none() {
            (next[i], prev[j]) = (Some(j), Some(i));
        }
    }
    usable
        .into_iter()
        .filter(|&i| prev[i].is_none() && next[i].is_some())
        .map(|i| std::iter::successors(Some(i), |&k| next[k]).collect())
        .collect()
}

fn join(run: &[&Judged], spec: &LogSpectrogram, refiner: Option<&IfRefiner>, p: &DiscoverParams) -> Option<Judged> {
    let (lead, pass) = run
        .iter()
        .enumerate()
        .filter_map(|(i, (_, e))| e.as_ref().ok().map(|e| (i, e)))
        .max_by(|a, b| a.1.pass_p.total_cmp(&b.1.pass_p))?;
    // Outwards from the best piece, each neighbour moved onto its fundamental.
    let mut whole = run[lead].0.clone();
    for i in (lead + 1..run.len()).chain((0..lead).rev()) {
        let c = &run[i].0;
        let (a, b) = if i > lead { (&whole, c) } else { (c, &whole) };
        let ((ta, ya, sa), (tb, yb, sb)) = (end_line(spec, a, true), end_line(spec, b, false));
        let t = 0.5 * (spec.time_of(a.end()) + spec.time_of(b.start));
        let d = ya + sa * (t - ta) - (yb + sb * (t - tb));
        let d = if i > lead { d } else { -d };
        let shift = RATIOS.map(|r| harmonic_shift(spec.bins_per_octave, r)).into_iter().min_by(|x, y| (x - d).abs().total_cmp(&(y - d).abs()))?;
        let (start, base) = union_base(&whole, c, shift as f32);
        let (fund_hz, peak_z) = measure(spec, start, &base, &whole.harmonics, whole.strongest);
        whole = Cand { start, base, fund_hz, peak_z, ..whole };
    }
    whole.score = run.iter().map(|(c, _)| c.score.powi(2) * c.base.len() as f64).sum::<f64>().sqrt()
        / (run.iter().map(|(c, _)| c.base.len()).max()? as f64).sqrt();
    whole = without_faint_ends(spec, &whole, p).unwrap_or(whole);
    let ridge = match refiner {
        Some(r) => refined_ridge(spec, &whole, r),
        None => ridge_of(spec, &whole, whole.strongest as f64),
    };
    let swing = (quantile(&ridge.f_hz, 0.95) / quantile(&ridge.f_hz, 0.05)).ln();
    if swing < p.min_drop {
        return None;
    }
    let span = (*pass.ridge.t.first()?, *pass.ridge.t.last()?);
    let e = Event { ridge, snr: whole.score, fit_span: Some(span), ..pass.clone() };
    Some((whole, Ok(e)))
}
