//! Locates an aircraft from two or three microphones at known places, without any flight data (FEAT-20261225-07).
//! Tried on simulated passes only, see docs/research/plane_from_microphones_2026-12-25.md. `app::plane` runs it on recordings. Units: metres in a local east/north/up frame, seconds, Hz.

pub mod lm;
pub mod mixup;
pub mod model;
pub mod simulate;
pub mod solve;
pub mod start;

/// One microphone's traced engine note, in seconds of its own clock.
#[derive(Clone, Debug, Default)]
pub struct Curve {
    pub t: Vec<f64>,
    pub f_hz: Vec<f64>,
}

/// How much later the same sound reached microphone `b` than `a`, for sound that reached `a` at `t` on its clock.
#[derive(Clone, Copy, Debug)]
pub struct Lag {
    pub a: usize,
    pub b: usize,
    pub t: f64,
    pub lag_s: f64,
}

#[derive(Clone, Debug)]
pub struct Recording {
    /// East, north, up.
    pub mics: Vec<[f64; 3]>,
    pub curves: Vec<Curve>,
    pub lags: Vec<Lag>,
}

impl Recording {
    /// Whether every curve has its microphone, every time its note, and every arrival time two different microphones.
    pub fn fits_together(&self) -> bool {
        let finite = |v: &[f64]| v.iter().all(|x| x.is_finite());
        self.mics.len() == self.curves.len()
            && self.mics.iter().all(|m| finite(m))
            && self.curves.iter().all(|c| {
                c.t.len() == c.f_hz.len() && finite(&c.t) && c.f_hz.iter().all(|f| f.is_finite() && *f > 0.0) && c.t.windows(2).all(|w| w[0] < w[1])
            })
            && self.lags.iter().all(|l| l.a != l.b && l.a.max(l.b) < self.mics.len() && l.t.is_finite() && l.lag_s.is_finite())
    }

    /// Whether arrival times cover enough of the pass to show clocks that are seconds apart: between every curve with at
    /// least `points` points and the first such, 10 of them a second or more apart, over 27 s or more, each while both
    /// microphones traced the sound. Fewer were never measured.
    pub fn arrivals_check_clocks(&self, points: usize) -> bool {
        let traced = |mic: usize, t: f64| {
            let c = &self.curves[mic].t;
            let k = c.partition_point(|x| *x < t);
            c[k.saturating_sub(1)..(k + 1).min(c.len())].iter().any(|x| (x - t).abs() <= 1.5)
        };
        let used: Vec<usize> = (0..self.curves.len()).filter(|i| self.curves[*i].t.len() >= points).collect();
        used.len() > 1
            && used[1..].iter().all(|&j| {
                let pair = |l: &&Lag| (l.a, l.b) == (used[0], j) || (l.a, l.b) == (j, used[0]);
                let mut t: Vec<f64> = self.lags.iter().filter(pair).filter(|l| traced(l.a, l.t) && traced(l.b, l.t + l.lag_s)).map(|l| l.t).collect();
                t.sort_by(f64::total_cmp);
                t.dedup_by(|next, kept| *next - *kept < 1.0);
                t.len() >= 10 && t[t.len() - 1] - t[0] >= 27.0
            })
    }

    /// Mean place of the microphones on the ground.
    pub fn middle(&self) -> [f64; 2] {
        [0, 1].map(|i| self.mics.iter().map(|m| m[i]).sum::<f64>() / self.mics.len() as f64)
    }
}

/// What the solver takes for granted, as standard deviations.
#[derive(Clone, Copy, Debug)]
pub struct Trust {
    /// Clock of each microphone against the first.
    pub clock_s: f64,
    /// Each horizontal coordinate of a microphone.
    pub mic_m: f64,
    pub sound_mps: f64,
    /// Each horizontal component of the wind.
    pub wind_mps: f64,
    pub climb_mps: f64,
    /// Slow change of the engine's own note, as a share of it.
    pub wander: f64,
    pub lag_s: f64,
    /// Least error of a traced note, as a share of it.
    pub note: f64,
    /// Whether something else, such as a clap both recordings hold, showed that the clocks agree to within a few `clock_s`.
    /// Two curves alone can't: a clock seconds off looks like another heading.
    pub clocks_checked: bool,
}

impl Default for Trust {
    fn default() -> Self {
        Self { clock_s: 0.1, mic_m: 10.0, sound_mps: 4.0, wind_mps: 6.0, climb_mps: 3.0, wander: 0.0015, lag_s: 0.02, note: 2e-4, clocks_checked: false }
    }
}

/// A straight flight. `east_m` and `north_m` are where it was at `t`, on the first microphone's clock.
#[derive(Clone, Copy, Debug)]
pub struct Flight {
    pub t: f64,
    pub east_m: f64,
    pub north_m: f64,
    /// Above the microphones' zero level.
    pub height_m: f64,
    pub ve: f64,
    pub vn: f64,
    pub climb_mps: f64,
    pub f0_hz: f64,
    /// Covariance of east and north: [ee, en, nn].
    pub spread: [f64; 3],
    pub height_sd_m: f64,
    pub speed_sd_mps: f64,
    pub heading_sd_deg: f64,
    /// Misfit of this flight, −2 ln likelihood with what `Trust` says; only differences mean anything.
    pub cost: f64,
}

/// 90 % point of the χ² distribution with two degrees of freedom.
pub const CHI2_90_2: f64 = 4.605;

impl Flight {
    pub fn at(&self, t: f64) -> [f64; 3] {
        let d = t - self.t;
        [self.east_m + self.ve * d, self.north_m + self.vn * d, self.height_m + self.climb_mps * d]
    }
    pub fn speed(&self) -> f64 {
        self.ve.hypot(self.vn)
    }
    pub fn heading_deg(&self) -> f64 {
        self.ve.atan2(self.vn).to_degrees().rem_euclid(360.0)
    }
    /// Longer half-axis of the 90 % region on the ground.
    pub fn reach_m(&self) -> f64 {
        let [a, b, c] = self.spread;
        let mid = 0.5 * (a + c);
        ((mid + (0.25 * (a - c).powi(2) + b * b).sqrt()) * CHI2_90_2).sqrt()
    }
    /// Whether a place lies in the 90 % region on the ground at `self.t`.
    pub fn holds(&self, east_m: f64, north_m: f64) -> bool {
        let [a, b, c] = self.spread;
        let (x, y, det) = (east_m - self.east_m, north_m - self.north_m, a * c - b * b);
        det > 0.0 && (c * x * x - 2.0 * b * x * y + a * y * y) / det <= CHI2_90_2
    }
    /// Half-width of the 90 % interval of the height.
    pub fn height_reach_m(&self) -> f64 {
        1.645 * self.height_sd_m
    }
    pub fn height_known(&self) -> bool {
        self.height_reach_m() < 0.3 * self.height_m
    }
}

#[derive(Clone, Debug)]
pub enum Outcome {
    Located(Flight),
    /// Several flights fit about equally, best first. Two microphones always leave at least the mirror image.
    Several(Vec<Flight>),
    CantTell(Why, Vec<Flight>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Curves, microphones or arrival times that don't belong together.
    BadInput,
    TooLittleHeard,
    /// No straight, level flight past synchronised microphones makes these curves.
    NoStraightFlight,
    TooWide,
    /// The flights would hold only if the clocks agree, and nothing shows that (`Trust::clocks_checked`).
    ClocksUnchecked,
}
