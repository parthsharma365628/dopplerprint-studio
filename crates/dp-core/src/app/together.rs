//! `locate --also`: several recordings made at the same spot, searched as one (`search::together`). Each keeps its own
//! flights, clock and air. A recording only counts when it backs the spot better than its own sound does against flights
//! from other times, so one with a wrong start time or from another place is left out instead of moving the answer.
//! docs/research/recordings_together_2026-12-26.md.

use std::cell::{Cell as Shared, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use anyhow::{Result, bail, ensure};

use super::cache::Cache;
use super::days::Plan;
use super::decoy::{self, DecoyCheck, Outcome, Verdict};
use super::engine::Engine;
use super::fetch::FetchOptions;
use super::flights;
use super::inputs::{given_start, registrations, start_prior};
use super::many::{self, Fleet};
use super::place::Area;
use super::report::{Clock, MIN_EVENT_Z, Matched, matched};
use super::run::{TRACK_REACH_M, load_tracks, plan};
use super::tracing::{Heard, PassSpec, Tuning};
use super::ui::Ui;
use super::watch::{Stopped, Watch};
use super::weather::model_atmosphere;
use super::when::{StartPrior, fmt_utc, parse_start};
use super::{LocateRequest, NeedsInput, QuietUi};
use crate::adsb::flightlog::{FlightLog, merge};
use crate::audio::Audio;
use crate::config::Config;
use crate::dem::Dem;
use crate::events::{Event, noisy, select};
use crate::geo::albers::Cell;
use crate::search::hypothesis::{DISCOVERED_UNEXPLAINED_COST, UNEXPLAINED_ID};
use crate::search::pipeline::{Candidate, SearchInput};
use crate::search::score::ScoringPlane;
use crate::search::together::{self, Member, Spot};
use crate::search::{EventSpec, MemCatalog, Region, Scorer, SearchParams, SearchResult};
use crate::track::Track;

/// Most recordings searched together, the first included.
pub const MAX: usize = 8;
/// Cells at which a recording is compared with flights from other times: those the other recordings like best.
const COMPARED_CELLS: usize = 3000;

/// Another recording from the same spot.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Also {
    pub audio: std::path::PathBuf,
    /// As in `LocateRequest`; the file's own time when not given.
    pub start: Option<String>,
    pub start_tolerance: Option<String>,
    pub tuning: Option<Tuning>,
    pub passes: Option<Vec<PassSpec>>,
}

impl std::str::FromStr for Also {
    type Err = String;
    /// `FILE` or `FILE@START`.
    fn from_str(s: &str) -> Result<Self, String> {
        let here = |p: &str| std::path::Path::new(p).is_file();
        let (audio, start) = match s.rsplit_once('@') {
            Some((a, t)) if here(s) && here(a) && parse_start(t).is_ok() => return Err(format!("both \"{s}\" and \"{a}\" are files here, so it isn't clear which is meant; rename one")),
            // An "@" can also be part of the name, whether or not the file exists.
            Some((a, t)) if !here(s) && (here(a) || parse_start(t).is_ok()) => (a, Some(t.trim().to_string())),
            _ => (s, None),
        };
        if audio.is_empty() {
            return Err("name a recording, as FILE or FILE@START".into());
        }
        Ok(Also { audio: audio.into(), start, ..Also::default() })
    }
}

/// One other alone agrees with nobody, so it can't speak against the first recording, which the question is about: then that one is
/// searched as if it were alone. Two or more others that agree do count against it.
fn rest_on_first(who: &mut [usize], first: Role) {
    if who.len() == 1 && first == Role::LeftOut {
        who[0] = 0;
    }
}

/// What one recording added.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Backs the spot, and better than flights from other times would.
    Backs,
    /// Doesn't: its time may be wrong, it may be from elsewhere, or its plane is missing from the flight log.
    LeftOut,
    /// No aircraft pass was heard in it.
    NoPasses,
    /// No flight was logged near the place at its time.
    NoFlights,
}

