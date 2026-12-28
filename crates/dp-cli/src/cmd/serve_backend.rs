//! `dopplerprint serve`'s real backend: one `dp_core::app::locate` call per job, its report mapped to the page.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Context;
use dp_core::app::tracing::{Heard, Tuning};
use dp_core::app::{self, Report, Ui};
use dp_serve::{Aircraft, LocateBackend, LocateOutcome, LocateRequest, Link, Location, PlaneMic, Progress, Status, Summary};
use serde_json::Value;

pub struct AppBackend {
    /// Stands in for the CLI's y/N download question, which the page can't ask.
    pub allow_download: bool,
    pub cache: Option<PathBuf>,
    pub max_cache_gb: f64,
    pub config: Option<PathBuf>,
    pub last: Mutex<Option<(PathBuf, Arc<Heard>)>>,
}

impl AppBackend {
    fn request(&self, req: &LocateRequest) -> anyhow::Result<app::LocateRequest> {
        Ok(app::LocateRequest {
            audio: req.audio.clone(),
            start: req.start.clone(),
            start_tolerance: req.tolerance_s.map(|t| format!("{t}s")),
            near: req.near.clone(),
            radius_km: req.options.radius_km,
            claim: req.options.claim.clone(),
            flights: req.options.flights.as_deref().map(str::parse).transpose().map_err(anyhow::Error::msg)?.unwrap_or_default(),
            engine: req.options.engine.as_deref().map(str::parse).transpose().map_err(anyhow::Error::msg)?.unwrap_or_default(),
            // A choice for the card is left aside on a computer without one.
            backend: req.options.device.as_deref().filter(|_| self.card().is_some()).map(str::parse).transpose().map_err(anyhow::Error::msg)?,
            flight_logs: req.options.flight_logs.clone(),
            cache: self.cache.clone(),
            out: Some(req.out_dir.clone()),
            config: self.config.clone(),
            // Nothing at all is asked of the network then, also not where a place name is.
            offline: !self.allow_download,
            days: req.options.days.unwrap_or(1),
            max_cache_gb: req.options.max_gb.unwrap_or(0.0).max(self.max_cache_gb),
            tuning: parse(&req.options.settings.clone().unwrap_or_default(), "settings")?,
            passes: parse(&req.options.passes.clone().unwrap_or_default(), "passes")?,
            also: req.options.also.iter().map(also).collect::<anyhow::Result<_>>()?,
            ..app::LocateRequest::default()
        })
    }

    /// The recording as heard under `settings`; the last one is kept, since each edit asks again.
    fn heard(&self, audio: &Path, settings: &Value) -> anyhow::Result<Arc<Heard>> {
        let tuning: Tuning = parse(settings, "settings")?.unwrap_or_default();
        let mut last = self.last.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((path, h)) = &*last
            && path == audio
            && h.tuning == tuning
        {
            return Ok(h.clone());
        }
        let h = Arc::new(Heard::load(audio, &tuning)?);
        *last = Some((audio.to_path_buf(), h.clone()));
        Ok(h)
    }
}

fn also(o: &dp_serve::Other) -> anyhow::Result<app::together::Also> {
    anyhow::ensure!(o.audio.is_file(), "{} isn't here any more, so it can't be searched together with this recording.", o.name);
    Ok(app::together::Also {
        audio: o.audio.clone(),
        start: o.start.clone(),
        start_tolerance: o.tolerance_s.map(|t| format!("{t}s")),
        tuning: parse(&o.settings.clone().unwrap_or_default(), "settings")?,
        passes: parse(&o.passes.clone().unwrap_or_default(), "passes")?,
    })
}

fn parse<T: serde::de::DeserializeOwned>(v: &Value, what: &str) -> anyhow::Result<Option<T>> {
    serde_json::from_value(v.clone()).with_context(|| format!("The {what} aren't in a form the engine can read"))
}

impl LocateBackend for AppBackend {
    fn card(&self) -> Option<String> {
        dp_core::search::card()
    }

