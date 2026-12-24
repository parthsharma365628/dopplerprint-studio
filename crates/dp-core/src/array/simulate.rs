//! Made-up passes for testing the solver. The physics here is solved step by step and shares nothing with `model`.

use super::{Curve, Lag, Recording};
use crate::sim::noise::Pcg;

/// How the aircraft moves. `t` runs in true time and the pass is nearest the middle of the microphones at t = 0.
#[derive(Clone, Copy, Debug)]
pub struct Path {
    pub speed: f64,
    pub heading_deg: f64,
    pub height_m: f64,
    /// Nearest horizontal distance from the origin, positive when the aircraft passes with the origin on its right.
    pub offset_m: f64,
    pub climb_mps: f64,
    /// Turn rate from `turn_from` on.
    pub turn_dps: f64,
    pub turn_from: f64,
}

impl Path {
    pub fn at(&self, t: f64) -> [f64; 3] {
        let h = self.heading_deg.to_radians();
        let left = [-h.cos(), h.sin()];
        let along = |s: f64| [left[0] * self.offset_m + h.sin() * s, left[1] * self.offset_m + h.cos() * s];
        let up = self.height_m + self.climb_mps * t;
        let w = self.turn_dps.to_radians();
        if w == 0.0 || t <= self.turn_from {
            let [e, n] = along(self.speed * t);
            return [e, n, up];
        }
        let ([e, n], dt, r) = (along(self.speed * self.turn_from), t - self.turn_from, self.speed / w);
        [e + r * (h.cos() - (h + w * dt).cos()), n + r * ((h + w * dt).sin() - h.sin()), up]
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Air {
    pub sound_mps: f64,
    pub wind: [f64; 2],
}

/// Travel time to `mic` of the sound heard there at `t`, by bisection on the moment it left.
pub fn travel(path: &Path, air: &Air, mic: [f64; 3], t: f64) -> f64 {
    let early = |s: f64| {
        let p = path.at(t - s);
        let q = [p[0] + air.wind[0] * s - mic[0], p[1] + air.wind[1] * s - mic[1], p[2] - mic[2]];
        (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt() > air.sound_mps * s
    };
    let (mut lo, mut hi) = (0.0, 120.0);
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        if early(mid) { lo = mid } else { hi = mid }
    }
    0.5 * (lo + hi)
}

/// What the recordings suffer from.
#[derive(Clone, Copy, Debug)]
pub struct Faults {
    /// Error of one traced harmonic at close range (Hz).
    pub trace_hz: f64,
    /// Share of the harmonics traced at any moment, at close range.
    pub harmonics: f64,
    pub clock_s: f64,
    pub mic_m: f64,
    pub sound_mps: f64,
    pub wind_mps: f64,
    /// Size of the slow drift of the engine's note.
    pub wander: f64,
    pub lag_s: f64,
    /// Give arrival-time differences at all.
    pub lags: bool,
    /// Farthest the aircraft is heard.
    pub reach_m: f64,
}

impl Default for Faults {
    fn default() -> Self {
        Self { trace_hz: 0.08, harmonics: 0.6, clock_s: 0.01, mic_m: 3.0, sound_mps: 2.0, wind_mps: 3.0, wander: 0.001, lag_s: 0.02, lags: false, reach_m: 5000.0 }
    }
}

/// Records `paths[j]` at microphone j (the last path serves the rest). `mics` are the true places; the recording holds what
/// the user would have written down. `clocks` are added to the faults' own clock errors.
pub fn record(paths: &[Path], f0: f64, mics: &[[f64; 3]], clocks: &[f64], faults: &Faults, rng: &mut Pcg) -> Recording {
    let mut off = |s: f64| rng.gauss() * s;
    let air = Air { sound_mps: 343.0 + off(faults.sound_mps), wind: [off(faults.wind_mps), off(faults.wind_mps)] };
    let waves: Vec<[f64; 3]> = [47.0, 71.0, 113.0].iter().map(|p| [*p, off(1.0), off(1.0)]).collect();
    let wander = |t: f64| {
        waves.iter().map(|[p, a, b]| { let w = std::f64::consts::TAU * t / p; a * w.sin() + b * w.cos() }).sum::<f64>() * faults.wander / 3f64.sqrt()
    };
    let clock: Vec<f64> = (0..mics.len())
        .map(|j| clocks.get(j).copied().unwrap_or(0.0) + if j == 0 { 0.0 } else { off(faults.clock_s) })
        .collect();
    let said: Vec<[f64; 3]> = mics.iter().map(|m| [m[0] + off(faults.mic_m), m[1] + off(faults.mic_m), m[2]]).collect();
    let path = |j: usize| &paths[j.min(paths.len() - 1)];

    let mut curves = vec![];
    for (j, &mic) in mics.iter().enumerate() {
        let mut curve = Curve::default();
        let mut slow = 0.0;
        for i in -120..=120 {
            let t = f64::from(i);
            let s = travel(path(j), &air, mic, t);
            let range = s * air.sound_mps;
            // Half of the error stays for a few seconds, as a tracker's does.
            slow = 0.7 * slow + 0.714 * rng.gauss();
            if range > faults.reach_m {
                continue;
            }
            let quiet = (range / faults.reach_m).powi(2);
            let weight: f64 = (1..=6u32).filter(|_| rng.uniform() < faults.harmonics * (1.0 - 0.8 * quiet)).map(|k| f64::from(k * k)).sum();
            if weight == 0.0 {
                continue;
            }
            let sd = faults.trace_hz * (1.0 + 2.0 * quiet) / weight.sqrt();
            let rate = (travel(path(j), &air, mic, t + 0.05) - travel(path(j), &air, mic, t - 0.05)) / 0.1;
            curve.t.push(t + clock[j]);
            curve.f_hz.push(f0 * (1.0 + wander(t - s)) * (1.0 - rate) + sd * (rng.gauss() + slow) * 0.5f64.sqrt());
        }
        curves.push(curve);
    }

    let mut lags = vec![];
    for b in 1..if faults.lags { mics.len() } else { 0 } {
        for i in -20..=20 {
            let t = 3.0 * f64::from(i);
            let sent = t - travel(path(0), &air, mics[0], t);
            // Arrival of the same sound at b: step until it left at the same moment.
            let mut tb = t;
            for _ in 0..60 {
                tb = sent + travel(path(b), &air, mics[b], tb);
            }
            if (t - sent).max(tb - sent) * air.sound_mps < 0.7 * faults.reach_m {
                lags.push(Lag { a: 0, b, t: t + clock[0], lag_s: tb + clock[b] - t - clock[0] + rng.gauss() * faults.lag_s });
            }
        }
    }
    Recording { mics: said, curves, lags }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_takes_distance_over_speed() {
        let still = Path { speed: 0.0, heading_deg: 0.0, height_m: 300.0, offset_m: 400.0, climb_mps: 0.0, turn_dps: 0.0, turn_from: 0.0 };
        let air = Air { sound_mps: 340.0, wind: [0.0; 2] };
        assert!((travel(&still, &air, [0.0; 3], 5.0) - 500.0 / 340.0).abs() < 1e-9);
        // Offset is to the left of a northbound track: west.
        assert!((still.at(0.0)[0] + 400.0).abs() < 1e-9);
    }

    #[test]
    fn a_turn_joins_the_straight_part_and_goes_right() {
        let p = Path { speed: 60.0, heading_deg: 0.0, height_m: 300.0, offset_m: 0.0, climb_mps: 0.0, turn_dps: 3.0, turn_from: 0.0 };
        let q = p.at(30.0);
        assert!((q[0] - q[1]).abs() < 1e-6 && q[0] > 1000.0, "{q:?}");
    }
}
