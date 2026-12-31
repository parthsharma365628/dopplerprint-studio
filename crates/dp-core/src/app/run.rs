//! The locate steps: inputs → decode → discover → ADS-B (cached/fetched) → search → report → files.

use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Context, Result, bail, ensure};

use super::cache::Cache;
use super::claim;
use super::clock;
use super::days::Plan;
use super::decoy::{self, Outcome, Verdict};
use super::fetch::FetchOptions;
use super::flights::{self, MAX_ALT_M};
use super::many::{self, Fleet};
use super::possible::{self, Possible};
use super::engine::Engine;
use super::flown::{TURNED_DEG, flown};
use super::inputs::{Given, around, claimed, given_start, registrations, resolve_area, start_prior, terrain};
use super::nationwide;
use super::place::Area;
use super::posterior;
use super::report::{self, Check, Clock, Code, PassesFrom, Rejected, Report, Status, alternatives, location, matched};
use super::results::{self, ResultInput};
use super::together::{self, First, Together};
use super::tracing::{Heard, PassSpec};
use super::ui::Ui;
use super::watch::{Stopped, Watch};
use super::weather::{Air, describe_used, model_atmosphere};
use super::when::{fmt_utc, StartPrior};
use super::why::{self, Why};
use super::{LocateRequest, NeedsInput};
use crate::adsb::flightlog::{self, FlightLog, merge};
use crate::adsb::TrackQuery;
use crate::audio::{self, Audio};
use crate::config::Config;
use crate::dem::{Dem, geoid_undulation};
use crate::geo::{Geodetic, geodetic_to_ecef};
use crate::events::{DiscoverConfig, Event, noisy, select};
use crate::search::global::AMBIGUITY_MARGIN;
use crate::search::hypothesis::UNEXPLAINED_ID;
use crate::search::pipeline::Candidate;
use crate::search::{self, Ears, EventSpec, Region, SearchParams, SearchResult, Sound};
use crate::track::Track;

/// ADS-B loaded beyond the start prior and the recording, so passes at the edges have whole tracks.
const TRACK_MARGIN_S: f64 = 900.0;
/// Tracks loaded this far beyond the search radius (audibility plus margin).
pub(super) const TRACK_REACH_M: f64 = 15_000.0;
/// Quieter than one step of 16-bit audio.
const SILENT: f32 = 1.0 / 32768.0;
/// Below this a recording without a pass is reported as too short.
pub(super) const SHORT_S: f64 = 15.0;

/// Different best flights whose rankings are kept from a search of many windows. Only the best of them can hold an answer or a possible one.
const KEPT: usize = 6;

/// One window's search that matched something.
struct Hit {
    /// Which window of the plan.
    window: usize,
    res: SearchResult,
    used: Vec<Event>,
    params: SearchParams,
    air: Air,
}

impl Hit {
    fn best(&self) -> &Candidate {
        &self.res.ranked[0]
    }
}

/// The windows `req` asks for.
pub(super) fn plan(req: &LocateRequest, prior: &StartPrior, duration_s: f64) -> Result<Plan, NeedsInput> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(f64::INFINITY, |d| d.as_secs_f64());
    Plan::new(prior, req.days, duration_s, TRACK_MARGIN_S, now)
}

pub fn run(req: &LocateRequest, ui: &dyn Ui) -> Result<Report> {
    let started = Instant::now();
    let mut rep = Report::new(&req.audio.display().to_string());
    let mut why = Why { dir: out_dir(req), ..Why::default() };
    if let Err(e) = steps(req, ui, &mut rep, &mut why, started) {
        let n = e.downcast::<NeedsInput>()?;
        rep.status = Status::NeedsInput;
        rep.message = Some(n.0);
    }
    rep.runtime_s = started.elapsed().as_secs_f64();
    if rep.status != Status::NeedsInput
        && let Err(e) = why.write(&serde_json::to_value(&rep)?)
    {
        // Only there for looking into a result, so its loss is no reason to lose the result too.
        ui.info(&format!("the notes on how this result came about couldn't be saved: {e:#}"));
    }
    Ok(rep)
}