    fn trace(&self, audio: &Path, settings: &Value) -> anyhow::Result<Value> {
        Ok(self.heard(audio, settings)?.trace(app::LocateRequest::default().max_events))
    }

    fn saved_time(&self, audio: &Path) -> Value {
        serde_json::to_value(app::look::saved(audio)).unwrap_or(Value::Null)
    }

    fn listen(&self, audio: &Path) -> anyhow::Result<Value> {
        let mut l = app::look::listen(audio, app::LocateRequest::default().max_events)?;
        l.why = l.why.map(|w| plain(&w));
        Ok(serde_json::to_value(l)?)
    }

    fn fit(&self, audio: &Path, settings: &Value, draw: &Value) -> anyhow::Result<Value> {
        let points: Vec<[f64; 2]> = parse(&draw["points"], "points")?.unwrap_or_default();
        self.heard(audio, settings)?.fit(&points, draw["snap"].as_bool().unwrap_or(true))
    }

    fn overhead(&self, near: &str, ground_m: f64, source: &str) -> anyhow::Result<Value> {
        anyhow::ensure!(self.allow_download, "This app was started with downloads turned off, so it can't ask which planes are flying.");
        let req = app::LocateRequest { near: Some(near.into()), cache: self.cache.clone(), offline: !self.allow_download, ..app::LocateRequest::default() };
        Ok(serde_json::to_value(app::live::overhead(&req, ground_m, source.parse()?, &app::QuietUi).map_err(told)?)?)
    }

    fn estimate(&self, req: &LocateRequest) -> anyhow::Result<Value> {
        let quiet = app::estimate(&self.request(req)?, &app::QuietUi);
        Ok(serde_json::to_value(quiet.map_err(told)?)?)
    }

    fn plane(&self, mics: &[PlaneMic], clocks: &str) -> anyhow::Result<Value> {
        let clocks = parse(&clocks.into(), "way of lining up")?.context("Say how the recordings are lined up")?;
        // Reading long recordings takes a while; what is wrong with the form is said first.
        app::plane::check(&mics.iter().map(|m| (m.name.as_str(), m.lat, m.lon, m.at_s)).collect::<Vec<_>>(), clocks)?;
        let read = |m: &PlaneMic| -> anyhow::Result<app::plane::Mic> {
            let audio = dp_core::audio::decode(&m.audio).with_context(|| format!("“{}” can't be read", m.name))?;
            Ok(app::plane::Mic { name: m.name.clone(), audio, lat: m.lat, lon: m.lon, at_s: m.at_s })
        };
        app::plane::find(&mics.iter().map(read).collect::<anyhow::Result<Vec<_>>>()?, clocks)
    }

    fn read_log(&self, path: &Path) -> anyhow::Result<Value> {
        let l = app::own_log(path, 0)?;
        let (a, b) = l.tracks.iter().fold((f64::MAX, f64::MIN), |s, t| (s.0.min(t.t_start()), s.1.max(t.t_end())));
        let positions: usize = l.tracks.iter().map(|t| t.points.len()).sum();
        Ok(serde_json::json!({ "aircraft": l.name, "from": a, "to": b, "positions": positions }))
    }

    fn locate(&self, req: LocateRequest, page: &Link<'_>) -> anyhow::Result<LocateOutcome> {
        let app_req = self.request(&req)?;
        let ui = PageUi { page, allow_download: self.allow_download, fraction: Cell::new(None), pct: Cell::new(u64::MAX), sent: Cell::new(None) };
        let rep = app::locate(&app_req, &ui).map_err(told)?;
        let needs = app::missing_fields(&app_req, &rep);
        let mut o = LocateOutcome::bare(status(&rep), message(&rep, &req, &needs));
        o.needs = needs.iter().map(|s| s.to_string()).collect();
        o.summary = summary(&rep);
        if !rep.files.is_empty() {
            let file = |name: &str| Some(req.out_dir.join(name)).filter(|p| p.is_file());
            (o.html, o.geojson, o.json) = (file("result.html"), file("result.geojson"), file("result.json"));
        }
        if o.json.is_none() {
            o.result = Some(serde_json::to_value(&rep)?);
        }
        Ok(o)
    }
}

