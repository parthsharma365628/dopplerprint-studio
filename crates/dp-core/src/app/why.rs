//! What a search heard and weighed, kept beside its result so that a wrong or missing answer can be looked into later:
//! every traced curve, the lines left out and why, and for a few places how each plane nearby measures up to each curve.
//! It decides nothing. Format: docs/USAGE.md#why.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::{Value, json};

use super::when::fmt_utc;
use crate::events::{Event, Ridge};
use crate::geo::Vec3;
use crate::physics::cpa::{approaches, closest_approach};
use crate::physics::{Atmosphere, Cpa, emission};
use crate::search::hypothesis::{EventSpec, Gate};
use crate::search::path::matches;
use crate::search::pipeline::Candidate;
use crate::search::SearchParams;
use crate::track::Track;

pub const FILE: &str = "why.json";
/// Planes listed per curve; the rest are counted.
const LISTED: usize = 15;
/// Planes further away than this are not listed.
const REACH_M: f64 = 15_000.0;
/// Room (s) around the recording for a closest approach to be listed.
const PAD_S: f64 = 60.0;
/// Points of a curve compared with a path, and most start times tried.
const POINTS: usize = 40;
const STARTS: f64 = 240.0;
/// A path must cover this share of a curve to be compared with it.
const COVERED: f64 = 0.5;
/// A scored spot this near a place says what the search made of a plane there.
const HERE_KM: f64 = 0.3;

/// Collected during a search, written at its end.
#[derive(Default)]
pub struct Why {
    /// Where the file goes.
    pub dir: PathBuf,
    /// `Heard::lines`; nothing is written without it.
    pub lines: Option<Value>,
    pub places: Vec<Value>,
}

/// A place to look at, with what the search used there.
pub struct Place<'a> {
    pub what: &'a str,
    pub lat: f64,
    pub lon: f64,
    pub obs: Vec3,
    pub params: &'a SearchParams,
    /// The passes searched and the flights they were compared with.
    pub events: &'a [Event],
    pub tracks: &'a [Track],
    /// Every scored spot, best first; its track ids are in the order of `events`.
    pub ranked: &'a [Candidate],
    /// Start given (UNIX s), which all times in the log count from, and the length of the recording.
    pub nominal: f64,
    pub duration_s: f64,
}

impl Why {
    /// `names` gives registrations.
    pub fn look(&mut self, p: &Place<'_>, names: &HashMap<u32, String>) {
        let near: Vec<(&Track, Vec<Cpa>)> = p.tracks.iter().map(|t| (t, passes(t, p))).filter(|(_, c)| !c.is_empty()).collect();
        let curves: Vec<Value> = p
            .events
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let mut rows: Vec<(f64, Value)> = near.iter().map(|(t, c)| plane(p, i, e, t, c, names)).collect();
                rows.sort_by(|a, b| a.0.total_cmp(&b.0));
                let total = rows.len();
                json!({ "pass": e.id, "planes_total": total, "planes": rows.into_iter().take(LISTED).map(|r| r.1).collect::<Vec<_>>() })
            })
            .collect();
        self.places.push(json!({ "what": p.what, "lat": p.lat, "lon": p.lon, "curves": curves }));
    }

    /// Writes the file, with the report's own summary. A search that never got to listening leaves none.
    pub fn write(&self, report: &Value) -> Result<()> {
        let Some(lines) = &self.lines else {
            // Notes of an earlier search would pass for this one's.
            let _ = std::fs::remove_file(path(&self.dir));
            return Ok(());
        };
        std::fs::create_dir_all(&self.dir).with_context(|| format!("creating {}", self.dir.display()))?;
        let all = json!({ "version": env!("CARGO_PKG_VERSION"), "report": report, "heard": lines, "places": self.places });
        std::fs::write(path(&self.dir), serde_json::to_vec(&all)?).with_context(|| format!("writing {}", path(&self.dir).display()))
    }
}

