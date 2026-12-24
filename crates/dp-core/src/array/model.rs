//! What each microphone hears from a straight flight, in closed form.

use super::{Lag, Recording, Trust};

/// Seconds between points of the engine's wander.
const KNOT_S: f64 = 12.0;

/// Order of the parameters. Everything from `CLIMB` on has a prior.
pub const EAST: usize = 0;
pub const NORTH: usize = 1;
/// ln(height / 600 m).
pub const HEIGHT: usize = 2;
pub const VE: usize = 3;
pub const VN: usize = 4;
pub const NOTE: usize = 5;
pub const FLIGHT: usize = 6;
const CLIMB: usize = 6;
const SOUND: usize = 7;
const WIND: usize = 8;
const REST: usize = 10;

/// Parameters are scaled: metres by 100, m/s by 10, the note by 0.1 %, the rest by their standard deviation in `Trust`.
pub const METRES: f64 = 100.0;
pub const MPS: f64 = 10.0;
pub const SHARE: f64 = 1e-3;

/// Cauchy-like loss as a residual: badly traced points, such as another tone at the end of a curve, hardly steer the fit.
fn tame(r: f64) -> f64 {
    const K: f64 = 2.0;
    if r.abs() <= K { r } else { r.signum() * K * (1.0 + 2.0 * (r.abs() / K).ln()).sqrt() }
}

pub struct Model<'a> {
    pub rec: &'a Recording,
    pub trust: &'a Trust,
    /// Error of each point of each curve, as a share of the note.
    pub noise: Vec<f64>,
    /// Time the flight's position refers to.
    pub t: f64,
    pub f_ref: f64,
    knots: usize,
    t_first: f64,
}

pub struct State {
    pub pos: [f64; 3],
    pub vel: [f64; 3],
    c: f64,
    wind: [f64; 2],
}

impl<'a> Model<'a> {
    pub fn new(rec: &'a Recording, trust: &'a Trust, noise: Vec<f64>, t: f64, f_ref: f64) -> Self {
        let all = || rec.curves.iter().flat_map(|c| c.t.iter().copied());
        let (first, last) = (all().fold(f64::MAX, f64::min) - 15.0, all().fold(f64::MIN, f64::max));
        Self { rec, trust, noise, t, f_ref, knots: ((last - first) / KNOT_S).ceil() as usize + 1, t_first: first }
    }
    pub fn size(&self) -> usize {
        REST + 3 * self.rec.mics.len() - 1 + self.knots
    }
    fn clock(&self, x: &[f64], mic: usize) -> f64 {
        if mic == 0 { 0.0 } else { x.get(REST + mic - 1).map_or(0.0, |v| v * self.trust.clock_s) }
    }
    fn mic(&self, x: &[f64], mic: usize) -> [f64; 3] {
        let (k, [e, n, u]) = (REST + self.rec.mics.len() - 1 + 2 * mic, self.rec.mics[mic]);
        let off = |i: usize| x.get(k + i).map_or(0.0, |v| v * self.trust.mic_m);
        [e + off(0), n + off(1), u]
    }
    fn wander(&self, x: &[f64], te: f64) -> f64 {
        let Some(w) = x.get(REST + 3 * self.rec.mics.len() - 1..) else { return 0.0 };
        let p = ((te - self.t_first) / KNOT_S).clamp(0.0, (w.len() - 1) as f64);
        let i = (p as usize).min(w.len() - 2);
        let s = p - i as f64;
        (w[i] * (1.0 - s) + w[i + 1] * s) * self.trust.wander
    }
    pub fn state(&self, x: &[f64]) -> State {
        let g = |i: usize, scale: f64| x.get(i).map_or(0.0, |v| v * scale);
        State {
            pos: [x[EAST] * METRES, x[NORTH] * METRES, 600.0 * x[HEIGHT].clamp(-5.0, 4.0).exp()],
            vel: [x[VE] * MPS, x[VN] * MPS, g(CLIMB, self.trust.climb_mps)],
            c: 343.0 + g(SOUND, self.trust.sound_mps),
            wind: [g(WIND, self.trust.wind_mps), g(WIND + 1, self.trust.wind_mps)],
        }
    }

