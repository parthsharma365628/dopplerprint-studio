//! No `--near`: find the area with `search::global::locate_global` over the cached ADS-B store, then the
//! regional locate runs there as if `--near` had been given. Policy: docs/research/global_search_2026-11-03.md
//! §Recommended locate (a point only for ≥ 2 agreeing passes, an unambiguous margin and a passed nationwide
//! decoy check; else candidates).

use anyhow::{Result, bail};

use super::NeedsInput;
use super::cache::Cache;
use super::decoy;
use super::place::Area;
use super::possible::{MAX, same_flights};
use super::days::Plan;
use super::ui::Ui;
use super::watch::Stopped;
use super::when::{StartPrior, fmt_utc};
use crate::audio::{Audio, log_spectrogram};
use crate::config::Config;
use crate::dem::Dem;
use crate::eval::distance_m;
use crate::events::Event;
use crate::search::global::{AMBIGUITY_MARGIN, GlobalInput, GlobalResult, StoreSource, locate_global};
use crate::search::hypothesis::UNEXPLAINED_ID;
use crate::search::pipeline::Candidate;
use crate::search::score::ScoringPlane;
use crate::search::{EventSpec, Scorer};

/// Regional radius around the nationwide answer (km): at least this, else the proposal's own radius.
pub(super) const MIN_RADIUS_KM: f64 = 5.0;
/// Candidates listed when the answer is ambiguous.
const SHOWN: usize = 5;
/// Start of the `NeedsInput` message asking for `--near` (`inputs::missing_fields` keys on it).
pub const ASK_NEAR: &str = "Searched the whole country:";

/// The best match of the whole country in one window, found from these of the passes heard.
pub struct Rival {
    pub window: usize,
    pub best: Candidate,
    pub events: Vec<usize>,
    /// Flights compared in that window.
    pub flights: usize,
}

pub enum Found {
    Area(Area, Vec<usize>),
    /// Different times searched give about equally good matches, best first; that in words; and the flights compared in all.
    Rivals { why: String, rivals: Vec<Rival>, flights: usize },
}

/// Windows side by side can find the same flights over the same spot: that is one match, not two. `each` is best first.
fn distinct(each: Vec<Rival>) -> Vec<Rival> {
    let mut out: Vec<Rival> = Vec::new();
    for r in each {
        let same = |o: &Rival| same_flights(&o.best, &r.best) && distance_m(o.best.lat_deg, o.best.lon_deg, r.best.lat_deg, r.best.lon_deg) <= 1000.0 * MIN_RADIUS_KM;
        if !out.iter().any(same) {
            out.push(r);
        }
    }
    out
}

/// `n` counts matches, not times: one match can come up at several of the times searched.
fn rivals_message(n: usize) -> String {
    format!(
        "searched the whole country, and {n} different matches fit about equally well (within {AMBIGUITY_MARGIN:.0} of the best), so there is no telling which was heard. Say roughly where it was recorded, or narrow the date or time.{}",
        if n > MAX { format!(" The best {MAX} are shown.") } else { String::new() }
    )
}

