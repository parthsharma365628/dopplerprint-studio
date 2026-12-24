//! Matching a whole traced tone against a flight's logged path, turns and all. No straight flyby is assumed: for one
//! microphone position the path gives the Doppler factor at every moment, and what is left after dividing it out
//! must be a nearly steady engine note. The start time is scanned over the prior, and the best few start times go
//! on to be scored on the spectrogram (`score`), which is what decides.
//!
//! The idea of fitting each traced tone to real tracks with its rest pitch profiled out, and of capping what any one
//! stretch can cost, follows Jackychen8/prop-geolocate (MIT); no code is shared.

use super::hypothesis::Admit;
use crate::events::Ridge;
use crate::geo::Vec3;
use crate::physics::{Atmosphere, emission};
use crate::track::Track;

/// Spacing (s) of start times and of the path's sampled Doppler curve.
const STEP_S: f64 = 1.0;
/// Most points of the tone compared; longer tones are thinned.
const MAX_POINTS: usize = 90;
/// Loose pitch noise (log2 Hz, 0.6 %): only clear misfits are dropped here.
const SIGMA_LOG2: f64 = 0.0087;
/// Largest cost of one point, in half-squares of `SIGMA_LOG2`; an unheard stretch of path costs the same.
const CAP: f64 = 7.0;
/// A start time is dropped when its mean cost per point exceeds this.
const MAX_MEAN: f64 = 3.5;
/// The path must cover this share of the tone.
const MIN_COVER: f64 = 0.6;
/// Start times kept per flight, and how far apart (s) they must be.
const KEEP: usize = 2;
const APART_S: f64 = 6.0;
/// Room (log2) around the engine note the match implies.
const F0_ROOM: f64 = 0.012;
const F0_MAX_SPREAD: f64 = 0.06;

/// `ridge` as (s, log2 Hz) every whole second, moved down `h` harmonics.
pub fn tone(ridge: &Ridge, h: f64) -> Vec<[f64; 2]> {
    let Some(&t0) = ridge.t.first() else { return Vec::new() };
    let mut out: Vec<[f64; 2]> = Vec::new();
    let mut i = 0;
    while i < ridge.t.len() {
        let k = ((ridge.t[i] - t0) / STEP_S).floor();
        let end = (i..ridge.t.len()).find(|&j| ((ridge.t[j] - t0) / STEP_S).floor() > k).unwrap_or(ridge.t.len());
        let mut f: Vec<f64> = ridge.f_hz[i..end].iter().map(|f| (f / h).log2()).filter(|y| y.is_finite()).collect();
        if !f.is_empty() {
            f.sort_by(f64::total_cmp);
            out.push([t0 + (k + 0.5) * STEP_S, f[f.len() / 2]]);
        }
        i = end;
    }
    out
}

/// One start time at which a flight's path explains the tone.
#[derive(Clone, Copy, Debug)]
pub struct PathMatch {
    /// Mean cost per point, 0 (perfect) to `CAP`.
    pub cost: f64,
    pub admit: Admit,
}

/// The best start times within `prior` for `track` heard at `obs`; empty when none fits even loosely.
pub fn matches(tone: &[[f64; 2]], track: &Track, obs: Vec3, atm: &Atmosphere, prior: (f64, f64), reach_m: f64) -> Vec<PathMatch> {
    let (Some(first), Some(last)) = (tone.first(), tone.last()) else { return Vec::new() };
    let late = reach_m / atm.c;
    // Start times at which the path can overlap the tone at all.
    let (lo, hi) = (prior.0.max(track.t_start() - last[0]), prior.1.min(track.t_end() + late - first[0]));
    if hi < lo {
        return Vec::new();
    }
    let n_k = ((hi - lo) / STEP_S).ceil() as usize + 1;
    let n_g = n_k + ((last[0] - first[0]) / STEP_S).ceil() as usize + 1;
    let times: Vec<f64> = (0..n_g).map(|j| lo + first[0] + j as f64 * STEP_S).collect();
    let g: Vec<f64> = emission::emissions(track, obs, &times, atm)
        .map(|e| e.filter(|e| e.range_m <= reach_m).map_or(f64::NAN, |e| e.factor.log2()))
        .collect();
    let thin = tone.len().div_ceil(MAX_POINTS);
    let pts: Vec<(usize, f64)> = tone.iter().step_by(thin).map(|p| (((p[0] - first[0]) / STEP_S).round() as usize, p[1])).collect();
    let mut left = Vec::with_capacity(pts.len());
    let mut costs: Vec<(f64, usize)> = (0..n_k)
        .filter_map(|k| {
            let cost = cost_at(&g[k..], &pts, &mut left)?;
            (cost <= MAX_MEAN).then_some((cost, k))
        })
        .collect();
    costs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut kept: Vec<(f64, usize)> = Vec::new();
    for c in costs {
        if kept.len() == KEEP {
            break;
        }
        if kept.iter().all(|k| (k.1.abs_diff(c.1)) as f64 * STEP_S >= APART_S) {
            kept.push(c);
        }
    }
    kept.into_iter()
        .map(|(cost, k)| {
            residuals(&g[k..], &pts, &mut left);
            left.sort_by(f64::total_cmp);
            let q = |p: f64| left[((left.len() - 1) as f64 * p).round() as usize];
            let mid = q(0.5);
            let range = (q(0.05).max(mid - F0_MAX_SPREAD) - F0_ROOM, q(0.95).min(mid + F0_MAX_SPREAD) + F0_ROOM);
            let admit = Admit { clock: lo + k as f64 * STEP_S, tau_s: 0.0, cost_z: 0.0, f0_range: Some((range.0.exp2(), range.1.exp2())) };
            PathMatch { cost, admit }
        })
        .collect()
}