fn status(rep: &Report) -> Status {
    match rep.status {
        app::Status::Found => Status::Found,
        app::Status::NeedsInput => Status::NeedsInput,
        app::Status::Inconclusive => Status::Inconclusive,
    }
}

fn message(rep: &Report, req: &LocateRequest, needs: &[&str]) -> String {
    let blank = |field: &Option<String>| field.as_deref().is_none_or(|s| s.trim().is_empty());
    let asks: Vec<&str> = needs
        .iter()
        .filter_map(|&n| match n {
            "start" if blank(&req.start) => Some("when the recording started (a rough time is fine; widen \"give or take\" to match)"),
            "near" if blank(&req.near) => Some("roughly where it was made (a town, an address or coordinates)"),
            _ => None,
        })
        .collect();
    if !asks.is_empty() {
        return format!("Please add {}.", asks.join(" and "));
    }
    match (&rep.message, rep.status) {
        (Some(m), _) => plain(m),
        (None, app::Status::Found) => {
            let backing = rep.recordings.iter().filter(|p| p.role == app::together::Role::Backs).count();
            if backing > 1 {
                return format!("Found where these were probably recorded, from {backing} recordings together.");
            }
            let n = rep.aircraft.len();
            format!("Found where this was probably recorded, from {n} aircraft pass{}.", if n == 1 { "" } else { "es" })
        }
        (None, _) => "No location could be settled on.".into(),
    }
}

fn told(e: anyhow::Error) -> anyhow::Error {
    anyhow::anyhow!("{}", plain(&app::explain(&e)))
}

/// App messages are written for the terminal; name the page's fields instead of the CLI flags.
fn plain(msg: &str) -> String {
    let s = msg.replace("--start", "the start time").replace("--near", "the place").replace("--claim", "the claimed place").replace("raise --max-cache-gb", "allow more disk space under \"When did it start?\"").replace("--days", "the number of days")
        .replace("and --offline is set; give", "and this app was started with downloads turned off; give")
        .replace("and --offline is set; run without --offline to download it", "and this app was started with downloads turned off. Close it and start it again with downloads allowed");
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

fn summary(rep: &Report) -> Summary {
    let alt = rep.alternatives.first();
    Summary {
        best: match (&rep.posterior, &rep.location) {
            (Some(p), Some(_)) => Some(Location { lat: p.answer.lat, lon: p.answer.lon, radius_m: None }),
            (_, l) => l.as_ref().map(|l| Location { lat: l.lat, lon: l.lon, radius_m: None }),
        },
        confidence: rep.confidence.as_ref().map(|c| c.level.clone()),
        ambiguity: alt.map(|a| {
            let at = format!("{:.1} km {}", a.distance_km, a.direction);
            if a.same_aircraft && rep.recordings.iter().filter(|p| p.role == app::together::Role::Backs).count() > 1 {
                format!("The same aircraft fit a spot {at} of here almost as well, even with these recordings together. One with a plane on another path could settle it.")
            } else if a.same_aircraft {
                format!("The same aircraft fit a spot {at} of here almost as well: a single pass can't tell which side of its path you were on.")
            } else {
                format!("A spot {at} of here, matched to different aircraft, fits almost as well.")
            }
        }),
        alternative: alt.map(|a| Location { lat: a.lat, lon: a.lon, radius_m: None }),
        aircraft: rep
            .aircraft
            .iter()
            .map(|m| Aircraft {
                label: m.registration.clone().unwrap_or_else(|| m.icao24.clone()),
                type_code: m.type_code.clone(),
                t_audio_s: Some(m.t_audio_s),
                jet: m.jet,
            })
            .collect(),
    }
}

struct PageUi<'a> {
    page: &'a Link<'a>,
    allow_download: bool,
    fraction: Cell<Option<f64>>,
    pct: Cell<u64>,
    /// When the last message went to the page.
    sent: Cell<Option<Instant>>,
}

/// A long search goes on for minutes within one percent; its time left is still sent this often.
const RESEND: Duration = Duration::from_secs(5);

