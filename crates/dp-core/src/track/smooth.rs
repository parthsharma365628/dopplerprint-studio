//! Takes the jitter out of logged positions. Reports a couple of seconds apart that are each a few metres off make the
//! path between them weave, and a tone follows the speed of that weave, not its size.
//!
//! A Kalman filter with a Rauch-Tung-Striebel pass over position and velocity, as in the MIT-licensed `traffic` library
//! (xoolive/traffic, `KalmanSmoother6D`); no code is shared. The noise is taken as equal in all directions, so one
//! covariance serves the three axes.

use super::TrackPoint;
use crate::geo::Vec3;

#[derive(Clone, Copy, Debug)]
pub struct Noise {
    /// Error of a logged position (m) and velocity (m/s).
    pub pos_m: f64,
    pub vel_mps: f64,
    /// How freely the aircraft changes its velocity (m²/s³): over `h` seconds by about `sqrt(turn · h)` m/s.
    pub turn: f64,
}

/// adsb.lol positions, chosen by how well each logged point is foretold by those before it, without any sound
/// (`examples/path_noise.rs`, docs/research/logged_paths_2026-12-25.md).
pub const LOGGED: Noise = Noise { pos_m: 4.0, vel_mps: 1.0, turn: 3.0 };

/// Symmetric 2x2 covariance of position and velocity: `[pp, pv, vv]`.
type Cov = [f64; 3];

#[derive(Clone, Copy)]
struct Step {
    pos: Vec3,
    vel: Vec3,
    cov: Cov,
}

fn predict(s: &Step, h: f64, turn: f64) -> Step {
    let [pp, pv, vv] = s.cov;
    let cov = [pp + 2.0 * h * pv + h * h * vv + turn * h * h * h / 3.0, pv + h * vv + turn * h * h / 2.0, vv + turn * h];
    Step { pos: s.pos + s.vel * h, vel: s.vel, cov }
}

/// `s` corrected by the logged point, and how surprising that point was (negative log likelihood, all three axes).
fn update(s: &Step, z: &TrackPoint, n: &Noise) -> (Step, f64) {
    let [pp, pv, vv] = s.cov;
    let (a, b, d) = (pp + n.pos_m * n.pos_m, pv, vv + n.vel_mps * n.vel_mps);
    let det = a * d - b * b;
    let (dp, dv) = (z.pos - s.pos, z.vel - s.vel);
    let nll = 0.5 * (d * dp.dot(dp) - 2.0 * b * dp.dot(dv) + a * dv.dot(dv)) / det + 1.5 * det.ln();
    let k = [[(pp * d - pv * b) / det, (pv * a - pp * b) / det], [(pv * d - vv * b) / det, (vv * a - pv * b) / det]];
    let cov = [pp - k[0][0] * pp - k[0][1] * pv, pv - k[0][0] * pv - k[0][1] * vv, vv - k[1][0] * pv - k[1][1] * vv];
    (Step { pos: s.pos + dp * k[0][0] + dv * k[0][1], vel: s.vel + dp * k[1][0] + dv * k[1][1], cov }, nll)
}

/// Smooths `pts` in place; returns each point's surprise given those before it. Times must rise.
pub fn smooth(pts: &mut [TrackPoint], n: &Noise) -> Vec<f64> {
    let Some(first) = pts.first() else { return Vec::new() };
    let mut now = Step { pos: first.pos, vel: first.vel, cov: [n.pos_m * n.pos_m, 0.0, n.vel_mps * n.vel_mps] };
    let mut kept = Vec::with_capacity(pts.len());
    let mut nll = Vec::with_capacity(pts.len());
    kept.push((now, now));
    for w in pts.windows(2) {
        let ahead = predict(&now, w[1].t - w[0].t, n.turn);
        let (next, l) = update(&ahead, &w[1], n);
        now = next;
        kept.push((ahead, now));
        nll.push(l);
    }
    let mut later = now;
    for i in (0..pts.len()).rev() {
        if i + 1 < pts.len() {
            let (ahead, s) = (kept[i + 1].0, kept[i].1);
            let h = pts[i + 1].t - pts[i].t;
            let [pp, pv, vv] = s.cov;
            let [a, b, d] = ahead.cov;
            let det = a * d - b * b;
            let (c, e) = ([pp + h * pv, pv], [pv + h * vv, vv]);
            let g = [[(c[0] * d - c[1] * b) / det, (c[1] * a - c[0] * b) / det], [(e[0] * d - e[1] * b) / det, (e[1] * a - e[0] * b) / det]];
            let (dp, dv) = (later.pos - ahead.pos, later.vel - ahead.vel);
            later = Step { pos: s.pos + dp * g[0][0] + dv * g[0][1], vel: s.vel + dp * g[1][0] + dv * g[1][1], cov: s.cov };
        }
        (pts[i].pos, pts[i].vel) = (later.pos, later.vel);
    }
    nll
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::track::{EngineClass, Track};

    /// A path sampled every 2 s, with positions `jitter_m` off to alternating sides.
    fn logged(jitter_m: f64, at: impl Fn(f64) -> (Vec3, Vec3)) -> Track {
        let points = (0..40)
            .map(|i| {
                let t = f64::from(i) * 2.0;
                let (pos, vel) = at(t);
                let side = if i % 2 == 0 { jitter_m } else { -jitter_m };
                TrackPoint { t, pos: pos + Vec3 { x: side, y: 0.0, z: 0.0 }, vel }
            })
            .collect();
        Track { id: "t".into(), icao24: 1, type_code: None, engine: EngineClass::Piston, points }
    }

    /// Largest position and speed error between the logged points, away from both ends.
    fn worst(tr: &Track, at: impl Fn(f64) -> (Vec3, Vec3)) -> (f64, f64) {
        (100..600).map(|i| f64::from(i) * 0.1).fold((0.0, 0.0), |(p, v), t| {
            let (s, (pos, vel)) = (tr.state_at(t).unwrap(), at(t));
            (f64::max(p, (s.pos - pos).norm()), f64::max(v, (s.vel - vel).norm()))
        })
    }

    #[test]
    fn jitter_no_longer_shakes_the_speed() {
        let line = |t: f64| (Vec3 { x: 60.0 * t, y: 0.0, z: 500.0 }, Vec3 { x: 60.0, y: 0.0, z: 0.0 });
        let mut tr = logged(4.0, line);
        let before = worst(&tr, line).1;
        smooth(&mut tr.points, &LOGGED);
        let after = worst(&tr, line).1;
        assert!(before > 5.0 && after < 1.0, "{before} m/s, then {after} m/s");
    }

    #[test]
    fn a_turn_is_kept() {
        // Once round every 60 s, twice as tight as a standard turn.
        let w = std::f64::consts::TAU / 60.0;
        let turn = |t: f64| {
            let (s, c) = (w * t).sin_cos();
            let r = 60.0 / w;
            (Vec3 { x: r * c, y: r * s, z: 500.0 }, Vec3 { x: -60.0 * s, y: 60.0 * c, z: 0.0 })
        };
        let mut tr = logged(0.0, turn);
        smooth(&mut tr.points, &LOGGED);
        let (p, v) = worst(&tr, turn);
        assert!(p < 5.0 && v < 2.0, "{p} m, {v} m/s");
    }
}
