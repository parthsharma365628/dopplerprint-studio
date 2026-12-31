//! Showing and correcting how passes are traced: the settings a person may change, each step's output for the
//! page, and the passes a search should use when they were picked or drawn by hand.

use std::path::Path;

use anyhow::{Result, ensure};
use serde_json::{Value, json};

use crate::audio::{self, Audio, LogSpectrogram, SpecParams, log_power_spectrogram};
use crate::events::explain::{self, Line, Trace, event_from_curve};
use crate::events::{
    DiscoverConfig, Dropped, Event, MAX_EVENT_D_RATIO, MIN_PASS_P, SAME_PASS_S, Listened, listen, select,
};
use crate::output::{png, viewer::spectrogram_json};

/// Most passes one search takes; more than the default costs time, not accuracy.
pub const MAX_PASSES: usize = 8;
const IMAGE_COLUMNS: usize = 2400;
/// Dropped lines worth listing; weaker ones are counted.
const LISTED_DROPS: usize = 40;
const LISTED_PIECES: usize = 250;
const LINE_POINTS: usize = 160;

/// Detection settings, all optional in JSON. `RANGES` bounds them.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tuning {
    pub min_snr: f64,
    pub min_path_score: f64,
    pub min_duration_s: f64,
    pub max_gap_s: f64,
    pub min_drop: f64,
    pub max_rel_slope: f64,
    pub max_rmse_rel: f64,
    pub harmonics: u32,
    pub f_min: f64,
    pub f_max: f64,
    pub mains_hz: Option<f64>,
}

/// (setting, lowest, highest, step). `mains_hz` is 50, 60 or null.
pub const RANGES: [(&str, f64, f64, f64); 10] = [
    ("min_snr", 3.0, 20.0, 0.5),
    ("min_path_score", 4.0, 60.0, 1.0),
    ("min_duration_s", 3.0, 60.0, 1.0),
    ("max_gap_s", 0.0, 60.0, 1.0),
    ("min_drop", 0.005, 0.15, 0.005),
    ("max_rel_slope", 0.05, 0.6, 0.05),
    ("max_rmse_rel", 0.004, 0.08, 0.002),
    ("harmonics", 1.0, 10.0, 1.0),
    ("f_min", 20.0, 400.0, 10.0),
    ("f_max", 200.0, 2000.0, 50.0),
];

impl Default for Tuning {
    fn default() -> Self {
        let DiscoverConfig { front, params: p } = DiscoverConfig::default();
        Self {
            min_snr: p.min_snr,
            min_path_score: p.min_path_score as f64,
            min_duration_s: p.min_duration_s,
            max_gap_s: p.max_gap_s,
            min_drop: p.min_drop,
            max_rel_slope: p.max_rel_slope,
            max_rmse_rel: p.max_rmse_rel,
            harmonics: p.harmonics,
            f_min: front.f_min,
            f_max: front.f_max,
            mains_hz: front.mains_hz,
        }
    }
}

impl Tuning {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn config(&self) -> Result<DiscoverConfig> {
        let v = serde_json::to_value(self)?;
        for (name, lo, hi, _) in RANGES {
            let x = v[name].as_f64().unwrap_or(f64::NAN);
            ensure!((lo..=hi).contains(&x), "{name} must be between {lo} and {hi}.");
        }
        ensure!(self.f_max >= 2.0 * self.f_min, "The highest pitch must be at least twice the lowest.");
        ensure!(self.mains_hz.is_none_or(|m| m == 50.0 || m == 60.0), "mains_hz must be 50 or 60.");
        let mut c = DiscoverConfig::default();
        (c.front.f_min, c.front.f_max, c.front.mains_hz) = (self.f_min, self.f_max, self.mains_hz);
        let p = &mut c.params;
        p.min_snr = self.min_snr;
        p.min_path_score = self.min_path_score as f32;
        p.min_duration_s = self.min_duration_s;
        p.min_fragment_s = p.min_fragment_s.min(self.min_duration_s);
        p.max_gap_s = self.max_gap_s;
        p.min_drop = self.min_drop;
        p.max_rel_slope = self.max_rel_slope;
        p.max_rmse_rel = self.max_rmse_rel;
        p.harmonics = self.harmonics;
        Ok(c)
    }
}

/// One pass a person chose for the search.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum PassSpec {
    /// The engine's own pass with this id, under the same settings.
    Found { found: usize },
    /// A curve drawn along any one visible line, as (s, Hz).
    Drawn {
        points: Vec<[f64; 2]>,
        #[serde(default = "yes")]
        snap: bool,
    },
}