/// The engine note (log2 Hz) each heard point implies.
fn residuals(g: &[f64], pts: &[(usize, f64)], left: &mut Vec<f64>) {
    left.clear();
    left.extend(pts.iter().filter_map(|&(j, y)| g.get(j).filter(|x| x.is_finite()).map(|x| y - x)));
}

fn cost_at(g: &[f64], pts: &[(usize, f64)], left: &mut Vec<f64>) -> Option<f64> {
    residuals(g, pts, left);
    if (left.len() as f64) < MIN_COVER * pts.len() as f64 || left.is_empty() {
        return None;
    }
    let mid = left.len() / 2;
    let m = *left.select_nth_unstable_by(mid, f64::total_cmp).1;
    let sum: f64 = left.iter().map(|r| (0.5 * ((r - m) / SIGMA_LOG2).powi(2)).min(CAP)).sum();
    Some((sum + CAP * (pts.len() - left.len()) as f64) / pts.len() as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::{Geodetic, east_north, geodetic_to_ecef, up_vector};
    use crate::physics::cpa::approaches;
    use crate::track::{EngineClass, TrackPoint};

    const LAT: f64 = 40.0;
    const LON: f64 = -83.0;

    fn at(east: f64, north: f64, up: f64) -> Vec3 {
        let (e, n) = east_north(LAT, LON);
        geodetic_to_ecef(Geodetic { lat_deg: LAT, lon_deg: LON, h_ell_m: 200.0 }) + e * east + n * north + up_vector(LAT, LON) * up
    }

    /// 50 m/s left-hand circles of 900 m radius, 400 m up.
    fn circling() -> Track {
        let (e, n) = east_north(LAT, LON);
        let points = (0..200)
            .map(|i| {
                let (t, w) = (2.0 * i as f64, 50.0 / 900.0);
                let (s, c) = (w * t).sin_cos();
                TrackPoint { t: 1000.0 + t, pos: at(900.0 * c, 900.0 * s, 400.0), vel: e * (-50.0 * s) + n * (50.0 * c) }
            })
            .collect();
        Track { id: "loop".into(), icao24: 1, type_code: None, engine: EngineClass::Piston, points }
    }

    /// The tone heard from `obs` by a recording started at 1100, its note stepping by `step` (log2) after 60 s.
    fn heard(tr: &Track, obs: Vec3, step: f64) -> Vec<[f64; 2]> {
        let atm = Atmosphere::default();
        let times: Vec<f64> = (0..150).map(|i| 1100.0 + i as f64).collect();
        emission::emissions(tr, obs, &times, &atm)
            .zip(&times)
            .map(|(e, t)| [t - 1100.0, (90.0 * e.unwrap().factor).log2() + if t - 1100.0 > 60.0 { step } else { 0.0 }])
            .collect()
    }

    #[test]
    fn finds_the_start_time_of_a_circling_flight() {
        let (tr, obs, atm) = (circling(), at(1500.0, 300.0, 0.0), Atmosphere::default());
        for step in [0.0, 0.01] {
            let m = matches(&heard(&tr, obs, step), &tr, obs, &atm, (1070.0, 1130.0), 5000.0);
            assert!((m[0].admit.clock - 1100.0).abs() <= 1.0 && m[0].cost < 0.5, "step {step}: {m:?}");
            let (lo, hi) = m[0].admit.f0_range.unwrap();
            assert!(lo < 90.0 && 90.0 < hi && hi / lo < 1.06, "{lo} {hi}");
        }
    }

    #[test]
    fn a_wrong_spot_or_a_straight_flight_fits_worse() {
        let (tr, obs, atm) = (circling(), at(1500.0, 300.0, 0.0), Atmosphere::default());
        let tone = heard(&tr, obs, 0.0);
        let cost = |tr: &Track, obs| matches(&tone, tr, obs, &atm, (1070.0, 1130.0), 9000.0).first().map_or(CAP, |m| m.cost);
        let right = cost(&tr, obs);
        assert!(cost(&tr, at(100.0, 100.0, 0.0)) > right + 0.5);
        let (e, _) = east_north(LAT, LON);
        let points = (0..200).map(|i| TrackPoint { t: 1000.0 + 2.0 * i as f64, pos: at(100.0 * i as f64 - 9000.0, 800.0, 400.0), vel: e * 50.0 }).collect();
        assert!(cost(&Track { points, ..circling() }, obs) > right + 0.5);
    }

    #[test]
    fn a_circling_flight_goes_by_several_times() {
        let (tr, obs) = (circling(), at(1500.0, 0.0, 0.0));
        // One lap takes 113 s, so 400 s hold four closest approaches, the first at the start of the log.
        let near = approaches(&tr, obs, &Atmosphere::default(), 1000.0, (1010.0, 1400.0));
        assert_eq!(near.len(), 3, "{near:?}");
        assert!(near.iter().all(|c| (c.slant_m - 721.0).abs() < 5.0), "{near:?}");
    }

    #[test]
    fn tone_is_per_second_and_moves_to_the_fundamental() {
        let t: Vec<f64> = (0..40).map(|i| 5.0 + 0.25 * i as f64).collect();
        let tone = tone(&Ridge { f_hz: vec![200.0; 40], snr: vec![3.0; 40], t }, 2.0);
        assert_eq!(tone.len(), 10);
        assert!(tone.iter().all(|p| (p[1].exp2() - 100.0).abs() < 1e-9) && tone[0][0] == 5.5);
    }
}