fn steps(req: &LocateRequest, ui: &dyn Ui, rep: &mut Report, why: &mut Why, started: Instant) -> Result<()> {
    ensure!(req.audio.is_file(), "no such file: {}", req.audio.display());
    req.check()?;
    let cache = Cache::resolve(req.cache.as_deref())?;
    let mut cfg = match &req.config {
        Some(path) => Config::from_toml(&std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?)?,
        None => Config::default(),
    };
    cfg.search.backend = req.backend.unwrap_or(cfg.search.backend);
    let cfg = cfg;
    let given = given_start(req)?;
    together::refuse(req)?;
    let mut near = req.near.is_some().then(|| resolve_area(req, &cache, ui)).transpose()?;
    rep.area = near.clone();
    let claimed = claimed(req, &cache, ui)?;
    // Said now for the ways out before a search; replaced once there is an answer to compare with.
    rep.claim = claimed.clone().map(|c| claim::judge(rep, None, c));
    let claimed_at = claimed.as_ref().map(|c| (c.place.lat, c.place.lon));
    if let (None, Some(c)) = (&near, &claimed) {
        near = Some(around(&c.place, req.radius_km)?);
        rep.area = near.clone();
    }
    let logs = req.flight_logs.iter().zip(0..).map(|(p, i)| own_log(p, i)).collect::<Result<Vec<_>>>()?;
    rep.flight_logs = logs.iter().map(|l| l.name.clone()).collect();
    if !logs.is_empty() && near.is_none() {
        return Err(NeedsInput("your own flight log can only be used with a place to search near; add --near.".into()).into());
    }
    rep.engine = req.engine;
    if req.engine != Engine::Standard && near.is_none() {
        return Err(NeedsInput("the geodoppler engine needs a place to search near; add --near, or use --engine standard to search the whole country.".into()).into());
    }

    let mut dcfg = req.tuning.as_ref().map_or_else(|| Ok(DiscoverConfig::default()), |t| t.config())?;
    dcfg.front.mains_hz = req.mains_hz.or(dcfg.front.mains_hz);
    ui.step("audio", 0.05, &format!("Reading {}...", req.audio.display()));
    let (audio, info) = audio::decode_band(&req.audio, dcfg.front.f_max)?;
    if info.cut_short {
        ui.info(&format!("this file seems damaged: only its first {} could be read, and the rest is left out", super::when::fmt_duration(audio.duration_s())));
    }
    if info.jumped {
        ui.info("the times in this file jump by many minutes. What comes after the jump is taken to follow at once, so passes there may not match: cut the file at the jump and search the parts one by one");
    }
    rep.duration_s = audio.duration_s();
    let prior = start_prior(&given, req.start_tolerance.as_deref(), rep.duration_s)?;
    rep.start = Some(prior.clone());
    let mut plan = plan(req, &prior, rep.duration_s)?;

    ui.step("passes", 0.15, "Listening for aircraft passes...");
    let tuned = req.tuning.as_ref().is_some_and(|t| !t.is_default());
    rep.passes_from = if req.passes.is_some() { PassesFrom::Edited } else if tuned { PassesFrom::Tuned } else { PassesFrom::Engine };
    let heard = Heard::new(audio, &dcfg, req.tuning.clone().unwrap_or_default());
    // Curves drawn by hand were not found by the second listen, though they are measured on its picture.
    let levelled = heard.again && req.passes.as_ref().is_none_or(|p| p.iter().any(|p| matches!(p, PassSpec::Found { .. })));
    if levelled {
        ui.info("nothing usable was heard at first; a plane was heard after levelling out the background noise");
    }
    let events = match &req.passes {
        Some(p) => heard.events(p)?,
        None => heard.found.clone(),
    };
    why.lines = Some(heard.lines(req.max_events));
    let Heard { audio, spec, .. } = heard;
    rep.events_found = events.len();
    if events.is_empty() {
        return stop(rep, Code::NoPasses, &no_passes(&audio));
    }
    let events: Vec<Event> = match req.passes {
        Some(_) => events,
        None => select(&events, req.max_events).into_iter().map(|i| events[i].clone()).collect(),
    };
    (rep.levelled, rep.noisy) = (levelled, levelled || noisy(&events));

    let fo = FetchOptions { offline: req.offline, yes: req.yes, keep_raw: req.keep_raw, max_cache_gb: req.max_cache_gb };
    let reach = near.as_ref().map(|a| flights::bbox(a, TRACK_REACH_M));
    // Several recordings each fit a clock of their own, and were measured without this.
    // Someone who gives a start to a few seconds may still have a clock that is a minute out, so look a little wider too.
    let mut looser = match given {
        Given::User(_) if near.is_some() && req.also.is_empty() && req.engine == Engine::Standard && !plan.many() => clock::looser(&prior).map(|w| self::plan(req, &w, rep.duration_s)).transpose()?,
        _ => None,
    };
    let (flights, skipped) = many::gather(&cache, req, reach, looser.as_mut().unwrap_or(&mut plan), &fo, ui)?;
    rep.flights = flights.info();
    let many = plan.many() || !skipped.is_empty();
    rep.days = (many || req.days > 1).then(|| super::days::Days { skipped, ..plan.report() });
    let nationwide = near.is_none();
    let (area, events) = match near {
        Some(a) => (a, events),
        None => {
            ui.step("nationwide", 0.3, "No --near given: searching the whole country for flights that fit...");
            let (a, used) = match nationwide::find_area(&cache, &audio, &events, &plan, &|w| flights.covers(w), &cfg, ui)? {
                nationwide::Found::Area(a, used) => (a, used),
                nationwide::Found::Rivals { why, rivals, flights: compared } => {
                    rep.tracks_considered = compared;
                    let dir = req.out.clone().unwrap_or_else(|| default_out(req));
                    super::rivals::show(rep, &dir, &cache, &flights, &plan, &events, &rivals, prior.nominal, ui)?;
                    return stop(rep, Code::OtherTime, &why);
                }
            };
            ui.info(&format!("nationwide match near {:.4}, {:.4}; refining there", a.lat, a.lon));
            rep.area = Some(a.clone());
            // Refine on the passes the nationwide answer was built from; dropping by SNR would shed a faint real one.
            (a, used.into_iter().map(|i| events[i].clone()).collect())
        }
    };
    let mut flew = vec![false; logs.len()];
    let mut load = |w: (f64, f64)| -> Result<Vec<Track>> {
        let mut tracks = load_tracks(&flights, &area, w, ui)?;
        flew.iter_mut().zip(merge(&mut tracks, &logs, w)).for_each(|(all, now)| *all |= now);
        Ok(tracks)
    };
    let loaded = looser.as_ref().unwrap_or(&plan);
    let tracks = loaded.windows.iter().map(|w| load(loaded.load(w))).collect::<Result<Vec<_>>>()?;
    for ((l, name), _) in logs.iter().zip(&mut rep.flight_logs).zip(&flew).filter(|(_, flew)| !**flew) {
        ui.info(&format!("{}: no positions around the time of the recording; check that its times are in UTC", l.name));
        name.push_str(" (not used: no positions at that time)");
    }
    rep.tracks_considered = tracks.iter().map(Vec::len).sum();
    if let Some(d) = &mut rep.days {
        d.empty = tracks.iter().filter(|t| t.is_empty()).count();
    }
    let (from, to) = (plan.windows[0].lo, plan.windows[plan.windows.len() - 1].hi);
    if rep.tracks_considered == 0 {
        let msg = format!(
            "no aircraft in the ADS-B data near {} between {} and {}.",
            area.label,
            fmt_utc(from - TRACK_MARGIN_S),
            fmt_utc(to + rep.duration_s + TRACK_MARGIN_S)
        );
        return stop(rep, Code::NoFlights, &msg);
    }

    let (dem, terrain_note) = terrain(req, &cache, &area, ui)?;
    rep.terrain = terrain_note;
    let specs: Vec<EventSpec> = events.iter().map(EventSpec::from_event).collect();
    let params = |w: &StartPrior| {
        let mut p = search_params(&cfg, w, &area);
        let air = model_atmosphere(req, &cache, &area, dem.as_ref(), if many { 0.5 * (w.lo + w.hi) } else { w.nominal } + 0.5 * audio.duration_s(), p.atmosphere, if w.lo == plan.windows[0].lo { ui } else { &super::QuietUi });
        p.atmosphere = air.atmosphere;
        p.assoc.allow_unexplained_discovered(&specs);
        (p, air)
    };
    let mut shifts = plan.shifts(&|w| flights.covers(w), decoy::REGIONAL_SHIFTS);
    let together = if req.also.is_empty() {
        None
    } else {
        let (p, first) = (params(&plan.windows[0]).0, &plan.windows[0]);
        if many {
            return Err(NeedsInput("recordings can only be searched together when the start of each is known to within 3 hours.".into()).into());
        }
        let first = First { audio: &audio, events: &events, prior: first, params: &p, shifts: &shifts, heard: rep.events_found, noisy: rep.noisy };
        let load = Box::new(|w| load_tracks(&flights, &area, w, ui));
        Some(Together::new(req, &cache, &cfg, &area, dem.as_ref(), &first, load, &logs, &fo, ui)?)
    };
    let heading = |air: &Air, rep: &mut Report| {
        rep.air = air.source.clone();
        ui.step("search", 0.5, &format!(
            "Matching {} pass{} against {} flights within {:.0} km of {}{}...",
            events.len(),
            if events.len() == 1 { "" } else { "es" },
            rep.tracks_considered,
            area.radius_km,
            area.label,
            if many { format!(", in {} searches from {} to {}", plan.windows.len(), fmt_utc(from), fmt_utc(to)) } else { String::new() }
        ));
    };
    // Together prepares every recording itself, and the geodoppler engine hears in its own way.
    let sound = (together.is_none() && req.engine == Engine::Standard).then(|| Sound::new(&audio, &cfg.spec, &cfg.search));
    let ears = sound.as_ref().map(|s| Ears::new(s, cfg.search.backend)).transpose()?;
    let search = |tracks: &[Track], p: &SearchParams, quick: bool, watch: &mut Watch<'_>| match req.engine {
        Engine::Standard => search_dropping_weakest(ears.as_ref().expect("prepared above"), events.clone(), tracks, &area, dem.as_ref(), p, quick, watch),
        Engine::Geodoppler => {
            let mut seen = |done, of| watch.seen(done, of);
            match search::geodoppler::locate(&audio, &events, tracks.to_vec(), search_region(&area), dem.as_ref(), p, &mut seen) {
                Some(res) => Ok((res, events.clone())),
                None => bail!(Stopped),
            }
        }
    };
    let checks = if shifts.is_empty() && many { 0.0 } else { decoy::REGIONAL as f64 * if sound.as_ref().is_some_and(Sound::looks_roughly) { decoy::QUICK_SHARE } else { 1.0 } };
    let mut watch: Option<Watch<'_>> = None;
    let (mut hits, mut abstained): (Vec<Hit>, bool) = (Vec::new(), false);
    // The best of every window, also of those whose ranking isn't kept.
    let mut bests: Vec<Candidate> = Vec::new();
    // The last window that matched nothing, for looking into why.
    let mut unmatched: Option<(usize, SearchParams, Vec<Event>, Vec<Candidate>)> = None;
    for (i, w) in plan.windows.iter().enumerate() {
        if ui.stopped() {
            bail!(Stopped);
        }
        if tracks[i].is_empty() {
            continue;
        }
        let (params, air) = params(w);
        let watch = watch.get_or_insert_with(|| {
            heading(&air, rep);
            Watch::new(ui, "search", "Searching", (0.5, 0.7), tracks.iter().filter(|t| !t.is_empty()).count()).warn(checks, shorter(&prior, &area, many))
        });
        let (res, used) = match &together {
            Some(t) => (t.answer(watch)?, events.clone()),
            None => search(&tracks[i], &params, false, watch)?,
        };
        if let Some(t) = &together {
            (rep.tracks_considered, rep.recordings) = (t.flights.get(), t.parts(&cache));
            rep.noisy |= rep.recordings.iter().any(|p| p.role == together::Role::Backs && p.noisy);
        }
        watch.round += 1;
        rep.cells_scored += res.cells_scored;
        rep.timing += res.timing;
        rep.device = res.device.clone();
        rep.events_used = used.len();
        if hits.is_empty() && (res.abstains() || res.ranked.is_empty()) {
            unmatched = Some((i, params.clone(), used.clone(), res.ranked.clone()));
        }
        if res.abstains() {
            abstained = true;
            continue;
        }
        let Some(best) = res.ranked.first() else { continue };
        bests.push(best.clone());
        hits.push(Hit { window: i, res, used, params, air });
        hits.sort_by(|a, b| b.best().score.total_cmp(&a.best().score));
        let mut keep = possible::keep(&hits.iter().map(Hit::best).collect::<Vec<_>>(), KEPT).into_iter();
        hits.retain(|_| keep.next().unwrap_or(false));
    }
    // How the planes near a place measure up, for whoever looks into the result. Judged as the standard engine does.
    let mut look = |what: &str, (lat, lon): (f64, f64), window: usize, params: &SearchParams, events: &[Event], ranked: &[Candidate]| {
        if req.engine != Engine::Standard {
            return;
        }
        let ground = dem.as_ref().and_then(|d| d.height_ellipsoid_latlon(lat, lon)).unwrap_or(params.flat_h_ell_m);
        let obs = geodetic_to_ecef(Geodetic { lat_deg: lat, lon_deg: lon, h_ell_m: ground + params.mic_height_m });
        let icaos: Vec<u32> = tracks[window].iter().map(|t| t.icao24).collect();
        let place = why::Place { what, lat, lon, obs, params, events, tracks: &tracks[window], ranked, nominal: prior.nominal, duration_s: audio.duration_s() };
        why.look(&place, &registrations(&cache.typedb(), &icaos));
    };
    let mut other_starts: Option<Hit> = None;
    if let Some(wide) = looser {
        ui.step("clock", 0.68, "Checking the start time against the sound...");
        let mut again = |w: &StartPrior| -> Result<Hit> {
            let (params, air) = params(w);
            let (res, used) = search(&tracks[0], &params, false, &mut Watch::new(ui, "clock", "Checking the start time", (0.68, 0.7), 1))?;
            rep.cells_scored += res.cells_scored;
            rep.timing += res.timing;
            Ok(Hit { window: 0, res, used, params, air })
        };
        let hit = again(&wide.windows[0])?;
        let mut off = !hit.res.abstains() && clock::suspect(&hit.res.ranked, &prior);
        if off {
            let within = if prior.hi - prior.lo < 2.0 * clock::COMPARABLE_S { Some(again(&clock::around(&prior, clock::COMPARABLE_S))?) } else { None };
            let within = within.as_ref().or(hits.first()).and_then(|h| h.res.ranked.first());
            off = clock::wrong(&hit.res.ranked, within.map(|c| c.score));
        }
        if off {
            // From here on this is a search of the looser window, so the chance check is as wide as well.
            plan = wide;
            shifts = plan.shifts(&|w| flights.covers(w), decoy::REGIONAL_SHIFTS);
            rep.clock_check = clock::describe(&hit.res.ranked, hit.best(), &prior, true);
            hits = vec![hit];
        } else if !hit.res.abstains() && !hit.res.ranked.is_empty() {
            other_starts = Some(hit);
        }
    }
    let loosen = match &other_starts {
        Some(_) if hits.is_empty() => format!(" A flight does fit if the recording started up to {:.0} minutes earlier or later, so the clock may have been off: allow more give or take.", clock::REACH_S / 60.0),
        _ => String::new(),
    };
    if let (true, Some((window, params, used, ranked))) = (hits.is_empty(), &unmatched) {
        let at = claimed_at.map_or(("middle of the search area", (area.lat, area.lon)), |c| ("claimed place", c));
        look(at.0, at.1, *window, params, used, ranked);
    }
    if hits.is_empty() && abstained {
        return stop(rep, Code::UnknownAircraft, &format!("no logged flight explains the passes heard better than an unknown aircraft would; no location is reported.{loosen}"));
    }
    let Some(hit) = hits.first() else {
        let msg = format!(
            "none of the {} passes heard matches a logged flight within {:.0} km of {} for a start between {} and {}; check --start (and its UTC offset) and --near.{loosen}",
            rep.events_found,
            area.radius_km,
            area.label,
            fmt_utc(from),
            fmt_utc(to)
        );
        return stop(rep, Code::NoMatch, &msg);
    };
    let (res, used, best) = (&hit.res, &hit.used, hit.best());
    rep.events_used = used.len();

    rep.location = Some(location(best));
    look("best spot", (best.lat_deg, best.lon_deg), hit.window, &hit.params, used, &res.ranked);
    if let Some(at) = claimed_at {
        look("claimed place", at, hit.window, &hit.params, used, &res.ranked);
    }
    if rep.clock_check.is_none() && req.also.is_empty() && matches!(given, Given::User(_)) && !nationwide && !many && req.engine == Engine::Standard {
        rep.clock_check = clock::describe(&other_starts.as_ref().unwrap_or(hit).res.ranked, best, &prior, false);
    }
    let flown_of = |hit: &Hit, c: &Candidate| -> Vec<Option<super::flown::Flown>> {
        let obs = search::pipeline::cell_observer(c.cell, dem.as_ref(), &hit.params).2;
        let each = hit.used.iter().zip(&c.track_ids).map(|(e, id)| {
            let f = flown(e, tracks[hit.window].iter().find(|t| &t.id == id)?, obs, &hit.params.atmosphere, c.clock)?;
            // The straight fit describes a straight pass better than a path sampled at one spot does.
            e.turns().then_some(f)
        });
        each.collect()
    };
    let flown = flown_of(hit, best);
    // Only a turn that was matched along the flight's path says anything about the region or the side.
    let turned = flown.iter().flatten().any(|f| f.turned_deg >= TURNED_DEG);
    // The 90% area is calibrated for the standard engine's scores only.
    let calibrated = (req.engine == Engine::Standard).then(|| posterior::posterior(&res.ranked, &search_region(&area), hit.params.coarse_step_m, together.as_ref().map_or(used.len(), Together::passes), turned)).flatten();
    let backed = together.as_ref().map_or(1, Together::count_backing);
    let calibrated = calibrated.map(|(p, inside, rows)| (if backed > 1 { p.of_several() } else { p }, inside, rows));
    rep.posterior = calibrated.as_ref().map(|c| c.0.clone());
    rep.air = describe_used(&hit.air, best, &tracks[hit.window], dem.as_ref());
    let (alts, margin) = alternatives(&res.ranked, req.engine.window());
    // The best of the other windows counts as an alternative too, unless it is the same flight going by.
    let rival = bests.iter().filter(|c| c.track_ids != best.track_ids).map(|c| best.score - c.score).reduce(f64::min).filter(|_| many);
    let margin = margin.into_iter().chain(rival.filter(|m| *m <= req.engine.window())).reduce(f64::min);
    let sure = |decoy: Option<&decoy::DecoyCheck>| Some(req.engine.confidence(margin, best.score, used.len() - best.unexplained, decoy));
    (rep.alternatives, rep.confidence) = (alts, sure(None));
    let details = |hit: &Hit, c: &Candidate, flown: &[Option<super::flown::Flown>]| {
        let tracks = &tracks[hit.window];
        let icaos: Vec<u32> = tracks.iter().filter(|t| c.track_ids.contains(&t.id)).map(|t| t.icao24).collect();
        let mut regs = registrations(&cache.typedb(), &icaos);
        regs.extend(logs.iter().zip(&flew).filter(|(_, flew)| **flew).map(|(l, _)| (l.icao24, l.name.clone())));
        let t_cpa: Vec<f64> = hit.used.iter().zip(flown).map(|(e, f)| f.as_ref().map_or(e.fit.best.t_cpa_arrive, |f| f.t_closest_s)).collect();
        let clock = Clock { start_unix: c.clock, start_utc: fmt_utc(c.clock), offset_from_given_s: c.clock - prior.nominal };
        (matched(c, &t_cpa, tracks, &|icao| regs.get(&icao).cloned()), clock)
    };
    let (aircraft, clock) = details(hit, best, &flown);
    (rep.aircraft, rep.clock) = (aircraft, Some(clock));
    let explained = |i: &(usize, &search::score::EventScore)| best.track_ids[i.0] != UNEXPLAINED_ID;
    let weakest = best.events.iter().enumerate().filter(explained).min_by(|a, b| a.1.z.total_cmp(&b.1.z));
    match weakest {
        _ if together.as_ref().is_some_and(|t| !t.first_counts()) => rep.doubt(
            Code::NotWithOthers,
            "this recording doesn't fit the spot the others agree on: its start time may be wrong, it may be from somewhere else, or its plane may be missing from the flight log. Search the others without it.",
        ),
        // Each of them already has a clear match.
        _ if backed > 1 => rep.status = Status::Found,
        Some((i, w)) if w.z < req.engine.min_event() => {
            rep.doubt(Code::WeakFit, format!(
                "the best spot explains pass {} only weakly (match {:.2} < {:.2}).",
                i + 1,
                w.z,
                req.engine.min_event()
            ));
        }
        _ if nationwide && nationwide::independent_passes(used, &best.events.iter().enumerate().filter(explained).map(|(i, _)| i).collect::<Vec<_>>()) < 2 => {
            rep.doubt(
                Code::SinglePass,
                "without --near only an answer matched by two or more separate passes is trusted, and here one pass (or two at the same moment) matched. Say roughly where it was recorded to confirm it.",
            );
        }
        _ if rival.is_some_and(|m| m < req.engine.rival_margin(best.score)) => {
            rep.doubt(Code::OtherTime, "a flight at another of the times searched fits these passes nearly as well as the best one, so there is no telling which of them was heard.");
        }
        _ => rep.status = Status::Found,
    }
    if rep.status == Status::Found {
        if let Some((lat, lon)) = rep.posterior.as_ref().map(|p| (p.answer.lat, p.answer.lon)).or(rep.location.as_ref().map(|l| (l.lat, l.lon))) {
            let mut planes: Vec<String> = rep.aircraft.iter().map(|m| m.registration.clone().unwrap_or_else(|| m.icao24.clone())).collect();
            planes.sort();
            planes.dedup();
            ui.first_match(lat, lon, &format!("First match, still checking: {lat:.4}, {lon:.4}, from {}. It may still turn out to be chance.", planes.join(" and ")));
        }
        ui.step("decoys", 0.7, "Checking the match beats chance: same search against flights from other times...");
        let mut watch = Watch::new(ui, "decoys", "Checking other times", (0.7, 0.97), decoy::REGIONAL * plan.windows.len());
        // One round repeats the whole search, so that searching more start times also gives chance more tries.
        let mut search_decoy = |d: f64| -> Result<Outcome> {
            if let Some(t) = &together {
                let o = t.moved(d, &mut watch)?;
                if o == Outcome::Skipped { watch.skip() } else { watch.round += 1 }
                return Ok(o);
            }
            let moved: Vec<StartPrior> = (0..plan.windows.len()).map(|i| plan.moved(i, d)).collect();
            let decoys = moved
                .iter()
                .map(|w| {
                    let mut t = load_tracks(&flights, &area, plan.load(w), ui)?;
                    merge(&mut t, &logs, plan.load(w));
                    Ok(t)
                })
                .collect::<Result<Vec<_>>>()?;
            if (decoys.iter().map(Vec::len).sum::<usize>() as f64) < decoy::MIN_TRAFFIC * rep.tracks_considered as f64 {
                moved.iter().for_each(|_| watch.skip());
                return Ok(Outcome::Skipped);
            }
            let mut top: Option<f64> = None;
            for (w, tracks) in moved.iter().zip(&decoys) {
                if ui.stopped() {
                    bail!(Stopped);
                }
                // One window alone is searched even over empty skies, as it always was.
                if !(many && tracks.is_empty()) {
                    let mut pd = hit.params.clone();
                    pd.assoc.t_start_prior = (w.lo, w.hi);
                    let mut one = search(tracks, &pd, true, &mut watch)?.0.ranked.first().map(|c| c.score);
                    // The quick search can miss a little, and only ever in the answer's favour. So a close call is searched as the answer was.
                    if decoy::close(best.score, one) {
                        watch.again();
                        one = search(tracks, &pd, false, &mut watch)?.0.ranked.first().map(|c| c.score).into_iter().chain(one).reduce(f64::max);
                    }
                    top = top.into_iter().chain(one).reduce(f64::max);
                }
                watch.round += 1;
                // Beaten once is beaten; the rest of the round can't change that.
                if top.is_some_and(|s| s >= best.score) {
                    break;
                }
            }
            Ok(Outcome::Searched(top))
        };
        rep.decoy = decoy::check(best.score, &shifts, decoy::REGIONAL, true, &mut search_decoy)?;
        rep.confidence = sure(rep.decoy.as_ref());
        judge(rep, nationwide);
        // After the chance check, so that this reason alone means that the area can be trusted, only no one spot in it
        // (docs/research/far_spots_2026-12-27.md). The probability is calibrated for the standard engine only.
        let far = rep.posterior.as_ref().filter(|p| backed == 1 && p.far_spots()).map(posterior::Posterior::far_spots_message);
        if let Some(msg) = far.filter(|_| rep.status == Status::Found) {
            rep.doubt(Code::FarSpots, msg);
        }
    }
    rep.claim = claimed.map(|c| claim::judge(rep, calibrated.as_ref().map(|x| &x.1), c));

    let dir = req.out.clone().unwrap_or_else(|| default_out(req));
    results::clear_possible(&dir);
    let rankings: Vec<&[Candidate]> = hits.iter().map(|h| h.res.ranked.as_slice()).collect();
    let doubted = rep.reasons.iter().any(|r| r.code == Code::OtherTime).then(|| hits.iter().position(|h| h.best().track_ids != best.track_ids)).flatten().map(|h| (h, 0));
    let picked = possible::pick(&rankings, req.engine, doubted);
    // A single match is what the report itself is about, unless the day is what was looked for.
    let picked = if picked.len() > 1 || (many && rep.status != Status::Found) { picked } else { Vec::new() };
    for (rank, (h, i)) in (1..).zip(picked) {
        let (hit, c) = (&hits[h], &hits[h].res.ranked[i]);
        let flown = flown_of(hit, c);
        let (aircraft, clock) = details(hit, c, &flown);
        // Only its own spots, so that its map shows where this flight would put the microphone.
        let own: Vec<Candidate> = hit.res.ranked.iter().filter(|x| x.track_ids == c.track_ids).cloned().collect();
        let mut one = Report::new(&req.audio.display().to_string());
        one.reasons = vec![report::Reason { code: Code::Possible, message: "one of several flights that fit; not confirmed.".into() }];
        one.rejected = Some(Rejected { lat: c.lat_deg, lon: c.lon_deg, score: c.score });
        (one.duration_s, one.engine, one.area, one.terrain) = (rep.duration_s, rep.engine, rep.area.clone(), rep.terrain.clone());
        (one.events_found, one.events_used, one.tracks_considered) = (rep.events_found, hit.used.len(), tracks[hit.window].len());
        one.air = describe_used(&hit.air, c, &tracks[hit.window], dem.as_ref());
        one.alternatives = alternatives(&own, req.engine.window()).0;
        (one.aircraft, one.clock) = (aircraft.clone(), Some(clock.clone()));
        let inp = ResultInput {
            report: &one,
            ranked: &own,
            coarse_step_m: hit.params.coarse_step_m,
            events: &hit.used,
            flown: &flown,
            tracks: &tracks[hit.window],
            window: (c.clock - 600.0, c.clock + rep.duration_s + 600.0),
            spec: None,
            dem: dem.as_ref(),
            region: None,
        };
        results::write_map(&results::possible_dir(&dir, rank), &inp)?;
        rep.possible.push(Possible { rank, lat: c.lat_deg, lon: c.lon_deg, score: c.score, score_gap: best.score - c.score, clock, aircraft });
    }
    rep.files = results::paths(&dir).iter().map(|p| p.display().to_string()).collect();
    rep.runtime_s = started.elapsed().as_secs_f64();
    let clock_window = (best.clock - 600.0, best.clock + rep.duration_s + 600.0);
    let inp = ResultInput {
        report: rep,
        ranked: &res.ranked,
        coarse_step_m: hit.params.coarse_step_m,
        events: used,
        flown: &flown,
        tracks: &tracks[hit.window],
        window: clock_window,
        spec: Some(&spec),
        dem: dem.as_ref(),
        region: calibrated.as_ref().map(|c| (&c.1, c.2.as_slice())),
    };
    results::write(&dir, &inp)
}