fn yes() -> bool {
    true
}

/// A decoded recording and its spectrogram under one set of settings.
pub struct Heard {
    pub audio: Audio,
    pub spec: LogSpectrogram,
    pub cfg: DiscoverConfig,
    pub tuning: Tuning,
    /// The engine's own passes.
    pub found: Vec<Event>,
    /// They were only heard with the background levelled out (`events::listen`).
    pub again: bool,
}

impl Heard {
    pub fn load(path: &Path, tuning: &Tuning) -> Result<Self> {
        let cfg = tuning.config()?;
        let (audio, _) = audio::decode_band(path, cfg.front.f_max)?;
        Ok(Self::new(audio, &cfg, tuning.clone()))
    }

    pub fn new(audio: Audio, cfg: &DiscoverConfig, tuning: Tuning) -> Self {
        let Listened { spec, cfg, events, again } = listen(&audio, cfg);
        Self { audio, spec, cfg, tuning, found: events, again }
    }

    /// Every step from sound to passes, as the page draws it.
    pub fn trace(&self, max_events: usize) -> Value {
        let tr = explain::trace(&self.audio, &self.spec, &self.cfg);
        let f = &self.cfg.front;
        let raw = log_power_spectrogram(&self.audio, &SpecParams { win_s: 1.0, ..f.spec_params() });
        let image = |s: &LogSpectrogram, range| spectrogram_json(&png::scaled_image(s, IMAGE_COLUMNS, range));
        let (Trace { stacked, pieces, .. }, lines) = (&tr, self.lines_of(&tr, max_events));
        json!({
            "duration_s": self.audio.duration_s(),
            "settings": self.tuning,
            "levelled": self.again,
            // Of the listen that found these: the second one asks for more than `settings` does.
            "faintest": self.cfg.params.min_snr,
            "defaults": Tuning::default(),
            "ranges": RANGES.map(|(name, lo, hi, step)| json!({ "name": name, "min": lo, "max": hi, "step": step })),
            "images": {
                "raw": image(&raw, spread(&raw.data)),
                "even": image(&self.spec, (-1.0, 6.0)),
                "stacked": image(stacked, (-1.0, 6.0)),
            },
            "pieces": strongest(pieces),
            "pieces_total": pieces.len(),
            "passes": lines["passes"],
            "dropped": lines["dropped"],
            "dropped_total": lines["dropped_total"],
        })
    }

    /// The passes and the lines that were left out, each with the reason.
    pub fn lines(&self, max_events: usize) -> Value {
        self.lines_of(&explain::trace(&self.audio, &self.spec, &self.cfg), max_events)
    }

    fn lines_of(&self, Trace { dropped, events, .. }: &Trace, max_events: usize) -> Value {
        let used = select(events, max_events);
        json!({
            "passes": events.iter().enumerate().map(|(i, e)| {
                let mut v = pass_json(e);
                v["used"] = json!(used.contains(&i));
                v["reason"] = unused(events, &used, i, max_events).map_or(Value::Null, |r| json!(r));
                v
            }).collect::<Vec<_>>(),
            "dropped": dropped.iter().take(LISTED_DROPS).map(|(l, why)| {
                let mut v = line_json(l);
                v["reason"] = json!(why_dropped(*why, &self.cfg));
                v
            }).collect::<Vec<_>>(),
            "dropped_total": dropped.len(),
        })
    }

    /// The pass a drawn curve gives, with the engine's objection if it has one.
    pub fn fit(&self, points: &[[f64; 2]], snap: bool) -> Result<Value> {
        let (e, objection) = event_from_curve(&self.audio, &self.spec, &self.cfg, points, snap)?;
        let mut v = pass_json(&e);
        v["reason"] = objection.map_or(Value::Null, |o| json!(why_dropped(o, &self.cfg)));
        Ok(v)
    }

    /// The events to search for the passes a person chose, in closest-approach order.
    pub fn events(&self, passes: &[PassSpec]) -> Result<Vec<Event>> {
        ensure!(!passes.is_empty(), "Choose at least one pass to search with.");
        ensure!(passes.len() <= MAX_PASSES, "Choose at most {MAX_PASSES} passes to search with.");
        let mut out = passes
            .iter()
            .map(|p| match p {
                PassSpec::Found { found: id } => self
                    .found
                    .get(*id)
                    .cloned()
                    .ok_or_else(|| anyhow::anyhow!("Pass {} isn't in this recording with these settings.", id + 1)),
                PassSpec::Drawn { points, snap } => {
                    Ok(event_from_curve(&self.audio, &self.spec, &self.cfg, points, *snap)?.0)
                }
            })
            .collect::<Result<Vec<Event>>>()?;
        out.sort_by(|a, b| a.fit.best.t_cpa_arrive.total_cmp(&b.fit.best.t_cpa_arrive));
        out.iter_mut().enumerate().for_each(|(i, e)| e.id = i);
        Ok(out)
    }
}

