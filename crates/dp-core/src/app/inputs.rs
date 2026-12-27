//! Resolve the request's loose inputs (start time, place, terrain) into what the search needs.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;

use super::cache::Cache;
use super::claim::{self, Claimed};
use super::filetime::{FileTime, recording_time};
use super::geocode::geocode;
use super::place::{Area, DEFAULT_RADIUS_KM, MAX_RADIUS_KM, Near, area, circle, missing_near, parse_near};
use super::report::{Report, Status};
use super::ui::Ui;
use super::when::{DEFAULT_TOLERANCE_S, ParsedStart, StartPrior, fmt_utc, missing_start, parse_start, parse_tolerance};
use super::{LocateRequest, NeedsInput};
use crate::dem::{Dem, DemFetchOptions, DemProgress, ensure_dem};

pub enum Given {
    User(ParsedStart),
    File(f64, String),
    /// From a device that writes when it started.
    FileStart(f64, String),
}

pub(super) fn to_come(t: f64) -> bool {
    t > SystemTime::now().duration_since(UNIX_EPOCH).map_or(f64::INFINITY, |d| d.as_secs_f64()) + FUTURE_SLACK_S
}

/// A start time that isn't in the future.
pub fn past_start(s: &str) -> Result<ParsedStart, NeedsInput> {
    let p = parse_start(s)?;
    if to_come(p.t) {
        return Err(NeedsInput(format!(
            "--start \"{}\" is {}, which is in the future; check the date and the UTC offset.",
            s.trim(),
            fmt_utc(p.t)
        )));
    }
    Ok(p)
}

/// `--start`, else the file's own timestamp, else ask.
pub fn given_start(req: &LocateRequest) -> Result<Given, NeedsInput> {
    if let Some(s) = &req.start {
        return Ok(Given::User(past_start(s)?));
    }
    match recording_time(&req.audio) {
        FileTime::Found(t, what) | FileTime::Started(t, what) if to_come(t) => Err(NeedsInput(format!(
            "The {what} in the file is {}, which is in the future, so the clock that wrote it was wrong; add --start.",
            fmt_utc(t)
        ))),
        FileTime::Found(t, what) => Ok(Given::File(t, what)),
        FileTime::Started(t, what) => Ok(Given::FileStart(t, what)),
        FileTime::NoZone(raw) => Err(NeedsInput(format!(
            "The file says it was recorded at \"{raw}\" but not in which time zone; add --start \"{raw} -07:00\" with your UTC offset."
        ))),
        FileTime::Unknown => Err(missing_start()),
    }
}

/// Which of "start" and "near" a `NeedsInput` report is waiting on (both when both are missing); empty when
/// it is waiting on something else, such as consent to download.
pub fn missing_fields(req: &LocateRequest, rep: &Report) -> Vec<&'static str> {
    if rep.status != Status::NeedsInput {
        return Vec::new();
    }
    let start_bad = given_start(req).is_err();
    // Steps run start → area → tolerance, so a failure after a good start and before the area is the place.
    // Without --near the whole country is searched; it asks for --near only when that is ambiguous.
    let near_bad = match req.near.as_deref() {
        Some(s) => parse_near(s).is_err() || (!start_bad && rep.area.is_none()),
        // The claimed place stands in for it, if it can be searched.
        None if req.claim.is_some() => rep.claim.is_some() && rep.area.is_none(),
        None => start_bad || rep.message.as_deref().is_some_and(|m| m.starts_with(super::nationwide::ASK_NEAR)),
    };
    // The claimed place is read after --near, or stands in for it, and is judged as soon as it is known.
    let claim_bad = !start_bad && req.claim.is_some() && rep.claim.is_none() && (rep.area.is_some() || req.near.is_none());
    let tolerance_bad = !start_bad && !near_bad && !claim_bad && (rep.area.is_some() || req.near.is_none()) && rep.start.is_none();
    [("start", start_bad || tolerance_bad), ("near", near_bad), ("claim", claim_bad)].into_iter().filter(|f| f.1).map(|f| f.0).collect()
}