/// Why there is nothing to search with; a silent or very short file gets its own explanation.
pub(super) fn no_passes(audio: &Audio) -> String {
    let secs = audio.duration_s();
    // Rounded down, so that 14.96 s isn't called "15 s".
    let long = if secs < 0.1 { "less than 0.1".into() } else { format!("only {}", (secs * 10.0).floor() / 10.0) };
    if audio.samples.iter().all(|v| v.abs() < SILENT) {
        let short = if secs < SHORT_S { format!(" and {long} s long") } else { String::new() };
        return format!("the recording is silent{short}; check that it has sound and is the right file.");
    }
    if secs < SHORT_S {
        return format!("the recording is {long} s long; a flyby usually needs {SHORT_S:.0} s or more to hear the pitch drop.");
    }
    "no aircraft pass found in the audio; locating needs at least one propeller or helicopter tone that drops in pitch as it goes by.".into()
}

fn stop(rep: &mut Report, code: Code, msg: &str) -> Result<()> {
    rep.doubt(code, msg);
    Ok(())
}

/// Withholds a found answer that the decoys did not show to be better than chance.
fn judge(rep: &mut Report, nationwide: bool) {
    let d = rep.decoy.as_ref();
    let verdict = d.map_or(Verdict::Unchecked, |d| d.verdict());
    let (n, beaten) = d.map_or((0, 0), |d| (d.compared, d.beaten_by));
    // Without --near the area itself came from a nationwide max, so the decoys must clear its margin too.
    let close = nationwide && d.is_some_and(|d| !d.passed_by(AMBIGUITY_MARGIN));
    let check = d.map(|d| Check {
        name: "chance".into(),
        passed: verdict == Verdict::Pass && !close,
        value: d.p_chance,
        threshold: decoy::MAX_P_CHANCE,
        message: format!("The same search was run against flights from {n} other times; {beaten} matched the recording at least as well."),
    });
    rep.checks.extend(check);
    match verdict {
        Verdict::Pass if !close => {}
        Verdict::Unchecked if rep.days.as_ref().is_some_and(|d| !d.checkable) => rep.doubt(
            Code::Unchecked,
            "so much of the day was searched that no other times are left to compare with, so the match may be chance.",
        ),
        Verdict::Unchecked if !close => rep.doubt(
            Code::Unchecked,
            format!("only {n} searches against flights from other times could be made, too few to rule out a chance match."),
        ),
        _ if beaten == 0 => rep.doubt(
            Code::ChanceMatch,
            "flights from another time explain these passes nearly as well as the best match does, so the match may be chance.",
        ),
        _ => rep.doubt(
            Code::ChanceMatch,
            format!("flights from {beaten} of {n} other times explain these passes as well as the best match does, so the match may be chance."),
        ),
    }
}

