//! A second, separate way to search: the method of geodoppler (github.com/dreamiurg/geodoppler, MIT, copyright 2026
//! Dmytro Gaivoronsky), rewritten in Rust. Every nearby flight's exact pitch curve is laid over the
//! spectrogram and the brightness under it is averaged; the brightest spot wins.
//!
//! 1. Per grid point and pass, the flights that came by at the right moment, distance and speed.
//! 2. Points where the two strongest passes both have a flight, the right time apart, and no other flight came
//!    close in between.
//! 3. Those points on a finer grid, by brightness. The first pass sets the clock; the others must keep to it.
//! 4. The other passes, each explained by a flight at that moment that fits it or by none, which adds nothing.
//!
//! Different from the original: passes come from our own detection, the model air and terrain are used, times come
//! from the exact track instead of 1 s steps, and helicopters are kept.

mod spec;

use std::collections::BTreeMap;

use rayon::prelude::*;

use super::catalog::{Catalog, MemCatalog};
use super::hypothesis::UNEXPLAINED_ID;
use super::pipeline::{Candidate, Region, SearchParams, SearchResult, SearchTiming, cell_observer, coarse_cells};
use super::score::EventScore;
use crate::audio::Audio;
use crate::dem::Dem;
use crate::events::Event;
use crate::geo::Vec3;
use crate::geo::albers::Cell;
use crate::physics::cv::{CvParams, frequency};
use crate::physics::{Atmosphere, Cpa, cpa, doppler_factors};
use crate::track::{EngineClass, Track};
use spec::{HOP_S, Spec};

/// Fit error allowed between a pass and a flight: speed (m/s), distance (share), time between two passes (s).
const SPEED: f64 = 30.0;
const SLANT: f64 = 0.45;
const OFFSET_S: f64 = 10.0;
/// Another flight closer than this share of the nearest pass would have been heard.
const SILENCE: f64 = 0.6;
/// The passes themselves last about this long either side of the closest approach (s).
const GUARD_S: f64 = 60.0;
/// Play of the first pass, and of those locked to it (s).
const SHIFT_S: f64 = 6.0;
const LOCK_S: f64 = 2.0;
const F0: f64 = 0.04;
const F0_STEPS: usize = 25;
/// Scale of the radial speed: absorbs errors in the speed of sound and the geometry.
const SCALE: f64 = 0.15;
const SCALE_STEPS: usize = 7;
/// Approaches of one flight closer in time than this are the same one.
const SAME_S: f64 = 20.0;
/// Curve scored either side of the closest approach (s).
const HALF_S: f64 = 70.0;
/// A line's multiple is scored too when at least this share as bright.
const HARMONIC: f64 = 0.35;
/// Points per pair of flights that get the scale sweep, and pairs checked against the other passes.
const PER_PAIR: usize = 8;
const TOP_PAIRS: usize = 300;
/// Points per pair of flights that get split: enough for both sides of the flight's path.
const QUARTERED: usize = 48;
/// Pairs scored between two looks at whether to stop.
const PAIRS_AT_ONCE: usize = 32;
/// Brightness below this is noise.
const FAINT: f64 = 0.1;
/// A flight that was heard matches about as well as the straight pass fitted to the sound itself. This only stops clear
/// misfits; lucky fits are left to the chance check (docs/research/geodoppler_engine_2026-12-25.md).
pub const MIN_SHARE: f64 = 0.85;
/// Leading pairs that only gave misfits before giving up. Pairs without any flight cost little and don't count.
const LEADS: usize = 3;

/// One pass as heard.
struct Heard {
    index: usize,
    f0: f64,
    v: (f64, f64),
    d: (f64, f64),
    slant: f64,
    tc: f64,
    harmonics: Vec<f64>,
    brightness: f64,
}