/// The area and the indices of `events` it was found from (`GlobalResult::events_used`). Every window of `plan` is
/// searched; decoys run only where flights are `covered`, that is on days already cached.
pub fn find_area(
    cache: &Cache,
    audio: &Audio,
    events: &[Event],
    plan: &Plan,
    covered: &dyn Fn((f64, f64)) -> bool,
    cfg: &Config,
    ui: &dyn Ui,
) -> Result<Found> {
    let specs: Vec<EventSpec> = events.iter().map(EventSpec::straight).collect();
    let plane = ScoringPlane::new(&log_spectrogram(audio, &cfg.spec), &cfg.search.score);
    let scorer = Scorer::new(&plane, cfg.search.backend)?;
    let source = StoreSource { store: cache.store(), extra: Vec::new() };
    let national_path = cache.dem_dir().join("5070/conus_1000m.u16");
    let national = national_path.exists().then(|| Dem::open(&national_path)).transpose()?;
    let mut sp = cfg.search.clone();
    sp.assoc.silence.measure_recording(audio, &cfg.spec);
    let run = |w: &StartPrior| {
        if ui.stopped() {
            bail!(Stopped);
        }
        let inp = GlobalInput {
            scorer: &scorer,
            events: &specs,
            source: &source,
            prior: (w.lo, w.hi),
            duration_s: audio.duration_s(),
            dem: None,
            national: national.as_ref(),
            flat_h_ell_m: None,
        };
        locate_global(&inp, &sp, &cfg.global)
    };
    let score = |r: &GlobalResult| r.best.as_ref().map_or(f64::NEG_INFINITY, |b| b.score);
    let n = plan.windows.len();
    let mut found: Option<GlobalResult> = None;
    let mut each: Vec<Rival> = Vec::new();
    let mut flights = 0;
    for (i, w) in plan.windows.iter().enumerate() {
        if n > 1 {
            ui.step("nationwide", 0.3 + 0.15 * i as f64 / n as f64, &format!("Searching the whole country, {} of {n}: {}", i + 1, fmt_utc(w.lo)));
        }
        let r = run(w)?;
        flights += r.stats.tracks;
        each.extend(r.best.clone().map(|best| Rival { window: i, best, events: r.events_used.clone(), flights: r.stats.tracks }));
        if found.as_ref().is_none_or(|f| score(&r) > score(f)) {
            found = Some(r);
        }
    }
    let res = found.expect("a plan has a window");
    let Some(b) = res.best.as_ref().filter(|_| !res.ambiguous) else {
        return Err(NeedsInput(ambiguous_message(&res, &why_ambiguous(&res, events.len()))).into());
    };
    each.retain(|r| b.score - r.best.score < AMBIGUITY_MARGIN);
    each.sort_by(|x, y| y.best.score.total_cmp(&x.best.score));
    let each = distinct(each);
    if each.len() > 1 {
        return Ok(Found::Rivals { why: rivals_message(each.len()), rivals: each, flights });
    }
    // A nationwide match is the best of thousands of flights; the regional decoy only replays one area.
    let shifts = plan.shifts(covered, decoy::NATIONWIDE);
    let mut again = |d: f64| {
        let mut top: Option<f64> = None;
        for i in 0..n {
            top = top.into_iter().chain(run(&plan.moved(i, d))?.best.map(|c| c.score)).reduce(f64::max);
        }
        Ok(decoy::Outcome::Searched(top))
    };
    let check = decoy::check(b.score, &shifts, decoy::NATIONWIDE, false, &mut again)?;
    // A decoy is one more distinct rival, so it must be beaten by the same margin as a rival region.
    if let Some(d) = check.filter(|d| !d.passed_by(AMBIGUITY_MARGIN)) {
        let why = format!(
            "flights logged {:.0} min from the given start fit as well as the best match (margin {:.1}), so it may be chance",
            d.shifts_s.iter().map(|s| s.abs()).fold(0.0, f64::max) / 60.0,
            d.margin.unwrap_or(0.0)
        );
        return Err(NeedsInput(ambiguous_message(&res, &why)).into());
    }
    let r = res.regions.first().map_or(0.0, |o| res.proposals[o.proposal].region.radius_m / 1000.0);
    let label = format!("the nationwide match ({:.4}, {:.4})", b.lat_deg, b.lon_deg);
    Ok(Found::Area(Area { lat: b.lat_deg, lon: b.lon_deg, radius_km: r.max(MIN_RADIUS_KM), label }, res.events_used.clone()))
}

/// Passes among `idx` that are independent fixes: one whose ridge overlaps an already counted one by more than
/// half the shorter span counts once (one aircraft's unmerged harmonics, or two that a pass cannot separate).
pub fn independent_passes(events: &[Event], idx: &[usize]) -> usize {
    let span = |i: usize| {
        let t = &events[i].ridge.t;
        (t.first().copied().unwrap_or(0.0), t.last().copied().unwrap_or(0.0))
    };
    let mut counted: Vec<(f64, f64)> = Vec::new();
    for &i in idx {
        let (a0, a1) = span(i);
        let overlaps = counted.iter().any(|&(b0, b1)| (a1.min(b1) - a0.max(b0)) > 0.5 * (a1 - a0).min(b1 - b0));
        if !overlaps {
            counted.push((a0, a1));
        }
    }
    counted.len()
}