/// Reads a log of the user's own; what is wrong with it comes back as `NeedsInput`.
pub fn own_log(path: &std::path::Path, nth: u32) -> Result<FlightLog> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    flightlog::read(&bytes, &path.display().to_string(), nth).map_err(|e| NeedsInput(format!("the flight log can't be used: {e:#}.")).into())
}

/// Where a search puts its files.
pub fn out_dir(req: &LocateRequest) -> PathBuf {
    req.out.clone().unwrap_or_else(|| default_out(req))
}

fn default_out(req: &LocateRequest) -> PathBuf {
    let stem = req.audio.file_stem().map_or("recording".into(), |s| s.to_string_lossy().into_owned());
    PathBuf::from("dopplerprint-results").join(stem)
}

pub(super) fn load_tracks(from: &Fleet, a: &Area, window: (f64, f64), ui: &dyn Ui) -> Result<Vec<Track>> {
    let q = TrackQuery {
        t_start: window.0,
        t_end: window.1,
        bbox: Some(flights::bbox(a, TRACK_REACH_M)),
        max_alt_m: Some(MAX_ALT_M),
        exclude_engines: Vec::new(),
    };
    from.tracks(&q, ui)
}

fn search_params(cfg: &Config, prior: &StartPrior, a: &Area) -> SearchParams {
    let mut p = cfg.search.clone();
    p.assoc.t_start_prior = (prior.lo, prior.hi);
    p.flat_h_ell_m = geoid_undulation(a.lat, a.lon);
    p
}

