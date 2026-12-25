//! A search of the whole country at several times whose best matches are about equally good. There is no one place to
//! look closer at, so each is shown as a possible match from the quick nationwide search alone.

use anyhow::Result;

use super::cache::Cache;
use super::days::Plan;
use super::inputs::registrations;
use super::many::Fleet;
use super::nationwide::{MIN_RADIUS_KM, Rival};
use super::place::Area;
use super::possible::{MAX, Possible};
use super::report::{Clock, Code, Reason, Rejected, Report, matched};
use super::results::{self, ResultInput};
use super::run::load_tracks;
use super::ui::Ui;
use super::when::fmt_utc;
use crate::events::Event;

/// Writes the files of each of `rivals`, best first, and lists them in `rep`. `given` is the start time given.
#[allow(clippy::too_many_arguments, reason = "one caller")]
pub fn show(rep: &mut Report, dir: &std::path::Path, cache: &Cache, flights: &Fleet, plan: &Plan, events: &[Event], rivals: &[Rival], given: f64, ui: &dyn Ui) -> Result<()> {
    results::clear_possible(dir);
    for (rank, r) in (1..).zip(rivals.iter().take(MAX)) {
        let c = &r.best;
        let area = Area { lat: c.lat_deg, lon: c.lon_deg, radius_km: MIN_RADIUS_KM, label: format!("{:.4}, {:.4}", c.lat_deg, c.lon_deg) };
        let mut tracks = load_tracks(flights, &area, plan.load(&plan.windows[r.window]), ui)?;
        // Every flight for miles around would only hide the ones that matter here.
        tracks.retain(|t| c.track_ids.contains(&t.id));
        let used: Vec<Event> = r.events.iter().map(|&i| events[i].clone()).collect();
        let regs = registrations(&cache.typedb(), &tracks.iter().map(|t| t.icao24).collect::<Vec<_>>());
        let t_cpa: Vec<f64> = used.iter().map(|e| e.fit.best.t_cpa_arrive).collect();
        let aircraft = matched(c, &t_cpa, &tracks, &|icao| regs.get(&icao).cloned());
        let clock = Clock { start_unix: c.clock, start_utc: fmt_utc(c.clock), offset_from_given_s: c.clock - given };
        let mut one = Report::new(&rep.audio);
        one.reasons = vec![Reason { code: Code::Possible, message: "one of several flights that fit; not confirmed.".into() }];
        one.rejected = Some(Rejected { lat: c.lat_deg, lon: c.lon_deg, score: c.score });
        (one.duration_s, one.engine, one.area) = (rep.duration_s, rep.engine, Some(area));
        (one.events_found, one.events_used, one.tracks_considered) = (rep.events_found, used.len(), tracks.len());
        one.terrain = "as in the quick search of the whole country".into();
        one.air = "still air, as in the quick search of the whole country".into();
        (one.aircraft, one.clock) = (aircraft.clone(), Some(clock.clone()));
        let inp = ResultInput {
            report: &one,
            ranked: std::slice::from_ref(c),
            coarse_step_m: c.cell.step_m,
            events: &used,
            flown: &vec![None; used.len()],
            tracks: &tracks,
            window: (c.clock - 600.0, c.clock + rep.duration_s + 600.0),
            spec: None,
            dem: None,
            region: None,
        };
        results::write_map(&results::possible_dir(dir, rank), &inp)?;
        rep.possible.push(Possible { rank, lat: c.lat_deg, lon: c.lon_deg, score: c.score, score_gap: rivals[0].best.score - c.score, clock, aircraft });
    }
    Ok(())
}