fn why_ambiguous(res: &GlobalResult, n_events: usize) -> String {
    if res.stats.n_max < 2 {
        format!("only one of the {n_events} passes heard can be matched at a time, so flights in several places fit")
    } else {
        format!("no spot beats the next distinct one by a clear margin ({:.1}), so flights in several places fit", res.margin.unwrap_or(0.0))
    }
}

fn ambiguous_message(res: &GlobalResult, why: &str) -> String {
    let mut s = format!("{ASK_NEAR} {why}. Add --near (a city or state), narrow --start, or record longer to catch a second aircraft. Candidates:");
    let flights = |ids: &[String]| ids.iter().filter(|id| id.as_str() != UNEXPLAINED_ID).cloned().collect::<Vec<_>>().join(" + ");
    for c in res.regions.iter().filter_map(|r| r.best.as_ref()).take(SHOWN) {
        s.push_str(&format!("\n  {:.4}, {:.4}  flights {}  score {:.1}", c.lat_deg, c.lon_deg, flights(&c.track_ids), c.score));
    }
    if res.regions.iter().all(|r| r.best.is_none()) {
        for p in res.proposals.iter().take(SHOWN) {
            let ids: Vec<String> = p.flights.iter().filter_map(|f| f.first().cloned()).collect();
            s.push_str(&format!("\n  {:.4}, {:.4}  flights {}", p.region.lat_deg, p.region.lon_deg, flights(&ids)));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{FitParams, Ridge, fit_cv_with};

    fn event(t0: f64, t1: f64) -> Event {
        let ridge = Ridge { t: vec![t0, t1], f_hz: vec![110.0, 100.0], snr: vec![5.0, 5.0] };
        let fit = fit_cv_with(&ridge, 343.0, &FitParams::default());
        Event { id: 0, ridge, harmonics: vec![1], fit, ridge_harmonic: 1, snr: 10.0, pass_p: 1.0, fit_span: None }
    }

    #[test]
    fn the_same_flights_over_the_same_spot_are_one_match() {
        let rival = |window: usize, lat_deg: f64, ids: &[&str]| Rival {
            window,
            best: Candidate {
                cell: crate::geo::albers::Cell { ix: 0, iy: 0, step_m: 25 },
                lat_deg,
                lon_deg: -83.0,
                score: 30.0 - window as f64,
                raw: 30.0,
                clock: 3600.0 * window as f64,
                track_ids: ids.iter().map(|s| s.to_string()).collect(),
                events: Vec::new(),
                unexplained: 0,
                capped: false,
            },
            events: vec![0, 1],
            flights: 9,
        };
        let each = vec![rival(0, 40.0, &["a", "b"]), rival(1, 40.01, &["b", "a"]), rival(2, 40.2, &["a", "b"]), rival(3, 40.0, &["a", "c"])];
        assert_eq!(distinct(each).iter().map(|r| r.window).collect::<Vec<_>>(), [0, 2, 3], "far apart, or another flight, is another match");
        assert!(rivals_message(3).contains("3 different matches fit") && !rivals_message(3).contains("times"));
    }

    #[test]
    fn overlapping_passes_count_once() {
        // N60RS_R11: ridges 6–92 s and 31–69 s are one fix; Oyster Bay's passes 15 min apart are two.
        let same = [event(6.0, 92.0), event(31.0, 69.0)];
        assert_eq!(independent_passes(&same, &[0, 1]), 1);
        let apart = [event(2124.0, 2241.0), event(3032.0, 3092.0)];
        assert_eq!(independent_passes(&apart, &[0, 1]), 2);
        let brush = [event(0.0, 40.0), event(35.0, 90.0)];
        assert_eq!(independent_passes(&brush, &[0, 1]), 2);
    }
}