fn search_region(a: &Area) -> Region {
    Region { lat_deg: a.lat, lon_deg: a.lon, radius_m: a.radius_km * 1000.0 }
}

/// What would make a long search shorter.
fn shorter(prior: &StartPrior, area: &Area, many: bool) -> String {
    match () {
        () if many => "Fewer days, or a narrower time of day, make this faster.".into(),
        () if prior.hi - prior.lo > 240.0 => "The start time is only known loosely; giving it to within a minute or two makes this much faster.".into(),
        () if area.radius_km > 8.0 => "A smaller search radius makes this faster.".into(),
        () => "A shorter part of the recording around one flyby makes this faster.".into(),
    }
}

/// A hypothesis must explain every event, so one spurious event blocks the search: drop the weakest and retry.
#[allow(clippy::too_many_arguments)]
fn search_dropping_weakest(
    ears: &Ears<'_>,
    mut events: Vec<Event>,
    tracks: &[Track],
    a: &Area,
    dem: Option<&Dem>,
    p: &SearchParams,
    quick: bool,
    watch: &mut Watch<'_>,
) -> anyhow::Result<(SearchResult, Vec<Event>)> {
    let region = search_region(a);
    loop {
        let specs: Vec<EventSpec> = events.iter().map(EventSpec::from_event).collect();
        let Some(res) = ears.locate(&specs, tracks.to_vec(), region, dem, p, quick, &mut |done, of| watch.seen(done, of))? else {
            bail!(Stopped);
        };
        if !res.ranked.is_empty() || events.len() <= 1 {
            return Ok((res, events));
        }
        let weakest = events.iter().enumerate().min_by(|x, y| x.1.snr.total_cmp(&y.1.snr)).map_or(0, |w| w.0);
        events.remove(weakest);
        watch.again();
    }
}