impl PageUi<'_> {
    fn send(&self, stage: &str, message: &str) {
        self.sent.set(Some(Instant::now()));
        let message = message.trim().trim_end_matches('.').to_string();
        (self.page.progress)(Progress { stage: stage.into(), fraction: self.fraction.get(), message, at: None });
    }
}

impl Ui for PageUi<'_> {
    fn info(&self, msg: &str) {
        self.send("note", msg);
    }

    fn step(&self, stage: &str, fraction: f64, msg: &str) {
        self.fraction.set(Some(fraction));
        self.send(stage, msg);
    }

    fn first_match(&self, lat: f64, lon: f64, msg: &str) {
        let at = Some(Location { lat, lon, radius_m: None });
        (self.page.progress)(Progress { stage: "first".into(), fraction: self.fraction.get(), message: msg.into(), at });
    }

    // Saved to job.json like the downloads, so only whole-percent changes and a refresh now and then go on.
    fn working(&self, stage: &str, fraction: f64, msg: &str) {
        let pct = 1000 + (fraction * 100.0) as u64;
        if pct != self.pct.replace(pct) || self.sent.get().is_none_or(|t| t.elapsed() >= RESEND) {
            self.fraction.set(Some(fraction));
            self.send(stage, msg);
        }
    }

    fn confirm(&self, _: &str) -> bool {
        self.allow_download
    }

    fn stopped(&self) -> bool {
        (self.page.stopped)()
    }

    fn may_download(&self) -> bool {
        self.allow_download
    }

    // Each call is saved to job.json, so only whole-percent changes are forwarded.
    fn progress(&self, label: &str, done: u64, total: u64) {
        if let Some(pct) = (done * 100).checked_div(total)
            && pct != self.pct.replace(pct)
        {
            self.send("download", &format!("Downloading {label}: {pct}% of {}", app::size_text(total)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn the_first_match_reaches_the_page_with_its_place() {
        let said = RefCell::new(Vec::new());
        let link = Link { progress: &|p: Progress| said.borrow_mut().push(p), stopped: &|| false };
        let ui = PageUi { page: &link, allow_download: true, fraction: Cell::new(Some(0.7)), pct: Cell::new(u64::MAX), sent: Cell::new(None) };
        ui.first_match(40.4, -83.2, "First match, still checking");
        let p = said.borrow()[0].clone();
        assert_eq!((p.stage.as_str(), p.at.map(|a| (a.lat, a.lon))), ("first", Some((40.4, -83.2))));
    }

    /// BUG-20261228-08: an unknown place name was still looked up on the internet.
    #[test]
    fn with_downloads_off_nothing_is_asked_of_the_network() {
        let tmp = tempfile::tempdir().unwrap();
        let app = AppBackend { allow_download: false, cache: Some(tmp.path().into()), max_cache_gb: 20.0, config: None, last: Default::default() };
        let mut req = LocateRequest { start: Some("2026-05-14T17:02Z".into()), near: Some("Livermore, CA".into()), ..Default::default() };
        assert!(app.request(&req).unwrap().offline);
        let e = app.estimate(&req).unwrap_err().to_string();
        assert!(e.contains("downloads turned off") && !e.contains("--"), "{e}");
        req.near = Some("40.4,-83.2".into());
        assert!(app.estimate(&req).is_ok());
    }

    #[test]
    fn the_time_left_is_sent_again_within_one_percent() {
        let said = RefCell::new(Vec::new());
        let link = Link { progress: &|p: Progress| said.borrow_mut().push(p.message), stopped: &|| false };
        let ui = PageUi { page: &link, allow_download: true, fraction: Cell::new(None), pct: Cell::new(u64::MAX), sent: Cell::new(None) };
        ui.working("search", 0.501, "9 minutes left");
        ui.working("search", 0.502, "8 minutes left");
        ui.sent.set(Instant::now().checked_sub(RESEND));
        ui.working("search", 0.503, "7 minutes left");
        assert_eq!(*said.borrow(), ["9 minutes left", "7 minutes left"]);
    }
}