impl Heard {
    fn new(index: usize, e: &Event, spec: &Spec) -> Self {
        let b = &e.fit.best;
        let (t0, t1) = e.fit_span.unwrap_or((*e.ridge.t.first().unwrap_or(&0.0), *e.ridge.t.last().unwrap_or(&0.0)));
        let bright = |h: f64| line_brightness(spec, b, t0, t1, h);
        let first = bright(1.0);
        let harmonics: Vec<f64> = [1.0, 2.0, 3.0].into_iter().filter(|&h| h == 1.0 || bright(h) >= HARMONIC * first.max(FAINT)).collect();
        Heard {
            index,
            f0: b.f0,
            // Our fit knows when it is less sure than the usual error.
            v: (e.fit.v_range.0.min(b.v - SPEED), e.fit.v_range.1.max(b.v + SPEED)),
            d: (e.fit.d_range.0.min(b.d_cpa * (1.0 - SLANT)), e.fit.d_range.1.max(b.d_cpa * (1.0 + SLANT))),
            slant: b.d_cpa,
            tc: b.t_cpa_arrive,
            harmonics,
            brightness: first,
        }
    }

    fn fits(&self, c: &Cpa) -> bool {
        !c.at_track_end && (self.d.0..=self.d.1).contains(&c.slant_m) && (self.v.0..=self.v.1).contains(&c.ground_speed)
    }
}

fn line_brightness(spec: &Spec, p: &CvParams, t0: f64, t1: f64, h: f64) -> f64 {
    let n = ((t1 - t0) / HOP_S).max(1.0) as usize;
    (0..=n).map(|i| t0 + i as f64 * HOP_S).map(|t| spec.at(spec.frame(t), frequency(p, t) * h) as f64).sum::<f64>() / (n + 1) as f64
}

/// A flight (index in the catalogue) and when its closest sound arrived (UNIX s).
type Hit = (u32, f64);

/// A grid point with the flight that could explain each leading pass there.
type Point = (Cell, Vec<Hit>);

struct Ctx<'a> {
    spec: Spec,
    catalog: MemCatalog,
    heard: Vec<Heard>,
    /// Per pass, the brightness of the straight pass fitted to it.
    own: Vec<f64>,
    dem: Option<&'a Dem>,
    p: &'a SearchParams,
}

/// `p` gives the start window, air, grid and ground; its scoring settings belong to the standard engine.
/// `seen` hears how many aircraft pairings are done, of how many; when it says `false` the search stops with `None`.
pub fn locate(
    audio: &Audio,
    events: &[Event],
    tracks: Vec<Track>,
    region: Region,
    dem: Option<&Dem>,
    p: &SearchParams,
    seen: &mut dyn FnMut(usize, usize) -> bool,
) -> Option<SearchResult> {
    let spec = Spec::new(audio);
    let mut heard: Vec<Heard> = events.iter().enumerate().map(|(i, e)| Heard::new(i, e, &spec)).collect();
    heard.sort_by(|a, b| b.brightness.total_cmp(&a.brightness));
    // As in the original: too many jets high up look alike.
    let tracks = tracks.into_iter().filter(|t| t.engine != EngineClass::Jet).collect();
    let own = heard.iter().map(|h| straight(&spec, h, &events[h.index].fit.best)).collect();
    let ctx = Ctx { spec, catalog: MemCatalog::new(tracks), heard, own, dem, p };
    let cells = coarse_cells(&region, p.coarse_step_m);
    let mut out = SearchResult { cells_scored: cells.len(), timing: SearchTiming::default(), ..Default::default() };
    out.ranked = first_fit(ctx.heard.len(), |lead| {
        lead.sort_by(|&a, &b| ctx.heard[a].tc.total_cmp(&ctx.heard[b].tc));
        let mut ranked = ctx.search(&cells, lead, &mut out.hypotheses_scored, seen)?;
        // A brighter spot where one of the passes doesn't fit must not hide one where both do.
        let fits = |c: &Candidate| lead.iter().all(|&i| c.events[ctx.heard[i].index].z >= MIN_SHARE * ctx.own[i]);
        let any = ranked.iter().any(fits);
        if any {
            ranked.retain(fits);
        }
        Some((ranked, any))
    })?;
    // Reported per pass: brightness as a share of what a straight pass fitted to the sound itself has.
    let own: Vec<(usize, f64)> = ctx.heard.iter().map(|h| h.index).zip(ctx.own).collect();
    out.ranked.par_iter_mut().for_each(|c| own.iter().for_each(|&(i, o)| c.events[i].z /= o));
    Some(out)
}