/// Why a recording was left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// Flights from other times fit it about as well.
    Chance,
    /// It matches a flight only weakly, or none.
    Weak,
    /// Too few flights at other times to tell a match from chance.
    Unchecked,
    /// It fits a spot that the first recording doesn't, and one recording alone can't overrule the first.
    Alone,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Part {
    /// The file's name, without its folders: a result is there to be shared.
    pub audio: String,
    pub role: Role,
    /// Only for one that is left out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<Why>,
    /// As `Report::noisy`, for this recording.
    pub noisy: bool,
    pub duration_s: f64,
    /// Passes heard in it.
    pub passes: usize,
    pub start: StartPrior,
    /// Score it adds at the spot, over what it would score with no flight to explain it.
    pub gain: f64,
    /// How it does with flights from other times while the other recordings stay as they are. `None` too for the first when it ends up
    /// searched alone: then `Report::decoy` is its check.
    pub decoy: Option<DecoyCheck>,
    /// The rest is about the spot found, and only for a recording that backs it.
    pub clock: Option<Clock>,
    pub aircraft: Vec<Matched>,
}

struct Sound {
    name: String,
    prior: StartPrior,
    duration_s: f64,
    heard: usize,
    noisy: bool,
    events: Vec<Event>,
    specs: Vec<EventSpec>,
    plane: Option<ScoringPlane>,
    params: SearchParams,
    plan: Plan,
    fleet: Option<Fleet>,
    /// For the chance check, nearest first.
    shifts: Vec<f64>,
    /// Tracks at the real time (0) and at each shift, once loaded.
    tracks: RefCell<HashMap<usize, Rc<Vec<Track>>>>,
}

/// The recordings of one search. The first is the one `locate` was called for.
pub struct Together<'a> {
    sounds: Vec<Sound>,
    load: Load<'a>,
    area: Area,
    dem: Option<&'a Dem>,
    logs: &'a [FlightLog],
    ui: &'a dyn Ui,
    parts: RefCell<Vec<Part>>,
    /// Those that count, by index; settled by `answer`.
    active: RefCell<Vec<usize>>,
    /// The best spot found with them.
    best: RefCell<Option<Spot>>,
    /// Flights compared at the real time.
    pub flights: Shared<usize>,
}

/// Why these recordings can't be searched together, if they can't.
pub fn refuse(req: &LocateRequest) -> Result<(), NeedsInput> {
    let no = |why: &str| Err(NeedsInput(why.into()));
    match () {
        () if req.also.is_empty() => Ok(()),
        () if req.near.is_none() && req.claim.is_none() => no("recordings can only be searched together near a place; add --near."),
        () if req.engine != Engine::Standard => no("recordings can only be searched together with the standard engine."),
        () if req.days > 1 => no("recordings can only be searched together when the day of each is known; leave out --days."),
        () if req.also.len() >= MAX => Err(NeedsInput(format!("at most {MAX} recordings can be searched together."))),
        () => Ok(()),
    }
}

/// What the first recording brings, as `run` prepared it.
pub struct First<'a> {
    pub audio: &'a Audio,
    pub events: &'a [Event],
    pub prior: &'a StartPrior,
    pub params: &'a SearchParams,
    pub shifts: &'a [f64],
    pub heard: usize,
    pub noisy: bool,
}

/// Loads the first recording's flights for a time.
pub type Load<'a> = Box<dyn Fn((f64, f64)) -> Result<Vec<Track>> + 'a>;