pub fn path(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

/// The times `t` goes by the place while it could have been heard, nearest first.
fn passes(t: &Track, p: &Place<'_>) -> Vec<Cpa> {
    let (lo, hi) = p.params.assoc.t_start_prior;
    let window = (lo - PAD_S, hi + p.duration_s + PAD_S);
    let atm = &p.params.atmosphere;
    let mut all = approaches(t, p.obs, atm, REACH_M, (window.0 - REACH_M / atm.c, window.1));
    // Also where the log starts or stops, which is all there is when the pass itself is missing from it.
    all.extend(closest_approach(t, p.obs, atm).filter(|c| c.at_track_end));
    all.retain(|c| c.slant_m <= REACH_M && (window.0..=window.1).contains(&c.t_arrive));
    all.sort_by(|a, b| a.slant_m.total_cmp(&b.slant_m));
    all
}

/// How far a path strays from a curve at the start time that suits it best.
struct Misfit {
    percent: f64,
    start: f64,
    covered: f64,
}

/// `None` when the path covers too little of the curve at every start time.
fn misfit(r: &Ridge, t: &Track, obs: Vec3, atm: &Atmosphere, (lo, hi): (f64, f64)) -> Option<Misfit> {
    let step = r.t.len().div_ceil(POINTS).max(1);
    let pts: Vec<(f64, f64)> = r.t.iter().zip(&r.f_hz).step_by(step).map(|(t, f)| (*t, f.ln())).filter(|p| p.1.is_finite()).collect();
    let n = ((hi - lo).ceil().min(STARTS) as usize).max(1);
    let mut best: Option<Misfit> = None;
    for k in 0..=n {
        let start = lo + (hi - lo) * k as f64 / n as f64;
        let times: Vec<f64> = pts.iter().map(|p| p.0 + start).collect();
        let mut left: Vec<f64> = emission::emissions(t, obs, &times, atm).zip(&pts).filter_map(|(e, p)| Some(p.1 - e?.factor.ln())).collect();
        let covered = left.len() as f64 / pts.len().max(1) as f64;
        if left.len() < 3 || covered < COVERED {
            continue;
        }
        left.sort_by(f64::total_cmp);
        let mid = left[left.len() / 2];
        let percent = 100.0 * (left.iter().map(|x| (x - mid).powi(2)).sum::<f64>() / left.len() as f64).sqrt();
        if best.as_ref().is_none_or(|b| percent < b.percent) {
            best = Some(Misfit { percent, start, covered });
        }
    }
    best
}

fn round(x: f64, digits: i32) -> f64 {
    let k = 10f64.powi(digits);
    (x * k).round() / k
}

fn gate(g: Gate, digits: i32, from: f64) -> Value {
    json!({ "value": round(g.value - from, digits), "fits": [round(g.range.0 - from, digits), round(g.range.1 - from, digits)], "ruled_out": g.needs > 1.0 })
}

/// How one plane measures up to curve `i`, and what to sort it by.
fn plane(p: &Place<'_>, i: usize, e: &Event, t: &Track, passes: &[Cpa], names: &HashMap<u32, String>) -> (f64, Value) {
    let (spec, prior, atm) = (EventSpec::from_event(e), p.params.assoc.t_start_prior, &p.params.atmosphere);
    let worst = |g: &[Gate; 3]| g.iter().map(|g| g.needs).fold(0.0, f64::max);
    // The pass that comes closest to what the curve asks for.
    let (cpa, gates) = passes
        .iter()
        .map(|c| (c, p.params.assoc.soft.measure(&spec, c, prior)))
        .min_by(|a, b| worst(&a.1).total_cmp(&worst(&b.1)))
        .expect("planes without a pass are left out");
    let fit = misfit(&e.ridge, t, p.obs, atm, prior);
    let start = fit.as_ref().map_or(p.nominal, |f| f.start);
    let heard = (e.ridge.t.first().copied().unwrap_or(0.0) + start, e.ridge.t.last().copied().unwrap_or(0.0) + start);
    let gap = t.points.windows(2).filter(|w| w[1].t >= heard.0 - PAD_S && w[0].t <= heard.1).map(|w| w[1].t - w[0].t).fold(0.0, f64::max);
    // A turning tone is compared with whole paths, and what follows from a straight pass is not asked.
    let follows = spec.tone.as_ref().map(|tone| !matches(tone, t, p.obs, atm, prior, p.params.track_radius_m).is_empty());
    let ruled_out: Vec<&str> = match follows {
        Some(true) => vec![],
        Some(false) => vec!["path"],
        None => ["distance", "speed", "start"].into_iter().zip(&gates).filter(|(_, g)| g.needs > 1.0).map(|(n, _)| n).collect(),
    };
    let of = |c: &&Candidate| c.track_ids.get(i).is_some_and(|id| *id == t.id);
    let scored = |c: &Candidate| json!({ "score": round(c.events[i].z, 2), "total": round(c.score, 2), "lat": round(c.lat_deg, 5), "lon": round(c.lon_deg, 5) });
    let here = |c: &&Candidate| crate::eval::distance_m(c.lat_deg, c.lon_deg, p.lat, p.lon) <= 1000.0 * HERE_KM;
    let row = json!({
        "id": t.id,
        "icao24": format!("{:06x}", t.icao24),
        "registration": names.get(&t.icao24),
        "type_code": t.type_code,
        "closest_utc": fmt_utc(cpa.t_emit),
        "ruled_out_by": ruled_out,
        "turning": follows.is_some(),
        "distance_m": gate(gates[0], 0, 0.0),
        "speed_mps": gate(gates[1], 1, 0.0),
        "start_s": gate(gates[2], 1, p.nominal),
        "curve_misfit_percent": fit.as_ref().map(|f| round(f.percent, 2)),
        "curve_covered": fit.as_ref().map(|f| round(f.covered, 2)),
        "curve_best_start_s": fit.as_ref().map(|f| round(f.start - p.nominal, 1)),
        "log": { "from_s": round(t.t_start() - p.nominal, 1), "to_s": round(t.t_end() - p.nominal, 1), "longest_gap_s": round(gap, 1), "closest_is_an_end": cpa.at_track_end },
        "scored_here": p.ranked.iter().filter(of).find(here).map(scored),
        "scored_best": p.ranked.iter().find(of).map(scored),
    });
    (fit.map_or(1e6 + cpa.slant_m, |f| f.percent), row)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::fit_cv;
    use crate::geo::{Geodetic, east_north, geodetic_to_ecef};
    use crate::track::{EngineClass, TrackPoint};

    const LAT: f64 = 40.0;
    const LON: f64 = -83.0;

    /// Eastwards at `v` m/s, `north` m off, above the microphone at 1000 + `t0`, logged from `from` to `to`.
    fn track(id: &str, icao24: u32, v: f64, north: f64, t0: f64, (from, to): (f64, f64)) -> Track {
        let (e, n) = east_north(LAT, LON);
        let o = obs() + crate::geo::up_vector(LAT, LON) * 500.0;
        let points = (0..80)
            .map(|i| f64::from(i) * 5.0 - 200.0)
            .filter(|t| (from..=to).contains(t))
            .map(|t| TrackPoint { t: 1000.0 + t, pos: o + e * (v * (t - t0)) + n * north, vel: e * v })
            .collect();
        Track { id: id.into(), icao24, type_code: None, engine: EngineClass::Piston, points }
    }

    fn obs() -> Vec3 {
        geodetic_to_ecef(Geodetic { lat_deg: LAT, lon_deg: LON, h_ell_m: 200.0 })
    }

    /// The curve `t` leaves in a recording started at 1000.
    fn heard(t: &Track) -> Event {
        let times: Vec<f64> = (0..240).map(|i| 1000.0 + 0.25 * f64::from(i)).collect();
        let f = emission::emissions(t, obs(), &times, &Atmosphere::default()).map(|e| 100.0 * e.unwrap().factor).collect();
        let ridge = Ridge { t: times.iter().map(|t| t - 1000.0).collect(), f_hz: f, snr: vec![5.0; 240] };
        let fit = fit_cv(&ridge, 343.0);
        Event { id: 3, ridge, harmonics: vec![1], fit, ridge_harmonic: 1, snr: 20.0, pass_p: 1.0, fit_span: None }
    }

    fn rows(tracks: &[Track]) -> Vec<Value> {
        let mut params = SearchParams::default();
        params.assoc.t_start_prior = (990.0, 1010.0);
        let e = [heard(&track("x", 1, 60.0, 800.0, 30.0, (-200.0, 200.0)))];
        let mut w = Why::default();
        let place = Place { what: "best spot", lat: LAT, lon: LON, obs: obs(), params: &params, events: &e, tracks, ranked: &[], nominal: 1000.0, duration_s: 60.0 };
        w.look(&place, &[(1, "N1".to_string())].into());
        assert_eq!(w.places[0]["curves"][0]["pass"], 3);
        w.places[0]["curves"][0]["planes"].as_array().unwrap().clone()
    }

    #[test]
    fn says_what_rules_a_plane_out() {
        let whole = (-200.0, 200.0);
        let r = rows(&[track("far", 2, 60.0, 6000.0, 30.0, whole), track("right", 1, 60.0, 800.0, 30.0, whole), track("late", 3, 60.0, 800.0, 100.0, whole)]);
        assert_eq!((&r[0]["id"], &r[0]["registration"]), (&json!("right"), &json!("N1")));
        assert_eq!(r[0]["ruled_out_by"], json!([]));
        assert!(r[0]["curve_misfit_percent"].as_f64().unwrap() < 0.1, "{}", r[0]);
        let of = |id: &str| r.iter().find(|x| x["id"] == id).unwrap();
        assert_eq!(of("far")["ruled_out_by"], json!(["distance"]));
        assert_eq!(of("late")["ruled_out_by"], json!(["start"]));
        assert_eq!(of("late")["distance_m"]["ruled_out"], json!(false));
    }

    #[test]
    fn a_pass_missing_from_the_log_shows() {
        let r = rows(&[track("right", 1, 60.0, 800.0, 30.0, (45.0, 200.0))]);
        assert_eq!((&r[0]["log"]["closest_is_an_end"], &r[0]["log"]["from_s"]), (&json!(true), &json!(45.0)));
        assert_eq!(r[0]["curve_misfit_percent"], Value::Null);
    }

    #[test]
    fn nothing_is_written_before_anything_is_heard() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = Why { dir: dir.path().join("out"), ..Why::default() };
        w.write(&Value::Null).unwrap();
        assert!(!w.dir.exists());
        w.lines = Some(json!({}));
        w.write(&Value::Null).unwrap();
        assert!(path(&w.dir).is_file());
        w.lines = None;
        w.write(&Value::Null).unwrap();
        assert!(!path(&w.dir).exists());
    }
}