/// The two brightest passes (0 and 1 of `n`) search. A wrong one among them leaves no pair or a misfit, so go down the
/// list; single passes only when no two match. `search` says what it found and whether that fits.
fn first_fit(n: usize, mut search: impl FnMut(&mut [usize]) -> Option<(Vec<Candidate>, bool)>) -> Option<Vec<Candidate>> {
    let mut best: Vec<Candidate> = Vec::new();
    let pairs = (1..n).flat_map(|b| (0..b).map(move |a| vec![a, b])).chain((0..n).map(|a| vec![a]));
    let mut misfits = 0;
    for mut lead in pairs {
        if misfits >= LEADS || (misfits > 0 && lead.len() == 1) {
            break;
        }
        let (ranked, fits) = search(&mut lead)?;
        if fits {
            return Some(ranked);
        }
        misfits += usize::from(!ranked.is_empty());
        let top = |r: &[Candidate]| r.first().map_or(f64::NEG_INFINITY, |c| c.score);
        if top(&ranked) > top(&best) {
            best = ranked;
        }
    }
    Some(best)
}

fn straight(spec: &Spec, h: &Heard, fit: &CvParams) -> f64 {
    let n = (HALF_S / HOP_S) as i64;
    let vr: Vec<f64> = (-n..=n).map(|i| fit.f0 / frequency(fit, h.tc + i as f64 * HOP_S) - 1.0).collect();
    sweep(spec, &vr, h, h.tc, (-LOCK_S, LOCK_S), FULL).0.z.max(FAINT)
}