impl<'a> Together<'a> {
    #[allow(clippy::too_many_arguments, reason = "one caller")]
    pub fn new(req: &LocateRequest, cache: &Cache, cfg: &Config, area: &Area, dem: Option<&'a Dem>, first: &First<'_>, load: Load<'a>, logs: &'a [FlightLog], fo: &FetchOptions, ui: &'a dyn Ui) -> Result<Self> {
        let mut sames: Vec<(u64, String)> = Vec::new();
        let sound = |r: &LocateRequest, audio: &Audio, (heard, noisy): (usize, bool), events: Vec<Event>, prior: StartPrior, mut params: SearchParams, plan: Plan| {
            let specs: Vec<EventSpec> = events.iter().map(EventSpec::from_event).collect();
            params.assoc.t_start_prior = (prior.lo, prior.hi);
            // Also for passes drawn by hand: a recording must be free to have nothing to do with a spot.
            params.assoc.unexplained_cost.get_or_insert(DISCOVERED_UNEXPLAINED_COST);
            params.assoc.silence.measure_recording(audio, &cfg.spec);
            Sound {
                name: name_of(&r.audio),
                duration_s: audio.duration_s(),
                heard,
                noisy,
                plane: (!events.is_empty()).then(|| ScoringPlane::build(audio, &cfg.spec, &params.score)),
                events,
                specs,
                prior,
                params,
                plan,
                fleet: None,
                shifts: Vec::new(),
                tracks: RefCell::default(),
            }
        };
        let plan_of = |r: &LocateRequest, prior: &StartPrior, duration_s: f64| -> Result<Plan> {
            let p = plan(r, prior, duration_s)?;
            if p.many() {
                bail!(NeedsInput(format!("the start time of {} has to be known to within 3 hours to search recordings together.", r.audio.display())));
            }
            Ok(p)
        };
        let mut one = sound(req, first.audio, (first.heard, first.noisy), first.events.to_vec(), first.prior.clone(), first.params.clone(), plan_of(req, first.prior, first.audio.duration_s())?);
        one.shifts = first.shifts.to_vec();
        sames.push((sound_id(first.audio), name_of(&req.audio)));
        let mut sounds = vec![one];
        for a in &req.also {
            ensure!(a.audio.is_file(), "no such file: {}", a.audio.display());
            let r = LocateRequest {
                audio: a.audio.clone(),
                start: a.start.clone(),
                start_tolerance: a.start_tolerance.clone().or_else(|| req.start_tolerance.clone()),
                tuning: a.tuning.clone(),
                passes: a.passes.clone(),
                also: Vec::new(),
                ..req.clone()
            };
            let of = |e: NeedsInput| NeedsInput(format!("{}: {}", a.audio.display(), e.0));
            let given = given_start(&r).map_err(of)?;
            ui.step("passes", 0.3, &format!("Listening for aircraft passes in {}...", a.audio.file_name().map_or_else(Default::default, |n| n.to_string_lossy())));
            let mut tuning = r.tuning.clone().unwrap_or_default();
            tuning.mains_hz = r.mains_hz.or(tuning.mains_hz);
            let h = Heard::load(&a.audio, &tuning)?;
            // Twice the same sound would count its evidence twice, and each copy would back the other.
            let (id, name) = (sound_id(&h.audio), name_of(&a.audio));
            if let Some((_, other)) = sames.iter().find(|s| s.0 == id) {
                bail!(NeedsInput(format!("{other} and {name} hold the same sound, which can only be used once.")));
            }
            sames.push((id, name));
            let duration_s = h.audio.duration_s();
            let prior = start_prior(&given, r.start_tolerance.as_deref(), duration_s).map_err(of)?;
            let found = match &r.passes {
                Some(p) => h.events(p)?,
                None => h.found.clone(),
            };
            let events = if r.passes.is_some() { found.clone() } else { select(&found, r.max_events).into_iter().map(|i| found[i].clone()).collect() };
            let noisy = r.passes.is_none() && h.again || noisy(&events);
            let mut params = first.params.clone();
            // Its own hour's wind and temperature.
            params.atmosphere = cfg.search.atmosphere;
            params.atmosphere = model_atmosphere(&r, cache, area, dem, prior.nominal + 0.5 * duration_s, params.atmosphere, &QuietUi).atmosphere;
            let plan = plan_of(&r, &prior, duration_s)?;
            sounds.push(sound(&r, &h.audio, (found.len(), noisy), events, prior, params, plan));
        }
        let near = Some(flights::bbox(area, TRACK_REACH_M));
        for s in sounds.iter_mut().skip(1).filter(|s| s.plane.is_some()) {
            let (fleet, _) = many::gather(cache, req, near, &mut s.plan, fo, ui)?;
            s.shifts = s.plan.shifts(&|w| fleet.covers(w), decoy::REGIONAL_SHIFTS);
            s.fleet = Some(fleet);
        }
        let parts = sounds
            .iter()
            .map(|s| Part {
                audio: s.name.clone(),
                role: if s.plane.is_some() { Role::LeftOut } else { Role::NoPasses },
                why: None,
                noisy: s.noisy,
                duration_s: s.duration_s,
                passes: s.heard,
                start: s.prior.clone(),
                gain: 0.0,
                decoy: None,
                clock: None,
                aircraft: Vec::new(),
            })
            .collect();
        Ok(Together { sounds, load, area: area.clone(), dem, logs, ui, parts: RefCell::new(parts), active: RefCell::default(), best: RefCell::default(), flights: Shared::new(0) })
    }