/// Black and white points for a picture of raw levels.
fn spread(x: &[f32]) -> (f32, f32) {
    let step = (x.len() / 50_000).max(1);
    let mut s: Vec<f32> = x.iter().copied().step_by(step).filter(|v| v.is_finite()).collect();
    if s.is_empty() {
        return (0.0, 1.0);
    }
    s.sort_by(f32::total_cmp);
    let q = |p: f64| s[((s.len() - 1) as f64 * p) as usize];
    (q(0.05), q(0.997).max(q(0.05) + 1.0))
}

fn thin(e: &crate::events::Ridge) -> Vec<[f64; 2]> {
    let n = e.t.len();
    let step = n.div_ceil(LINE_POINTS).max(1);
    (0..n).filter(|i| i % step == 0 || i + 1 == n).map(|i| [e.t[i], e.f_hz[i]]).collect()
}

fn line_json(l: &Line) -> Value {
    json!({ "line": thin(&l.ridge), "score": l.score })
}

fn strongest(pieces: &[Line]) -> Vec<Value> {
    let mut p: Vec<&Line> = pieces.iter().collect();
    p.sort_by(|a, b| b.score.total_cmp(&a.score));
    p.into_iter().take(LISTED_PIECES).map(line_json).collect()
}

fn pass_json(e: &Event) -> Value {
    let b = &e.fit.best;
    let line = thin(&e.ridge);
    json!({
        "id": e.id,
        // Then `fit` and what follows from it describe only part of the line, and the search does not use them.
        "turns": e.turns(),
        "fit": line.iter().map(|p| [p[0], crate::physics::cv::frequency(b, p[0])]).collect::<Vec<_>>(),
        "line": line,
        "score": e.snr,
        "harmonic": e.ridge_harmonic,
        "harmonics": e.harmonics,
        "pitch_hz": b.f0,
        "speed_mps": b.v,
        "distance_m": b.d_cpa,
        "distance_range_m": e.fit.d_range,
        "closest_s": b.t_cpa_arrive,
        "miss_hz": e.fit.rmse_hz,
        "pass_likeness": e.pass_p,
    })
}

/// Why `select` left event `i` out.
fn unused(events: &[Event], used: &[usize], i: usize, max: usize) -> Option<String> {
    if used.contains(&i) {
        return None;
    }
    let e = &events[i];
    let t = |k: usize| events[k].fit.best.t_cpa_arrive;
    Some(if e.pass_p < MIN_PASS_P {
        "It is a falling tone, but its shape is not much like an aircraft going by.".into()
    } else if e.fit.d_range.1 > MAX_EVENT_D_RATIO * e.fit.d_range.0.max(1e-9) {
        "Its shape fits almost any distance, so it can't help place you.".into()
    } else if used.iter().any(|&k| (t(k) - t(i)).abs() < SAME_PASS_S) {
        "A stronger line peaks at the same moment, so this is probably the same aircraft.".into()
    } else {
        format!("Only the {max} strongest passes are searched, and this isn't one of them.")
    })
}

fn why_dropped(d: Dropped, cfg: &DiscoverConfig) -> String {
    let p = &cfg.params;
    match d {
        Dropped::TooShort(s) => format!("Lasts {s:.0} s. The shortest line kept is {:.0} s.", p.min_duration_s),
        Dropped::TooFaint(z) => format!("Strength {z:.1}. The faintest line kept is {:.1}.", p.min_snr),
        Dropped::Ragged(r) => format!(
            "Strays {:.1}% from the smooth curve of a flyby. The most allowed is {:.1}%.",
            100.0 * r,
            100.0 * p.max_rmse_rel
        ),
        Dropped::TooFast(v) => format!("Would need a speed of {:.0} km/h, faster than an airliner.", 3.6 * v),
        Dropped::TooClose(d) => format!("Would have passed {d:.0} m away, too close for an aircraft."),
        Dropped::TooFlat(r) => format!(
            "Falls only {:.1}% in pitch. The smallest fall kept is {:.1}%.",
            100.0 * r.max(0.0),
            100.0 * p.min_drop
        ),
        Dropped::SameSource => "Moves in step with a stronger line, so it comes from the same aircraft.".into(),
    }
}