impl Ctx<'_> {
    fn search(&self, cells: &[Cell], lead: &[usize], scored: &mut usize, seen: &mut dyn FnMut(usize, usize) -> bool) -> Option<Vec<Candidate>> {
        let mut by_pair: BTreeMap<Vec<(u32, i64)>, Vec<Point>> = BTreeMap::new();
        let found: Vec<Vec<Point>> = cells.par_iter().map(|&c| self.hits(c, lead).into_iter().map(|h| (c, h)).collect()).collect();
        for (cell, hits) in found.into_iter().flatten() {
            let key = hits.iter().map(|h| (h.0, (h.1 / 600.0).round() as i64)).collect();
            by_pair.entry(key).or_default().push((cell, hits));
        }
        let pairs: Vec<_> = by_pair.into_values().collect();
        *scored += pairs.iter().map(Vec::len).sum::<usize>();
        let of = pairs.len();
        let mut first: Vec<Vec<(Cell, Vec<Hit>, f64)>> = Vec::with_capacity(of);
        let mut pairs = pairs.into_iter();
        while first.len() < of {
            if !seen(first.len(), of) {
                return None;
            }
            let some: Vec<_> = pairs.by_ref().take(PAIRS_AT_ONCE).collect();
            first.par_extend(some.into_par_iter().map(|points| {
                // Every point quickly, then the best ones in quarters.
                let mut v = self.ranked(points, lead, ROUGH);
                v.truncate(QUARTERED);
                let quarters = v.into_iter().flat_map(|(cell, hits, _)| cell.children().map(|c| (c, hits.clone()))).collect();
                self.ranked(quarters, lead, FINE)
            }));
        }
        let mut best: Vec<Vec<Candidate>> = first
            .into_par_iter()
            .map(|v| {
                let mut c: Vec<Candidate> = v.iter().take(PER_PAIR).filter_map(|(c, hits, _)| self.score(*c, hits, lead, FULL)).collect();
                c.sort_by(|a, b| b.score.total_cmp(&a.score));
                c
            })
            .filter(|c| !c.is_empty())
            .collect();
        best.sort_by(|a, b| b[0].score.total_cmp(&a[0].score));
        best.truncate(TOP_PAIRS);
        let mut out: Vec<Candidate> = best.into_par_iter().flatten().map(|c| self.explain_rest(c, lead)).collect();
        out.sort_by(|a, b| b.score.total_cmp(&a.score));
        Some(out)
    }

    fn ranked(&self, points: Vec<Point>, lead: &[usize], how: Sweep) -> Vec<(Cell, Vec<Hit>, f64)> {
        let mut v: Vec<_> = points.into_par_iter().filter_map(|(c, hits)| self.score(c, &hits, lead, how).map(|s| (c, hits, s.score))).collect();
        v.sort_by(|a, b| b.2.total_cmp(&a.2));
        v
    }

    fn observer(&self, cell: Cell) -> (f64, f64, Vec3) {
        cell_observer(cell, self.dem, self.p)
    }

    /// Steps 1 and 2: the flights that could be the leading passes at this point.
    fn hits(&self, cell: Cell, lead: &[usize]) -> Vec<Vec<Hit>> {
        let obs = self.observer(cell).2;
        let (lo, hi) = self.p.assoc.t_start_prior;
        let first = &self.heard[lead[0]];
        let last = &self.heard[lead[lead.len() - 1]];
        let reach = lead.iter().map(|&i| self.heard[i].d.1).fold(0.0, f64::max);
        let window = (lo + first.tc - OFFSET_S, hi + last.tc + OFFSET_S);
        let near = self.approaches(obs, reach, window);
        let fits = |i: usize| near.iter().filter(move |(_, c)| self.heard[i].fits(c)).map(|(t, c)| (*t, c.t_arrive));
        let firsts = fits(lead[0]).filter(|h| (lo..=hi).contains(&(h.1 - first.tc)));
        if lead.len() == 1 {
            return firsts.map(|h| vec![h]).collect();
        }
        let quiet = SILENCE * lead.iter().map(|&i| self.heard[i].slant).fold(f64::INFINITY, f64::min);
        let gap = last.tc - first.tc;
        firsts
            .flat_map(|a| fits(lead[1]).filter(move |b| ((b.1 - a.1) - gap).abs() <= OFFSET_S && *b != a).map(move |b| (a, b)))
            .filter(|(a, b)| {
                !near.iter().any(|(t, c)| {
                    c.slant_m <= quiet && *t != a.0 && *t != b.0 && c.t_arrive > a.1 + GUARD_S && c.t_arrive < b.1 - GUARD_S
                })
            })
            .map(|(a, b)| vec![a, b])
            .collect()
    }

    /// Closest approaches within `reach` whose sound arrived in `window`.
    fn approaches(&self, obs: Vec3, reach: f64, window: (f64, f64)) -> Vec<(u32, Cpa)> {
        let atm = &self.p.atmosphere;
        let from = window.0 - reach / atm.c - 1.0;
        self.catalog
            .near(obs, reach, from, window.1)
            .iter()
            .flat_map(|n| cpa::approaches(n.track, obs, atm, reach, (from, window.1)).into_iter().map(|c| (n.index, c)))
            .filter(|(_, c)| (window.0..=window.1).contains(&c.t_arrive))
            .collect()
    }

    /// Step 3. The first pass sets the start; each later one is placed by its own flight.
    fn score(&self, cell: Cell, hits: &[Hit], lead: &[usize], how: Sweep) -> Option<Candidate> {
        let (lat, lon, obs) = self.observer(cell);
        let (lo, hi) = self.p.assoc.t_start_prior;
        let mut start = None;
        let mut events = vec![EventScore { z: 0.0, f0: 0.0, coverage: 0.0 }; self.heard.len()];
        let mut ids = vec![UNEXPLAINED_ID.to_string(); self.heard.len()];
        let mut total = 0.0;
        for (&(track, near), &i) in hits.iter().zip(lead) {
            let e = &self.heard[i];
            let track = &self.catalog.all()[track as usize];
            let arrive = self.arrival(track, obs, near)?;
            // The first pass may move only as far as the start time given allows.
            let first = || (e.tc, ((arrive - e.tc - hi).max(-SHIFT_S), (arrive - e.tc - lo).min(SHIFT_S)));
            let (at, play) = start.map_or_else(first, |s: f64| (arrive - s, (-LOCK_S, LOCK_S)));
            if play.0 > play.1 {
                return None;
            }
            let (s, shift) = sweep(&self.spec, &curve(track, obs, &self.p.atmosphere, arrive), e, at, play, how);
            // Sound is looked at in whole hops, which can be longer than the play.
            start.get_or_insert(arrive - (e.tc + shift.clamp(play.0, play.1)));
            total += s.z;
            ids[e.index].clone_from(&track.id);
            events[e.index] = s;
        }
        let unexplained = self.heard.len() - lead.len();
        Some(Candidate { cell, lat_deg: lat, lon_deg: lon, score: total, raw: total, clock: start?, track_ids: ids, events, unexplained, capped: false })
    }

    /// When the closest sound of the approach near `t` arrives here: the fine point is not the coarse one.
    fn arrival(&self, track: &Track, obs: Vec3, t: f64) -> Option<f64> {
        let atm = &self.p.atmosphere;
        cpa::approaches(track, obs, atm, f64::MAX.sqrt(), (t - 60.0, t + 30.0))
            .into_iter()
            .map(|c| c.t_arrive)
            .min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs()))
    }

    /// Step 4.
    fn explain_rest(&self, mut c: Candidate, lead: &[usize]) -> Candidate {
        let obs = self.observer(c.cell).2;
        // One flight may go by twice, but one approach is heard once.
        let mut used: Vec<(String, f64)> = Vec::new();
        for &i in lead {
            used.push((c.track_ids[self.heard[i].index].clone(), c.clock + self.heard[i].tc));
        }
        for (i, e) in self.heard.iter().enumerate() {
            if lead.contains(&i) {
                continue;
            }
            let when = c.clock + e.tc;
            let best = self
                .approaches(obs, e.d.1, (when - OFFSET_S, when + OFFSET_S))
                .into_iter()
                .filter(|(_, cpa)| e.fits(cpa))
                .filter_map(|(t, cpa)| {
                    let track = &self.catalog.all()[t as usize];
                    if used.iter().any(|(id, at)| *id == track.id && (at - cpa.t_arrive).abs() < SAME_S) {
                        return None;
                    }
                    let vr = curve(track, obs, &self.p.atmosphere, cpa.t_arrive);
                    Some((sweep(&self.spec, &vr, e, cpa.t_arrive - c.clock, (-LOCK_S, LOCK_S), FULL).0, track, cpa.t_arrive))
                })
                .max_by(|a, b| a.0.z.total_cmp(&b.0.z));
            if let Some((s, track, at)) = best.filter(|b| b.0.z >= MIN_SHARE * self.own[i]) {
                used.push((track.id.clone(), at));
                c.score += s.z;
                c.raw = c.score;
                c.unexplained -= 1;
                c.track_ids[e.index].clone_from(&track.id);
                c.events[e.index] = s;
            }
        }
        c
    }
}