    /// Flights around recording `i` at its own time (`round` 0) or at the time of its chance check number `round`;
    /// `None` when there is no such check.
    fn tracks(&self, i: usize, round: usize) -> Result<Option<Rc<Vec<Track>>>> {
        if let Some(t) = self.sounds[i].tracks.borrow().get(&round) {
            return Ok(Some(t.clone()));
        }
        let s = &self.sounds[i];
        let Some(w) = self.window(i, round).map(|w| s.plan.load(&w)) else { return Ok(None) };
        let mut t = match &s.fleet {
            Some(fleet) => load_tracks(fleet, &self.area, w, self.ui)?,
            None if i == 0 => (self.load)(w)?,
            None => Vec::new(),
        };
        merge(&mut t, self.logs, w);
        let t = Rc::new(t);
        s.tracks.borrow_mut().insert(round, t.clone());
        Ok(Some(t))
    }

    fn window(&self, i: usize, round: usize) -> Option<StartPrior> {
        let s = &self.sounds[i];
        if round == 0 { Some(s.prior.clone()) } else { Some(s.plan.moved(0, *s.shifts.get(round - 1)?)) }
    }

    /// Runs `work` on recordings `who`, each with the flights of `round`; `None` when one has no such round.
    fn with<T>(&self, who: &[usize], round: usize, work: &mut dyn FnMut(&[Member<'_>]) -> Result<T>) -> Result<Option<T>> {
        let mut catalogs = Vec::new();
        for &i in who {
            let Some(t) = self.tracks(i, round)? else { return Ok(None) };
            catalogs.push(MemCatalog::new(t.to_vec()));
        }
        let region = self.region();
        let planes: Vec<&ScoringPlane> = who.iter().filter_map(|&i| self.sounds[i].plane.as_ref()).collect();
        let scorers = who.iter().zip(&planes).map(|(&i, p)| Scorer::new(p, self.sounds[i].params.backend)).collect::<Result<Vec<_>>>()?;
        let members: Vec<Member<'_>> = who
            .iter()
            .zip(scorers.iter().zip(&catalogs))
            .map(|(&i, (scorer, catalog))| {
                let s = &self.sounds[i];
                let mut params = s.params.clone();
                if let Some(w) = self.window(i, round) {
                    params.assoc.t_start_prior = (w.lo, w.hi);
                }
                Member { inp: SearchInput { scorer, rough: None, events: &s.specs, catalog, region, duration_s: s.duration_s, dem: self.dem }, params }
            })
            .collect();
        work(&members).map(Some)
    }

    fn region(&self) -> Region {
        Region { lat_deg: self.area.lat, lon_deg: self.area.lon, radius_m: self.area.radius_km * 1000.0 }
    }

    /// The search at the real times. Recordings that back the spot no better than flights from other times would are left
    /// out one at a time, and the rest searched again. The candidates are the first recording's.
    pub fn answer(&self, watch: &mut Watch<'_>) -> Result<SearchResult> {
        let mut who: Vec<usize> = (0..self.sounds.len()).filter(|&i| self.sounds[i].plane.is_some()).collect();
        for &i in &who {
            if self.tracks(i, 0)?.is_none_or(|t| t.is_empty()) {
                self.parts.borrow_mut()[i].role = Role::NoFlights;
            }
        }
        who.retain(|&i| self.parts.borrow()[i].role != Role::NoFlights);
        self.flights.set(who.iter().map(|&i| self.count(i, 0)).sum());
        loop {
            let (spots, res) = self.search(&who, 0, watch)?.unwrap_or_default();
            let Some(best) = spots.first().cloned() else {
                return Ok(res);
            };
            let mut worst: Option<(f64, usize, Why)> = None;
            if who.len() > 1 {
                for (k, &i) in who.iter().enumerate() {
                    self.ui.step("together", 0.7, &format!("Checking what recording {} adds...", i + 1));
                    let check = self.check(&spots, &who, k)?;
                    let gain = best.each[k].0 - self.null(i);
                    if let Some(why) = doubt(check.as_ref().map(DecoyCheck::verdict), solid(&best.each[k].1))
                        && worst.is_none_or(|w| gain < w.0)
                    {
                        worst = Some((gain, k, why));
                    }
                    let part = &mut self.parts.borrow_mut()[i];
                    (part.gain, part.decoy) = (gain, check);
                }
            }
            if let Some((_, k, why)) = worst {
                let mut parts = self.parts.borrow_mut();
                parts[who.remove(k)].why = Some(why);
                let left = who.clone();
                rest_on_first(&mut who, parts[0].role);
                if who != left {
                    parts[left[0]].why = Some(Why::Alone);
                    (parts[0].why, parts[0].decoy) = (None, None);
                }
                drop(parts);
                watch.again();
                continue;
            }
            for (k, &i) in who.iter().enumerate() {
                let part = &mut self.parts.borrow_mut()[i];
                (part.role, part.why, part.gain) = (Role::Backs, None, best.each[k].0 - self.null(i));
            }
            self.active.replace(who.clone());
            self.best.replace(Some(best));
            let (n, clock) = (self.sounds[0].events.len(), self.sounds[0].prior.nominal);
            let first = who.iter().position(|&i| i == 0);
            let ranked = spots.iter().map(|s| match first {
                Some(k) => s.candidate(k, n, clock),
                // Left out itself: the others' spot, with nothing of its own explained.
                None => Spot { cell: s.cell, score: s.score, each: vec![(0.0, None)] }.candidate(0, n, clock),
            });
            return Ok(SearchResult { ranked: ranked.collect(), ..res });
        }
    }

    fn null(&self, i: usize) -> f64 {
        let s = &self.sounds[i];
        s.params.assoc.null_score(s.specs.len()).unwrap_or(0.0)
    }

    fn count(&self, i: usize, round: usize) -> usize {
        self.sounds[i].tracks.borrow().get(&round).map_or(0, |t| t.len())
    }

    fn search(&self, who: &[usize], round: usize, watch: &mut Watch<'_>) -> Result<Option<(Vec<Spot>, SearchResult)>> {
        self.with(who, round, &mut |members| match together::search(members, self.region(), &mut |done, of| watch.seen(done, of)) {
            Some(r) => Ok(r),
            None => bail!(Stopped),
        })
    }

    /// Whether recording `who[k]` backs the spot better than chance: with flights from other times for it alone, and the
    /// others as they are, no spot may do as well as the best one.
    fn check(&self, spots: &[Spot], who: &[usize], k: usize) -> Result<Option<DecoyCheck>> {
        let i = who[k];
        let mut rest: Vec<(f64, Cell)> = spots.iter().map(|s| (s.score - s.each[k].0, s.cell)).collect();
        rest.sort_by(|a, b| b.0.total_cmp(&a.0));
        rest.truncate(COMPARED_CELLS);
        let cells: Vec<Cell> = rest.iter().map(|r| r.1).collect();
        let rounds: Vec<f64> = (1..=self.sounds[i].shifts.len()).map(|r| r as f64).collect();
        let mut check = decoy::check(spots[0].score, &rounds, decoy::REGIONAL, true, &mut |round| {
            let round = round as usize;
            let few = self.tracks(i, round)?.is_none_or(|t| (t.len() as f64) < decoy::MIN_TRAFFIC * self.count(i, 0) as f64);
            if few {
                return Ok(Outcome::Skipped);
            }
            let got = self.with(&[i], round, &mut |m| match m[0].at(&cells, &mut |_| !self.ui.stopped()) {
                Some(s) => Ok(s.iter().zip(&rest).map(|(s, r)| s.0 + r.0).fold(f64::NEG_INFINITY, f64::max)),
                None => bail!(Stopped),
            })?;
            Ok(got.map_or(Outcome::Skipped, |s| Outcome::Searched(Some(s))))
        })?;
        // Counted in rounds above; the report wants seconds.
        for s in check.iter_mut().flat_map(|c| &mut c.shifts_s) {
            *s = self.sounds[i].shifts[*s as usize - 1];
        }
        Ok(check)
    }

    /// One round of the chance check: the recordings that count, all with flights from other times. `shift` is the first
    /// recording's.
    pub fn moved(&self, shift: f64, watch: &mut Watch<'_>) -> Result<Outcome> {
        let who = self.active.borrow().clone();
        let Some(round) = self.sounds[0].shifts.iter().position(|d| *d == shift).map(|k| k + 1) else { return Ok(Outcome::Skipped) };
        let mut now = 0;
        for &i in &who {
            match self.tracks(i, round)? {
                Some(t) => now += t.len(),
                None => return Ok(Outcome::Skipped),
            }
        }
        if (now as f64) < decoy::MIN_TRAFFIC * who.iter().map(|&i| self.count(i, 0)).sum::<usize>() as f64 {
            return Ok(Outcome::Skipped);
        }
        Ok(self.search(&who, round, watch)?.map_or(Outcome::Skipped, |(s, _)| Outcome::Searched(s.first().map(|s| s.score))))
    }

    /// Whether the first recording itself backs the spot.
    pub fn first_counts(&self) -> bool {
        self.active.borrow().contains(&0)
    }

    /// How many recordings back the spot.
    pub fn count_backing(&self) -> usize {
        self.active.borrow().len()
    }

    /// Passes matched in all recordings that count.
    pub fn passes(&self) -> usize {
        let best = self.best.borrow();
        best.iter().flat_map(|b| &b.each).filter_map(|e| e.1.as_ref()).flat_map(|c| &c.track_ids).filter(|id| *id != UNEXPLAINED_ID).count()
    }

    /// The recordings for the report, in the order given.
    pub fn parts(&self, cache: &Cache) -> Vec<Part> {
        let (mut parts, best) = (self.parts.borrow().clone(), self.best.borrow());
        let who = self.active.borrow();
        for (k, &i) in who.iter().enumerate() {
            let (s, tracks) = (&self.sounds[i], self.sounds[i].tracks.borrow());
            let (Some(c), Some(tracks)) = (best.as_ref().and_then(|b| b.each[k].1.as_ref()), tracks.get(&0)) else { continue };
            let icaos: Vec<u32> = tracks.iter().filter(|t| c.track_ids.contains(&t.id)).map(|t| t.icao24).collect();
            let regs = registrations(&cache.typedb(), &icaos);
            let t_cpa: Vec<f64> = s.events.iter().map(|e| e.fit.best.t_cpa_arrive).collect();
            let own = |icao: u32| self.logs.iter().find(|l| l.icao24 == icao).map(|l| l.name.clone()).or_else(|| regs.get(&icao).cloned());
            parts[i].aircraft = matched(c, &t_cpa, tracks, &own).into_iter().filter(|m| m.z > 0.0).collect();
            parts[i].clock = Some(Clock { start_unix: c.clock, start_utc: fmt_utc(c.clock), offset_from_given_s: c.clock - s.prior.nominal });
        }
        parts
    }
}

fn name_of(path: &std::path::Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// The same for the same sound, whatever the file is called and whichever lossless format it is in.
fn sound_id(a: &Audio) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    (a.sample_rate, a.samples.len()).hash(&mut h);
    a.samples.iter().for_each(|x| x.to_bits().hash(&mut h));
    h.finish()
}

/// Why a recording doesn't back the spot, if it doesn't: from its chance check, and whether it has a clear match.
fn doubt(check: Option<Verdict>, solid: bool) -> Option<Why> {
    match check {
        Some(Verdict::Chance) => Some(Why::Chance),
        _ if !solid => Some(Why::Weak),
        Some(Verdict::Pass) => None,
        _ => Some(Why::Unchecked),
    }
}

/// Whether a recording is explained by at least one clear match.
fn solid(c: &Option<Candidate>) -> bool {
    c.as_ref().is_some_and(|c| c.events.iter().any(|e| e.z >= MIN_EVENT_Z))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_samples_at_another_speed_are_another_sound() {
        // BUG-20261226-74
        let at = |sample_rate| sound_id(&Audio { sample_rate, samples: vec![0.1, -0.2, 0.3] });
        assert!(at(8000) == at(8000) && at(8000) != at(16_000));
    }

    #[test]
    fn a_name_with_an_at_sign_isnt_taken_for_a_start() {
        let dir = std::env::temp_dir().join(format!("dp-also-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = |n: &str| dir.join(n).display().to_string();
        let read = |s: &str| s.parse::<Also>().map(|a| (a.audio.display().to_string(), a.start));
        let start = "2026-05-14T10:02:00Z";
        for n in ["a.wav", "b@home.wav"] {
            std::fs::write(path(n), "x").unwrap();
        }
        assert_eq!(read(&format!("{}@{start}", path("a.wav"))), Ok((path("a.wav"), Some(start.into()))));
        assert_eq!(read(&path("b@home.wav")), Ok((path("b@home.wav"), None)));
        assert_eq!(read(&format!("{}@{start}", path("b@home.wav"))), Ok((path("b@home.wav"), Some(start.into()))));
        assert_eq!(read(&path("gone@home.wav")), Ok((path("gone@home.wav"), None)), "so that the message names the right file");
        assert_eq!(read(&format!("{}@noon", path("a.wav"))), Ok((path("a.wav"), Some("noon".into()))), "a start that can't be read is said later");
        // Where file names may hold a colon, both can exist.
        let both = path(&format!("a.wav@{start}"));
        if std::fs::write(&both, "x").is_ok() && std::path::Path::new(&both).is_file() {
            assert!(read(&both).unwrap_err().contains("rename one"));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn each_recording_left_out_says_why() {
        assert_eq!(doubt(Some(Verdict::Pass), true), None);
        assert_eq!(doubt(Some(Verdict::Pass), false), Some(Why::Weak));
        assert_eq!(doubt(Some(Verdict::Chance), true), Some(Why::Chance));
        assert_eq!((doubt(Some(Verdict::Unchecked), true), doubt(None, true)), (Some(Why::Unchecked), Some(Why::Unchecked)));
    }

    #[test]
    fn one_other_recording_cannot_overrule_the_first() {
        let left = |mut who: Vec<usize>, first| {
            rest_on_first(&mut who, first);
            who
        };
        assert_eq!(left(vec![1], Role::LeftOut), [0]);
        assert_eq!(left(vec![1, 2], Role::LeftOut), [1, 2], "two that agree do");
        assert_eq!(left(vec![2], Role::NoPasses), [2], "nothing was heard in the first");
        assert_eq!(left(vec![2], Role::NoFlights), [2]);
        assert_eq!(left(vec![0], Role::LeftOut), [0]);
    }
}