    /// Travel time of the sound heard at `t`, and its rate of change. With q the way from microphone to aircraft at `t` and u
    /// its velocity through the air, |q − u s| = c s.
    fn travel(&self, s: &State, mic: [f64; 3], t: f64) -> (f64, f64) {
        let d = t - self.t;
        let q = [0, 1, 2].map(|i| s.pos[i] + s.vel[i] * d - mic[i]);
        let u = [s.vel[0] - s.wind[0], s.vel[1] - s.wind[1], s.vel[2]];
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let (a, b, k) = (s.c * s.c - dot(u, u), dot(q, u), dot(q, q));
        let root = (b * b + a * k).max(1e-9).sqrt();
        let travel = (root - b) / a;
        let (db, dk) = (dot(s.vel, u), 2.0 * dot(q, s.vel));
        (travel, ((b * db + 0.5 * a * dk) / root - db) / a)
    }

    /// The note at `t` on microphone `mic`'s clock.
    fn note(&self, x: &[f64], s: &State, place: [f64; 3], mic: usize, t: f64) -> f64 {
        let t = t - self.clock(x, mic);
        let (travel, rate) = self.travel(s, place, t);
        self.f_ref * (1.0 + x[NOTE] * SHARE + self.wander(x, t - travel)) * (1.0 - rate)
    }

    /// Arrival time at `mic` of sound that left at `te`.
    fn arrival(&self, s: &State, place: [f64; 3], te: f64) -> f64 {
        let d = te - self.t;
        let q = [0, 1, 2].map(|i| s.pos[i] + s.vel[i] * d - place[i]);
        let (wq, ww, qq) = (q[0] * s.wind[0] + q[1] * s.wind[1], s.wind[0].powi(2) + s.wind[1].powi(2), q.iter().map(|v| v * v).sum::<f64>());
        let a = s.c * s.c - ww;
        te + (wq + (wq * wq + a * qq).sqrt()) / a
    }

    pub fn lag(&self, x: &[f64], s: &State, l: &Lag) -> f64 {
        let t = l.t - self.clock(x, l.a);
        let te = t - self.travel(s, self.mic(x, l.a), t).0;
        self.arrival(s, self.mic(x, l.b), te) + self.clock(x, l.b) - l.t
    }

    /// Misfits in standard deviations: curves, lags, then priors. A short `x` holds the flight alone, with nothing else free.
    pub fn residuals(&self, x: &[f64]) -> Vec<f64> {
        let s = self.state(x);
        let mut r = Vec::with_capacity(400);
        for (j, c) in self.rec.curves.iter().enumerate() {
            let place = self.mic(x, j);
            r.extend(c.t.iter().zip(&c.f_hz).map(|(&t, &f)| tame((f / self.note(x, &s, place, j, t) - 1.0) / self.noise[j])));
        }
        r.extend(self.rec.lags.iter().map(|l| (l.lag_s - self.lag(x, &s, l)) / self.trust.lag_s.hypot(if x.len() == FLIGHT { self.trust.clock_s } else { 0.0 })));
        // Broad: heights from about 60 m to 6 km, speeds from 20 to 130 m/s.
        r.push(x[HEIGHT] / 1.2);
        r.push((s.vel[0].hypot(s.vel[1]) - 70.0) / 30.0);
        r.extend(&x[FLIGHT..]);
        r
    }
    /// Squared distance of climb, sound, wind, clocks and places from what `Trust` expects.
    pub fn strain(&self, x: &[f64]) -> f64 {
        x[FLIGHT..REST + 3 * self.rec.mics.len() - 1].iter().map(|v| v * v).sum()
    }
    /// How many of the residuals are measurements.
    pub fn heard(&self) -> usize {
        self.rec.curves.iter().map(|c| c.t.len()).sum::<usize>() + self.rec.lags.len()
    }
}
