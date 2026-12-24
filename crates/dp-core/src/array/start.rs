//! First guesses: a coarse grid of straight flights, each then improved with everything but the flight held fixed.

use super::lm::minimise;
use super::model::{EAST, FLIGHT, METRES, MPS, Model, NORTH, VE, VN};
use super::{Curve, Recording, Trust};
use crate::events::{FitParams, Ridge, fit_cv_with};

/// Speed, time and note each microphone's curve suggests by itself.
pub struct Rough {
    pub speed: f64,
    pub t: f64,
    pub f0: f64,
}

pub fn rough(rec: &Recording) -> Rough {
    let p = FitParams { window_k: 0.0, ..Default::default() };
    let fits: Vec<_> = rec
        .curves
        .iter()
        .filter(|c| c.t.len() >= 12)
        .map(|c| fit_cv_with(&Ridge { t: c.t.clone(), f_hz: c.f_hz.clone(), snr: vec![1.0; c.t.len()] }, 343.0, &p).best)
        .collect();
    let mean = |f: fn(&crate::physics::cv::CvParams) -> f64| fits.iter().map(f).sum::<f64>() / fits.len() as f64;
    Rough { speed: mean(|b| b.v).clamp(25.0, 130.0), t: mean(|b| b.t_cpa_arrive - b.d_cpa / b.c), f0: mean(|b| b.f0) }
}

fn thinned(rec: &Recording, every: usize) -> Recording {
    let pick = |v: &[f64]| v.iter().copied().step_by(every).collect();
    let curves = rec.curves.iter().map(|c| Curve { t: pick(&c.t), f_hz: pick(&c.f_hz) }).collect();
    Recording { mics: rec.mics.clone(), curves, lags: rec.lags.iter().copied().step_by(every).collect() }
}

/// Whether two guesses are the same flight, near enough.
pub fn alike(a: &[f64], b: &[f64]) -> bool {
    let gap = |i: usize, j: usize| (a[i] - b[i]).hypot(a[j] - b[j]);
    gap(EAST, NORTH) * METRES < 60.0 && gap(VE, VN) * MPS < 6.0
}

/// Up to `keep` distinct flights, best first, as the first `FLIGHT` parameters of `Model`.
pub fn guesses(rec: &Recording, trust: &Trust, r: &Rough, keep: usize) -> Vec<Vec<f64>> {
    let few = thinned(rec, 5);
    let coarse = Trust { lag_s: 0.4, ..*trust };
    let model = Model::new(&few, &coarse, vec![4e-3; rec.mics.len()], r.t, r.f0);
    let cost = |x: &[f64]| model.residuals(x).iter().map(|v| v * v).sum::<f64>();
    let centre = rec.middle();
    let mut grid = vec![];
    for h in 0..36 {
        let (s, c) = (f64::from(h) * 10.0).to_radians().sin_cos();
        for k in -12i32..=12 {
            let y = f64::from(k) * 60.0 * (1.0 + 0.4 * f64::from(k.abs()));
            for z in [250.0f64, 600.0, 1400.0, 3000.0] {
                let x = vec![(centre[0] - c * y) / METRES, (centre[1] + s * y) / METRES, (z / 600.0).ln(), s * r.speed / MPS, c * r.speed / MPS, 0.0];
                grid.push((cost(&x), x));
            }
        }
    }
    grid.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut seeds: Vec<Vec<f64>> = vec![];
    for (_, x) in grid {
        let near = |s: &Vec<f64>| {
            (s[EAST] - x[EAST]).hypot(s[NORTH] - x[NORTH]) * METRES < 250.0 && (s[VE] - x[VE]).hypot(s[VN] - x[VN]) * MPS < 0.4 * r.speed
        };
        if !seeds.iter().any(near) {
            seeds.push(x);
        }
        if seeds.len() == 40 {
            break;
        }
    }
    let fine = Trust { lag_s: 0.1, ..*trust };
    let model = Model::new(&few, &fine, vec![1.5e-3; rec.mics.len()], r.t, r.f0);
    let mut fits: Vec<_> = seeds.into_iter().map(|s| minimise(|x| model.residuals(x), s, 25)).map(|f| (f.cost, f.x)).collect();
    fits.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<Vec<f64>> = vec![];
    for (_, x) in fits {
        if out.len() < keep && !out.iter().any(|o| alike(o, &x)) {
            debug_assert_eq!(x.len(), FLIGHT);
            out.push(x);
        }
    }
    // Microphones in a line can't tell the two sides apart: make sure the other side is tried.
    for i in 0..out.len().min(4) {
        let other = mirrored(rec, &out[i], centre);
        if !out.iter().any(|o| alike(o, &other)) {
            out.push(other);
        }
    }
    out
}

/// The same flight on the other side of the line that best runs through the microphones.
fn mirrored(rec: &Recording, x: &[f64], centre: [f64; 2]) -> Vec<f64> {
    let sum = |f: fn(f64, f64) -> f64| rec.mics.iter().map(|m| f(m[0] - centre[0], m[1] - centre[1])).sum::<f64>();
    let (s, c) = (2.0 * sum(|e, n| e * n)).atan2(sum(|e, n| e * e - n * n)).sin_cos();
    let flip = |e: f64, n: f64| [c * e + s * n, s * e - c * n];
    let at = flip(x[EAST] - centre[0] / METRES, x[NORTH] - centre[1] / METRES);
    let v = flip(x[VE], x[VN]);
    let mut y = x.to_vec();
    (y[EAST], y[NORTH], y[VE], y[VN]) = (at[0] + centre[0] / METRES, at[1] + centre[1] / METRES, v[0], v[1]);
    y
}