pub fn start_prior(given: &Given, tolerance: Option<&str>, duration_s: f64) -> Result<StartPrior, NeedsInput> {
    let tol = |own: Option<f64>| -> Result<f64, NeedsInput> {
        match tolerance {
            Some(s) => parse_tolerance(s),
            None => Ok(own.unwrap_or(DEFAULT_TOLERANCE_S)),
        }
    };
    Ok(match given {
        Given::User(p) => {
            let t = tol(p.tolerance_s)?;
            StartPrior { lo: p.t - t, hi: p.t + t, nominal: p.t, source: "--start".into() }
        }
        Given::FileStart(ts, what) => {
            let t = tol(None)?;
            StartPrior { lo: ts - t, hi: ts + t, nominal: *ts, source: format!("{what} in the file") }
        }
        // Devices stamp either the start or the end of a recording, so allow both.
        Given::File(ts, what) => {
            let t = tol(None)?;
            StartPrior { lo: ts - duration_s - t, hi: ts + t, nominal: *ts, source: format!("{what} in the file") }
        }
    })
}

/// The claimed place (`claim::judge`), if one was given. It can be anywhere, and wider than a search, as it isn't searched.
pub fn claimed(req: &LocateRequest, cache: &Cache, ui: &dyn Ui) -> Result<Option<Claimed>> {
    let Some(s) = req.claim.as_deref() else { return Ok(None) };
    let own = |e: NeedsInput| NeedsInput(e.0.replace("--near", "--claim").replace("The search radius", "The radius of --claim"));
    let (near, label) = named(s, req, cache, ui).map_err(|e| match e.downcast::<NeedsInput>() {
        Ok(n) => own(n).into(),
        Err(e) => e,
    })?;
    let exact = match near {
        Near::Point { radius_km: None, .. } => Some(if label.is_some() { claim::PLACE_KM } else { claim::POINT_KM }),
        _ => None,
    };
    let bbox = if let Near::BBox(b) = near { Some(b) } else { None };
    let place = circle(&near, label.as_deref(), exact).map_err(own)?;
    if place.radius_km > claim::MAX_KM {
        return Err(NeedsInput(format!("--claim is too wide to check; give a place within {:.0} km.", claim::MAX_KM)).into());
    }
    Ok(Some(Claimed { place, bbox }))
}

/// `--near`.
pub fn resolve_area(req: &LocateRequest, cache: &Cache, ui: &dyn Ui) -> Result<Area> {
    let (near, label) = named(req.near.as_deref().ok_or_else(missing_near)?, req, cache, ui)?;
    Ok(area(&near, label.as_deref(), req.radius_km)?)
}

/// The surroundings of the claimed place, searched when there is no `--near`.
pub fn around(c: &Area, radius_km: Option<f64>) -> Result<Area, NeedsInput> {
    let radius = radius_km.unwrap_or(c.radius_km.clamp(DEFAULT_RADIUS_KM, MAX_RADIUS_KM));
    area(&Near::Point { lat: c.lat, lon: c.lon, radius_km: None }, Some(&c.label), Some(radius))
        .map_err(|e| NeedsInput(format!("{} To search somewhere else, add --near.", e.0)))
}

/// A place as typed, looked up when it is a name, with what to call it.
fn named(s: &str, req: &LocateRequest, cache: &Cache, ui: &dyn Ui) -> Result<(Near, Option<String>)> {
    Ok(match parse_near(s)? {
        Near::Place(q) => {
            let p = geocode(&q, &cache.geocode_file(), req.offline)?;
            ui.info(&format!("{q}: {} ({:.4}, {:.4})", p.name, p.lat, p.lon));
            (Near::Point { lat: p.lat, lon: p.lon, radius_km: None }, Some(format!("{q} ({:.4}, {:.4})", p.lat, p.lon)))
        }
        Near::BBox(b) => (Near::BBox(b), Some(format!("the box {}", s.trim()))),
        p => (p, None),
    })
}

/// Most ground-height data fetched for one search (about 16 one-degree tiles).
const MAX_DEM_BYTES: u64 = 1_000_000_000;

/// How far ahead of this computer's clock a start time may be, in case that clock is slow.
const FUTURE_SLACK_S: f64 = 600.0;

/// Metres per degree of latitude.
const M_PER_DEG: f64 = 111_000.0;

/// Tries at getting the ground heights before giving up, and the pause between them.
const DEM_TRIES: u32 = 3;
const DEM_PAUSE: std::time::Duration = std::time::Duration::from_secs(2);