/// Radial speed over the speed of sound, every hop from `HALF_S` before the closest sound to `HALF_S` after; NaN
/// where the flight was not logged.
fn curve(track: &Track, obs: Vec3, atm: &Atmosphere, arrive: f64) -> Vec<f64> {
    let n = (HALF_S / HOP_S) as i64;
    let t: Vec<f64> = (-n..=n).map(|i| arrive + i as f64 * HOP_S).collect();
    doppler_factors(track, obs, &t, atm).into_iter().map(|f| 1.0 / f - 1.0).collect()
}

/// How finely a curve is tried: how many scales, and every how many frames.
#[derive(Clone, Copy)]
struct Sweep {
    scales: usize,
    step: usize,
}
const ROUGH: Sweep = Sweep { scales: 1, step: 2 };
const FINE: Sweep = Sweep { scales: 1, step: 1 };
const FULL: Sweep = Sweep { scales: SCALE_STEPS, step: 1 };

/// Best mean brightness under the curve placed at `at` plus something in `play`, over its pitch and scale, and the shift used.
fn sweep(spec: &Spec, vr: &[f64], e: &Heard, at: f64, play: (f64, f64), how: Sweep) -> (EventScore, f64) {
    // Whole hops, or none when the play is less than one.
    let hops = (play.0 / HOP_S).ceil() as i64..=(play.1 / HOP_S).floor() as i64;
    let hops = if hops.is_empty() { 0..=0 } else { hops };
    let k0 = spec.frame(at - HALF_S);
    let spread = |i: usize, steps: usize, w: f64| if steps == 1 { 1.0 } else { 1.0 - w + 2.0 * w * i as f64 / (steps - 1) as f64 };
    let Sweep { scales, step } = how;
    let norm = 1.0 / (vr.len().div_ceil(step) * e.harmonics.len()) as f64;
    let mut best = (EventScore { z: f64::NEG_INFINITY, f0: e.f0, coverage: 0.0 }, 0.0);
    let mut line = vec![0.0; vr.len()];
    // Frequency bin of each frame and harmonic, the same for every shift.
    let mut bins: Vec<(i64, u32)> = Vec::with_capacity(vr.len() * e.harmonics.len());
    for scale in (0..scales).map(|i| spread(i, scales, SCALE)) {
        line.iter_mut().zip(vr).for_each(|(l, v)| *l = 1.0 / (1.0 + scale * v));
        for f0 in (0..F0_STEPS).map(|i| e.f0 * spread(i, F0_STEPS, F0)) {
            bins.clear();
            for &h in &e.harmonics {
                // A NaN pitch is outside the spectrogram.
                bins.extend(line.iter().enumerate().step_by(step).filter_map(|(i, l)| Some((k0 + i as i64, spec.bin(f0 * h * l)?))));
            }
            for sh in hops.clone() {
                let sum = bins.iter().map(|&(k, j)| spec.get(k + sh, j) as f64).sum::<f64>();
                if sum * norm > best.0.z {
                    best = (EventScore { z: sum * norm, f0, coverage: 1.0 }, sh as f64 * HOP_S);
                }
            }
        }
    }
    best.0.coverage = vr.iter().filter(|v| v.is_finite()).count() as f64 / vr.len() as f64;
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    type Answer<'a> = &'a dyn Fn(&[usize]) -> (Vec<Candidate>, bool);

    fn found(score: f64) -> Vec<Candidate> {
        let cell = Cell { ix: 0, iy: 0, step_m: 1 };
        vec![Candidate { cell, lat_deg: 0.0, lon_deg: 0.0, score, raw: score, clock: 0.0, track_ids: vec![], events: vec![], unexplained: 0, capped: false }]
    }

    #[test]
    fn a_misfit_of_the_brightest_passes_is_not_the_last_word() {
        let run = |n: usize, answer: Answer| {
            let mut asked = Vec::new();
            let best = first_fit(n, |l| {
                asked.push(l.to_vec());
                Some(answer(l))
            });
            (best.unwrap().first().map(|c| c.score), asked.len())
        };
        assert_eq!(run(5, &|l| if l == [1, 2] { (found(1.0), true) } else { (found(1.5), false) }), (Some(1.0), 3), "a fit beats a brighter misfit");
        assert_eq!(run(5, &|l| (found(l[1] as f64), false)), (Some(2.0), 3), "the best misfit, without trying them all");
        assert_eq!(run(3, &|l| if l == [2] { (found(1.0), true) } else { (vec![], false) }), (Some(1.0), 6), "single passes come last");
        assert_eq!(run(2, &|_| (vec![], false)), (None, 3));
        let late = |l: &[usize]| match l {
            [1, 3] => (found(1.0), true),
            [1, 2] => (found(2.0), false),
            _ => (vec![], false),
        };
        assert_eq!(run(4, &late), (Some(1.0), 5), "pairs without a flight don't use up the tries");
    }
}