/// Ground heights for the whole area, every tile it reaches into included: from the cache, else downloaded. Without them
/// nothing is searched unless flat ground was asked for, since a spot found on the wrong height can be kilometres off.
pub fn terrain(req: &LocateRequest, cache: &Cache, a: &Area, ui: &dyn Ui) -> Result<(Option<Dem>, String)> {
    let dlat = a.radius_km * 1000.0 / M_PER_DEG;
    let dlon = dlat / a.lat.to_radians().cos();
    let bbox = [a.lon - dlon, a.lat - dlat, a.lon + dlon, a.lat + dlat];
    if let Some(p) = &req.dem {
        let d = Dem::open(p)?;
        if d.spans(bbox) {
            return Ok((Some(d), format!("DEM {}", p.display())));
        }
        if !req.flat_ground {
            return Err(NeedsInput(format!(
                "{} doesn't reach over the whole search area, {} km around {}. The rest would be searched as if it were at sea level, so nothing was. Use a file that covers it or a smaller --radius-km, leave --dem out to have the heights downloaded, or add --flat-ground to accept that.",
                p.display(), a.radius_km, a.label
            )).into());
        }
        return Ok((Some(d), format!("DEM {}, and flat ground at sea level where it doesn't reach, as asked for", p.display())));
    }
    if req.flat_ground {
        return Ok((None, "flat ground at sea level, as asked for; on high ground the location can be far off".into()));
    }
    let progress = |p: DemProgress<'_>| {
        if let DemProgress::Download { file, done, total: Some(total) } = p {
            ui.progress(&format!("ground heights {file}"), done, total);
        }
    };
    let offline = req.offline || !ui.may_download();
    let opts = DemFetchOptions { offline, max_download_bytes: MAX_DEM_BYTES, progress: Some(&progress), ..Default::default() };
    let mut tries = 1;
    let err = loop {
        match ensure_dem(bbox, &cache.root, &opts) {
            Ok(d) => return Ok((Some(d), "ground heights from the 30 m elevation model".into())),
            // Tiles that did arrive are kept, so another try only asks for the rest.
            Err(_) if !offline && tries < DEM_TRIES && !ui.stopped() => std::thread::sleep(DEM_PAUSE),
            Err(e) => break e,
        }
        tries += 1;
    };
    let mut found: Vec<_> = std::fs::read_dir(cache.dem_dir())
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "u16"))
        .collect();
    found.sort();
    // One that only holds the middle would leave the rest of the area on flat ground.
    if let Some((d, p)) = found.into_iter().find_map(|p| Some((Dem::open(&p).ok().filter(|d| d.spans(bbox))?, p))) {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        return Ok((Some(d), format!("ground heights from {name}")));
    }
    let why = if offline { "aren't in the cache, and nothing may be downloaded".into() } else { format!("could not be downloaded ({err:#})") };
    Err(NeedsInput(format!(
        "the ground heights around {} {why}. Without them the spot can be far off, so nothing was searched. {}. The dopplerprint command can also search as if the ground were at sea level, with --flat-ground.",
        a.label,
        if offline { "Allow downloads and search again with a connection" } else { "Check the connection and try again" }
    ))
    .into())
}

/// Registrations for `icaos` from the cached tar1090-db registry (`ICAO;reg;type;...`), if present.
pub fn registrations(typedb: &Path, icaos: &[u32]) -> HashMap<u32, String> {
    let Some(raw) = ["aircraft.csv.gz", "aircraft.csv"].iter().find_map(|f| std::fs::read(typedb.join(f)).ok()) else {
        return HashMap::new();
    };
    let reader: Box<dyn Read> =
        if raw.starts_with(&[0x1f, 0x8b]) { Box::new(flate2::read::MultiGzDecoder::new(&raw[..])) } else { Box::new(&raw[..]) };
    let mut out = HashMap::new();
    for line in BufReader::new(reader).lines().map_while(std::io::Result::ok) {
        let mut f = line.split(';');
        let (Some(hex), Some(reg)) = (f.next(), f.next()) else { continue };
        if let Ok(icao) = u32::from_str_radix(hex, 16)
            && icaos.contains(&icao)
            && !reg.is_empty()
        {
            out.insert(icao, reg.to_string());
        }
    }
    out
}
