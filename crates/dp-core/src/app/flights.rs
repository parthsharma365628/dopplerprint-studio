//! Get the flights a search needs: from a day already in the cache, by taking only the aircraft near the search
//! area out of the adsb.lol archive (a few hundred MB), or by downloading the whole day (~3.5 GB). docs/DATA.md.

use std::collections::{BTreeSet, HashSet};
use std::fs::{File, TryLockError};
use std::io::{BufRead, BufReader, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use flate2::read::MultiGzDecoder;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use super::NeedsInput;
use super::cache::{Cache, gb};
use super::fetch::{Day, FetchOptions, dates_between, ensure_days, ensure_typedb, release};
use super::http;
use super::inputs::{past_start, resolve_area, terrain};
use super::place::Area;
use super::ui::Ui;
use super::watch::Stopped;
use super::LocateRequest;
use crate::adsb::heatmap::{self, Bbox};
use crate::adsb::trace::{Alt, RawPoint, parse_trace};
use crate::adsb::partial::{Layout, OverBudget, RangeRead, parallel, read_traces};
use crate::adsb::{IngestOptions, TrackQuery, ingest_day, load_tracks};
use crate::dem::geoid_undulation;
use crate::geo::Geodetic;
use crate::track::Track;

/// Cruising jets never matter acoustically; lower jets are kept and flagged.
pub const MAX_ALT_M: f64 = 9_000.0;

/// Snapshots are looked at this far beyond the area and the times asked for: positions there are up to 10 s apart
/// and drop out where reception is poor.
const EXTRA_M: f64 = 8_000.0;
const EXTRA_S: f64 = 120.0;
const EXTRA_ALT_M: f64 = 600.0;
/// Rough cost of finding and reading the traces of one area, for the question put to the user.
const TRACES_BYTES: u64 = 250_000_000;
/// The same for one half hour of who flew where.
const HEATMAP_BYTES: u64 = 18_000_000;

/// Where flights come from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// Only the area when a place is given, else the whole day; days already in the cache are used as they are.
    #[default]
    Auto,
    Area,
    Day,
}

impl std::str::FromStr for Source {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "auto" => Ok(Self::Auto),
            "area" => Ok(Self::Area),
            "day" => Ok(Self::Day),
            _ => Err(format!("\"{s}\" is not auto, area or day")),
        }
    }
}

/// For the report: what the flights came from.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Info {
    pub provider: &'static str,
    /// `Day` or `Area`.
    pub source: Source,
    /// Some days were whole (`Day`) and some only the area.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mixed: bool,
    pub dates: Vec<String>,
    /// Bytes of flight data downloaded for this search; 0 when everything was in the cache.
    pub downloaded: u64,
    /// Aircraft that flew nearby at the time but whose track the archive lacks, so they can't be found.
    pub no_track: usize,
}

/// A track store and the times it can answer for.
pub struct Flights {
    pub store: PathBuf,
    pub info: Info,
    cache: Cache,
    bbox: Option<Bbox>,
}

impl Flights {
    /// Whether every flight in the area during `window` is in the store.
    pub fn covers(&self, window: (f64, f64)) -> bool {
        dates_between(window.0, window.1).iter().all(|d| match self.bbox {
            None => self.cache.has_day(d),
            Some(b) => Pool::open(&self.cache, d).covers(b, clip(window, d)),
        })
    }

    /// How many aircraft were near during `window` without a track.
    fn absent(&self, window: (f64, f64)) -> usize {
        let Some(b) = self.bbox else { return 0 };
        dates_between(window.0, window.1).iter().map(|d| Pool::open(&self.cache, d).absent(b, window).len()).sum()
    }

    pub fn tracks(&self, q: &TrackQuery, ui: &dyn Ui) -> Result<Vec<Track>> {
        let waiting = || ui.info("Waiting for another search to finish storing flights...");
        if self.bbox.is_none() {
            return load_tracks(&self.store, q);
        }
        let held = hold(&self.cache, false, &waiting)?;
        let found = load_tracks(&self.store, q);
        if held.is_some() || !area_root(&self.cache).join("lock").exists() {
            return found;
        }
        // Read without a lock because there was none. Somebody has made one since, and may have changed the store.
        let _held = hold(&self.cache, false, &waiting)?;
        load_tracks(&self.store, q)
    }
}

/// South, west, north, east of everything within `reach_m` of the area's edge.
pub fn bbox(a: &Area, reach_m: f64) -> Bbox {
    let reach = a.radius_km * 1000.0 + reach_m;
    let (dlat, dlon) = (reach / 111_000.0, reach / (111_000.0 * a.lat.to_radians().cos()));
    (a.lat - dlat, a.lon - dlon, a.lat + dlat, a.lon + dlon)
}

/// The flights wanted.
#[derive(Clone, Copy, Debug)]
pub struct Wanted<'a> {
    pub source: Source,
    /// `None` for a nationwide search.
    pub near: Option<Bbox>,
    pub max_alt_m: f64,
    pub window: (f64, f64),
    /// Windows the chance check would like as well: fetched along with the area, never a reason to download
    /// another day.
    pub others: &'a [(f64, f64)],
}

/// Bytes still to be downloaded for one date, and what stays on the disk of them.
#[derive(Clone, Copy, Debug)]
pub(super) struct Need {
    pub download: u64,
    pub kept: u64,
}

/// A whole day: the archive, and the store made of it.
const DAY_NEED: Need = Need { download: 3_500_000_000, kept: 1_600_000_000 };
/// Kept of one area and date. Rural areas took under 20 MB.
const AREA_KEPT: u64 = 100_000_000;

impl Need {
    /// Two stretches of time that need parts of the same date: never more than the date's whole archive.
    pub fn and(self, o: Need) -> Need {
        let most = self.download.max(o.download).max(DAY_NEED.download);
        Need { download: (self.download + o.download).min(most), kept: self.kept.max(o.kept) }
    }
}

/// About what `ensure` would download for `w`, by date.
pub(super) fn need(cache: &Cache, w: &Wanted) -> Vec<(String, Need)> {
    let dates = dates_between(w.window.0, w.window.1);
    let missing = dates.iter().filter(|d| !cache.has_day(d));
    let near = w.near.filter(|_| w.source != Source::Day);
    let Some(b) = near else { return missing.map(|d| (d.clone(), DAY_NEED)).collect() };
    // Days in the cache are used only when every date of the window is there.
    if missing.count() == 0 {
        return Vec::new();
    }
    let mut spans = vec![w.window];
    spans.extend(w.others.iter().filter(|w| dates_between(w.0, w.1).iter().all(|d| dates.contains(d))));
    let of = |d: &String| {
        let lacks = Pool::open(cache, d).lacks(b, &spans, d);
        (!lacks.is_empty()).then(|| (d.clone(), Need { download: roughly(&lacks, d), kept: AREA_KEPT }))
    };
    dates.iter().filter_map(of).collect()
}

pub fn ensure(cache: &Cache, w: &Wanted, o: &FetchOptions, ui: &dyn Ui) -> Result<Flights> {
    let Wanted { source, near, max_alt_m, window, others } = *w;
    let dates = dates_between(window.0, window.1);
    let days = |downloaded| Flights {
        store: cache.store(),
        info: Info { provider: "adsb.lol", source: Source::Day, mixed: false, dates: dates.clone(), downloaded, no_track: 0 },
        cache: cache.clone(),
        bbox: None,
    };
    if dates.iter().all(|d| cache.has_day(d)) {
        return Ok(days(0));
    }
    let near = match (source, near) {
        (Source::Area, None) => {
            return Err(NeedsInput(
                "Fetching only the flights nearby needs to know where: give a place to search near (--near), or use --flights auto to search the whole country.".into(),
            )
            .into());
        }
        (Source::Day, _) => None,
        (_, n) => n,
    };
    if let Some(b) = near {
        let mut f = Flights {
            store: area_root(cache).join("store"),
            info: Info { provider: "adsb.lol", source: Source::Area, mixed: false, dates: dates.clone(), downloaded: 0, no_track: 0 },
            cache: cache.clone(),
            bbox: Some(b),
        };
        let mut spans = vec![window];
        spans.extend(others.iter().filter(|w| dates_between(w.0, w.1).iter().all(|d| dates.contains(d))));
        // Without a connection the search can go ahead on `window` alone, with fewer times for the chance check.
        if spans.iter().all(|w| f.covers(*w)) || (o.offline && f.covers(window)) {
            f.info.no_track = f.absent(window);
            return Ok(f);
        }
        match fetch_area(cache, &dates, &Near { bbox: b, max_alt_m, spans: &spans }, o, ui) {
            Ok(n) => {
                f.info.downloaded = n;
                f.info.no_track = f.absent(window);
                return Ok(f);
            }
            Err(e) if e.is::<Unusable>() && !e.is::<NotReached>() => {
                if source == Source::Area {
                    return Err(e.context("this archive can't be read in part; get the whole day instead (--flights day)"));
                }
                ui.info(&format!("This archive can't be read in part, so the whole day is needed ({:#}).", e.root_cause()));
            }
            Err(e) => return Err(e),
        }
    }
    Ok(days(ensure_days(cache, &dates, o, ui)?))
}

pub struct Nearby {
    pub area: Area,
    /// Ground at the centre of the area, where heights for it are in the cache; else sea level.
    pub ground: Geodetic,
    pub info: Info,
    pub tracks: Vec<Track>,
}

/// Flights near `req.near` for `hours` from `req.start`, fetched if need be, as `locate` would load them.
pub fn nearby(req: &LocateRequest, hours: f64, ui: &dyn Ui) -> Result<(Nearby, (f64, f64))> {
    req.check()?;
    let cache = Cache::resolve(req.cache.as_deref())?;
    let start = past_start(req.start.as_deref().unwrap_or_default())?.t;
    let area = resolve_area(req, &cache, ui)?;
    let window = (start, start + hours * 3600.0);
    let b = bbox(&area, 0.0);
    let w = Wanted { source: req.flights, near: Some(b), max_alt_m: MAX_ALT_M, window, others: &[] };
    let o = FetchOptions { offline: req.offline, yes: req.yes, keep_raw: req.keep_raw, max_cache_gb: req.max_cache_gb };
    let f = ensure(&cache, &w, &o, ui)?;
    let q = TrackQuery { t_start: window.0, t_end: window.1, bbox: Some(b), max_alt_m: Some(MAX_ALT_M), exclude_engines: Vec::new() };
    let sea = geoid_undulation(area.lat, area.lon);
    // A list of flights is not worth 60 MB of ground heights.
    let dem = terrain(&LocateRequest { offline: true, ..req.clone() }, &cache, &area, ui).ok().and_then(|t| t.0);
    let h_ell_m = dem.and_then(|d| d.height_ellipsoid_latlon(area.lat, area.lon)).unwrap_or(sea);
    let ground = Geodetic { lat_deg: area.lat, lon_deg: area.lon, h_ell_m };
    Ok((Nearby { area, ground, info: f.info.clone(), tracks: f.tracks(&q, ui)? }, window))
}

/// Keeps other searches from changing the area store while this one reads it, or from using it while this one
/// changes it. Several can read at once. Freed when the file is closed, also after a crash. `None` when reading a
/// cache that nobody here can write to.
fn hold(cache: &Cache, change: bool, waiting: &dyn Fn()) -> Result<Option<File>> {
    let root = area_root(cache);
    let path = root.join("lock");
    // Windows locks only a file that is open for reading or writing; for appending alone it says "access is denied".
    let open = || File::options().create(true).read(true).append(true).open(&path);
    let f = match std::fs::create_dir_all(&root).and_then(|()| open()) {
        Err(e) if !change && matches!(e.kind(), ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem) => match File::open(&path) {
            Ok(f) => f,
            Err(_) => return Ok(None),
        },
        f => f.with_context(|| format!("opening {}", path.display()))?,
    };
    let free = if change { f.try_lock() } else { f.try_lock_shared() };
    if matches!(free, Err(TryLockError::WouldBlock)) {
        waiting();
    }
    if free.is_err() {
        if change { f.lock() } else { f.lock_shared() }.with_context(|| format!("locking {}", path.display()))?;
    }
    Ok(Some(f))
}

fn area_root(cache: &Cache) -> PathBuf {
    cache.root.join("adsb/area")
}

pub(super) fn day0(date: &str) -> f64 {
    crate::adsb::manifest::parse_utc(date).unwrap_or(0.0)
}

pub(super) fn clip(w: (f64, f64), date: &str) -> (f64, f64) {
    let d = day0(date);
    (w.0.max(d), w.1.min(d + 86_400.0))
}

/// Where things are in the archive called `of`: its files, their sizes and versions.
#[derive(Serialize, Deserialize)]
struct KeptLayout {
    of: String,
    layout: Layout,
}

/// Times and a box for which every aircraft's trace is in the pool, but for those the archive has none of.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Span {
    bbox: Bbox,
    t0: f64,
    t1: f64,
    #[serde(default)]
    absent: Vec<String>,
    /// Traces in the pool when this was written; they are only ever added to.
    #[serde(default)]
    kept: usize,
}

/// One day's traces fetched so far, whole days of single aircraft, for any area.
struct Pool {
    dir: PathBuf,
    spans: Vec<Span>,
}

impl Pool {
    fn open(cache: &Cache, date: &str) -> Pool {
        let dir = area_root(cache).join("raw").join(date);
        let spans: Vec<Span> = std::fs::read(dir.join("spans.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let mut p = Pool { dir, spans };
        let kept = p.count();
        let ready = kept == 0 || crate::adsb::manifest::day_whole(&crate::adsb::manifest::day_dir(&area_root(cache).join("store"), date));
        // Something was deleted or damaged since. What is left is used again, and the rest fetched.
        if !ready || p.spans.iter().any(|s| s.kept > kept) {
            p.spans.clear();
        }
        p
    }

    fn covers(&self, b: Bbox, w: (f64, f64)) -> bool {
        // Numbers come back from JSON a rounding error off, which must not count as a gap. 1e-6 is 0.1 m or 1 µs.
        const E: f64 = 1e-6;
        let mut fits: Vec<(f64, f64)> = self
            .spans
            .iter()
            .filter(|s| s.bbox.0 <= b.0 + E && s.bbox.1 <= b.1 + E && s.bbox.2 >= b.2 - E && s.bbox.3 >= b.3 - E)
            .map(|s| (s.t0, s.t1))
            .collect();
        fits.sort_by(|x, y| x.0.total_cmp(&y.0));
        if !fits.iter().any(|f| f.0 <= w.0 + E && f.1 >= w.0 - E) {
            return false;
        }
        let mut upto = w.0;
        for (a, z) in fits {
            if a <= upto + E {
                upto = upto.max(z);
            }
        }
        upto >= w.1 - E
    }

    /// Aircraft without a track in the fetches that `b` and `w` touch. A fetch is wider than `w`, so not all were as near.
    fn absent(&self, b: Bbox, w: (f64, f64)) -> BTreeSet<&str> {
        let near = |s: &&Span| s.t0 <= w.1 && s.t1 >= w.0 && s.bbox.0 <= b.2 && s.bbox.2 >= b.0 && s.bbox.1 <= b.3 && s.bbox.3 >= b.1;
        self.spans.iter().filter(near).flat_map(|s| s.absent.iter().map(String::as_str)).collect()
    }

    /// The parts of `spans` on `date`, this pool's day, that still have to be fetched.
    fn lacks(&self, b: Bbox, spans: &[(f64, f64)], date: &str) -> Vec<(f64, f64)> {
        let left: Vec<_> = spans.iter().filter(|w| clipped(&[**w], date).iter().any(|c| !self.covers(b, *c))).copied().collect();
        clipped(&left, date)
    }

    fn traces(&self) -> PathBuf {
        self.dir.join("traces")
    }

    /// Number of traces kept.
    fn count(&self) -> usize {
        let names = std::fs::read_dir(self.traces()).into_iter().flatten().flatten();
        names.filter(|e| e.path().extension().is_some_and(|x| x == "json")).count()
    }

    /// Whether the whole, undamaged trace of `id` is there.
    fn has(&self, id: u32) -> bool {
        let id = crate::adsb::model::format_icao(id);
        let day = self.dir.file_name().and_then(|d| d.to_str()).map_or(f64::NAN, day0);
        File::open(self.traces().join(format!("trace_full_{id}.json"))).and_then(|f| whole_trace(f, &id, day)).unwrap_or(false)
    }

    fn layout(&self, of: &str) -> Option<Layout> {
        self.kept_layout().filter(|k| k.of == of).map(|k| k.layout)
    }

    fn kept_layout(&self) -> Option<KeptLayout> {
        serde_json::from_slice(&std::fs::read(self.dir.join("layout.json")).ok()?).ok()
    }

    /// Start over when the traces came from another version of the archive than `of`.
    fn renew(&mut self, of: &str) -> Result<()> {
        if self.kept_layout().is_some_and(|k| k.of != of) && self.dir.is_dir() {
            crate::files::remove_dir_all(&self.dir).with_context(|| format!("removing {}", self.dir.display()))?;
            self.spans.clear();
        }
        Ok(())
    }

    fn keep_layout(&self, of: &str, layout: Layout) -> Result<Layout> {
        let k = KeptLayout { of: of.into(), layout };
        write_whole(&self.dir.join("layout.json"), &serde_json::to_vec(&k)?)?;
        Ok(k.layout)
    }
}

/// The longest of 6,100 real traces unpacks to 6 MB. One cut here is no JSON.
const MOST_UNPACKED: u64 = 30_000_000;
/// A trace is one day; its last fix may come a little after.
const MOST_S: f64 = 90_000.0;
/// Real traces hold heights from -2,450 to 92,800 feet, wrong ones included, which are dealt with later.
const HEIGHTS_FT: std::ops::RangeInclusive<f64> = -5_000.0..=200_000.0;

/// Whether `f` holds a whole trace of `id` on the day that starts at `day`. Read to the end: only there does the checksum of the archive's gzip tell.
fn whole_trace(f: impl Read, id: &str, day: f64) -> std::io::Result<bool> {
    let mut f = BufReader::new(f);
    let packed = f.fill_buf()?.starts_with(&[0x1f, 0x8b]);
    let text: Box<dyn Read + '_> = if packed { Box::new(MultiGzDecoder::new(f)) } else { Box::new(f) };
    let mut all = Vec::new();
    text.take(MOST_UNPACKED).read_to_end(&mut all)?;
    // Read as it will be when it is stored, so nothing passes here that is of no use there.
    let Ok(t) = parse_trace(&all) else { return Ok(false) };
    let height = |p: &RawPoint| if let Alt::Feet(h) = p.alt { HEIGHTS_FT.contains(&h) } else { true } && p.alt_geom_ft.is_none_or(|h| HEIGHTS_FT.contains(&h));
    let real = |p: &RawPoint| height(p) && (0.0..=MOST_S).contains(&p.dt) && p.lat.abs() <= 90.0 && p.lon.abs() <= 180.0;
    Ok(t.icao == id && (day..day + 86_400.0).contains(&t.timestamp) && !t.trace.is_empty() && t.trace.iter().all(real) && t.trace.iter().any(|p| p.alt != Alt::Missing || p.alt_geom_ft.is_some()))
}

/// Writes one trace of the archive into `dir`. One that couldn't be read back later is as good as none: it isn't kept,
/// and its aircraft is returned.
fn keep_trace(dir: &Path, day: f64, name: &str, bytes: &[u8]) -> Result<Option<String>> {
    let id = name.trim_start_matches("trace_full_").trim_end_matches(".json");
    if !whole_trace(bytes, id, day).unwrap_or(false) {
        return Ok(Some(id.to_string()));
    }
    crate::files::write_soon(&dir.join(name), bytes).with_context(|| format!("writing {name}"))?;
    Ok(None)
}

fn write_whole(path: &Path, bytes: &[u8]) -> Result<()> {
    crate::files::write_whole(path, bytes).with_context(|| format!("writing {}", path.display()))
}

/// The parts of a release as one stretch of bytes.
struct Remote {
    parts: Vec<Part>,
    size: u64,
    /// Changes when the archive is published again.
    version: String,
    read: AtomicU64,
    /// The person asked to stop, so no lost connection is waited for any longer.
    stop: AtomicBool,
    /// A read has failed more than once and is being tried again.
    lost: AtomicBool,
}

struct Part {
    url: String,
    /// Signed address behind `url`; expires after some minutes.
    at: RwLock<String>,
    start: u64,
    size: u64,
}

impl Remote {
    fn open(day: &Day) -> Result<Remote> {
        let mut parts = Vec::new();
        let mut size = 0;
        let mut version = String::new();
        for a in &day.parts {
            let http::Found { at, size: n, etag } = http::resolve(&a.url)?.with_context(|| format!("{} is gone", a.name))?;
            version += &format!("{} {n} {etag}\n", a.name);
            parts.push(Part { url: a.url.clone(), at: RwLock::new(at), start: size, size: n });
            size += n;
        }
        Ok(Remote { parts, size, version, read: AtomicU64::new(0), stop: AtomicBool::new(false), lost: AtomicBool::new(false) })
    }

    /// Passes on how far a download of `total` bytes is and that the connection is gone, and stops it when asked to.
    fn told<'a>(&'a self, ui: &'a dyn Ui, total: u64, label: String) -> impl FnMut(usize, usize) -> Result<()> + 'a {
        let mut said = false;
        move |done, all| {
            if ui.stopped() {
                self.stop.store(true, Ordering::Relaxed);
                return Err(Stopped.into());
            }
            let lost = self.lost.load(Ordering::Relaxed);
            if lost != said {
                ui.info(if lost { http::LOST } else { http::BACK });
            }
            said = lost;
            if !lost && total > 0 {
                ui.progress(&label, total * done as u64 / all as u64, total);
            }
            Ok(())
        }
    }

    fn read_part(&self, p: &Part, off: u64, n: usize) -> Result<Vec<u8>> {
        let mut last = None;
        for wait in [0].into_iter().chain(http::WAITS_S) {
            self.lost.fetch_or(wait > http::WAITS_S[1], Ordering::Relaxed);
            if wait > 0 {
                http::pause(Duration::from_secs(wait), &|| self.stop.load(Ordering::Relaxed));
                if self.stop.load(Ordering::Relaxed) {
                    break;
                }
                if let Ok(Some(http::Found { at, .. })) = http::resolve(&p.url) {
                    *p.at.write().unwrap() = at;
                }
            }
            let at = p.at.read().unwrap().clone();
            match http::range(&at, off, n) {
                Ok(b) => {
                    self.read.fetch_add(n as u64, Ordering::Relaxed);
                    self.lost.store(false, Ordering::Relaxed);
                    return Ok(b);
                }
                Err(e) => last = Some(e),
            }
        }
        // The signed address is long and useless in a message.
        Err(last.unwrap()).context(NotReached).with_context(|| format!("reading part of {}", p.url))
    }
}

impl RangeRead for Remote {
    fn size(&self) -> u64 {
        self.size
    }

    fn read(&self, off: u64, n: usize) -> Result<Vec<u8>> {
        let end = off + n as u64;
        let mut out = Vec::new();
        for p in self.parts.iter().filter(|p| p.start < end && p.start + p.size > off) {
            let (a, b) = (off.max(p.start), end.min(p.start + p.size));
            let got = self.read_part(p, a - p.start, (b - a) as usize)?;
            if out.is_empty() { out = got } else { out.extend(got) }
        }
        anyhow::ensure!(out.len() == n, "read past the end of the archive");
        Ok(out)
    }
}

/// Aircraft in `bbox` below `max_alt_m` during `spans`.
struct Near<'a> {
    bbox: Bbox,
    max_alt_m: f64,
    spans: &'a [(f64, f64)],
}

/// The archive itself is not as it should be, so trying again would not help but the whole day might.
#[derive(Clone, Copy, Debug, thiserror::Error)]
#[error("the archive is damaged or not as expected")]
struct Unusable;

/// The connection failed, which says nothing about the archive.
#[derive(Clone, Copy, Debug, thiserror::Error)]
#[error("could not download it")]
struct NotReached;

/// Fetch the aircraft in `near`. Returns the bytes downloaded. Fails as `Unusable` if an archive can't be read this way.
fn fetch_area(cache: &Cache, dates: &[String], near: &Near, o: &FetchOptions, ui: &dyn Ui) -> Result<u64> {
    let spans = near.spans;
    let missing: Vec<&String> =
        dates.iter().filter(|d| !Pool::open(cache, d).lacks(near.bbox, spans, d).is_empty()).collect();
    let list = missing.iter().map(|d| d.as_str()).collect::<Vec<_>>().join(" and ");
    if o.offline {
        return Err(NeedsInput(format!(
            "The cache has no ADS-B data for this area on {list} and --offline is set; run without --offline to download it."
        ))
        .into());
    }
    // Good enough to ask with. The exact sizes take hundreds of requests to learn.
    let need: u64 = missing.iter().map(|d| roughly(&Pool::open(cache, d).lacks(near.bbox, spans, d), d)).sum();
    let (used, limit) = (cache.size_bytes(), (o.max_cache_gb * 1e9) as u64);
    if used + need > limit {
        return Err(NeedsInput(format!(
            "Downloading the flights nearby for {list} needs up to {:.1} GB of cache ({:.1} GB in use, limit {:.0} GB); raise --max-cache-gb or free space in {}.",
            gb(need),
            gb(used),
            o.max_cache_gb,
            cache.root.display()
        ))
        .into());
    }
    cache.room(need)?;
    ui.info(&format!("Looking up the adsb.lol archive for {list}..."));
    let plan = missing.into_iter().map(|d| Ok((d, Remote::open(&release(d)?)?))).collect::<Result<Vec<_>>>()?;
    let about = format!("about {:.1} GB, instead of {:.1} GB for everything", gb(need), gb(plan.iter().map(|p| p.1.size).sum()));
    if !o.yes && !ui.confirm(&format!("Download the flights nearby for {list} from adsb.lol: {about}?")) {
        return Err(NeedsInput(format!("Need the flights nearby for {list} from adsb.lol ({about}); rerun with --yes to download them.")).into());
    }
    let _held = hold(cache, true, &|| ui.info("Waiting for another search to finish downloading flights..."))?;
    ensure_typedb(cache, ui)?;
    let mut total = 0;
    for (d, remote) in plan {
        // The other search may have fetched some of it.
        let mut pool = Pool::open(cache, d);
        pool.renew(&remote.version)?;
        let todo = pool.lacks(near.bbox, spans, d);
        if todo.is_empty() {
            continue;
        }
        let layout = match pool.layout(&remote.version) {
            Some(l) => l,
            // On a thread of its own, so that it can be stopped.
            None => parallel(&[()], 1, |()| Layout::read(&remote), &mut remote.told(ui, 0, String::new()))
                .map_err(judged)
                .with_context(|| format!("reading the {d} archive"))?
                .remove(0),
        };
        // What is left once the store, about half the size of the tracks, has grown too.
        let budget = (limit.saturating_sub(cache.size_bytes()) as f64 / 1.5) as u64;
        fetch_pool(cache, d, &remote, (pool, layout), &Near { spans: &todo, ..*near }, budget, ui).map_err(|e| {
            if e.is::<OverBudget>() {
                return NeedsInput(format!(
                    "The flights nearby on {d} are too many for the cache limit of {:.0} GB; raise --max-cache-gb, choose a smaller area, or free space in {}.",
                    o.max_cache_gb,
                    cache.root.display()
                ))
                .into();
            }
            e.context(format!("fetching the flights nearby for {d}"))
        })?;
        total += remote.read.load(Ordering::Relaxed);
    }
    Ok(total)
}

/// `Unusable`, unless it says nothing about the archive: a full disk, or the person asked to stop.
fn judged(e: anyhow::Error) -> anyhow::Error {
    if e.is::<std::io::Error>() || e.is::<Stopped>() { e } else { e.context(Unusable) }
}

/// The parts of `spans` on `date`, overlaps merged.
fn clipped(spans: &[(f64, f64)], date: &str) -> Vec<(f64, f64)> {
    let mut v: Vec<_> = spans.iter().map(|w| clip(*w, date)).filter(|w| w.0 < w.1).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for w in v {
        match out.last_mut() {
            Some(l) if w.0 <= l.1 => l.1 = l.1.max(w.1),
            _ => out.push(w),
        }
    }
    out
}

fn padded(spans: &[(f64, f64)]) -> Vec<(f64, f64)> {
    spans.iter().map(|w| (w.0 - EXTRA_S, w.1 + EXTRA_S)).collect()
}

/// Bytes to download for `spans`, about.
fn roughly(spans: &[(f64, f64)], date: &str) -> u64 {
    HEATMAP_BYTES * heatmap::half_hours(day0(date), &padded(spans)).len() as u64 + TRACES_BYTES
}

fn fetch_pool(cache: &Cache, date: &str, remote: &Remote, (mut pool, mut layout): (Pool, Layout), near: &Near, budget: u64, ui: &dyn Ui) -> Result<()> {
    let Near { bbox: b, max_alt_m, spans } = *near;
    std::fs::create_dir_all(pool.traces()).with_context(|| format!("creating {}", pool.traces().display()))?;
    let looked = padded(spans);
    let half_hours = heatmap::half_hours(day0(date), &looked);
    let heat: Vec<(u64, u64)> = half_hours
        .iter()
        .map(|&i| layout.heatmap(i).with_context(|| format!("the archive has no snapshots for {:02}:{:02} UTC", i / 2, i % 2 * 30)))
        .collect::<Result<_>>()
        .context(Unusable)?;
    let extra = (EXTRA_M / 111_000.0, EXTRA_M / (111_000.0 * b.0.to_radians().cos()));
    let wide = (b.0 - extra.0, b.1 - extra.1, b.2 + extra.0, b.3 + extra.1);
    let bytes: u64 = heat.iter().map(|h| h.1).sum();
    let share = |total: u64, label: String| remote.told(ui, total, label);

    let nearby = |h: &(u64, u64)| -> Result<HashSet<u32>> {
        let mut ids = HashSet::new();
        heatmap::aircraft_in(&remote.read(h.0, h.1 as usize)?, wide, &looked, max_alt_m + EXTRA_ALT_M, &mut ids).context(Unusable)?;
        Ok(ids)
    };
    // Kept, since reading it again is most of what an interrupted download would cost a second time.
    let of = format!("{}{wide:?} {looked:?} {max_alt_m}", remote.version);
    let kept = pool.dir.join("nearby.json");
    let known = std::fs::read(&kept).ok().and_then(|b| serde_json::from_slice::<(String, BTreeSet<u32>)>(&b).ok()).filter(|k| k.0 == of);
    let ids = match known {
        Some((_, ids)) => ids,
        None => {
            // Each is ~18 MB, so a few at a time is plenty.
            let ids: BTreeSet<u32> = parallel(&heat, 4, nearby, &mut share(bytes, format!("flight data, {date}, who flew nearby")))?.into_iter().flatten().collect();
            write_whole(&kept, &serde_json::to_vec(&(&of, &ids))?)?;
            ids
        }
    };
    let wanted: Vec<u32> = ids.iter().copied().collect();
    let new: HashSet<u32> = wanted.par_iter().copied().filter(|&id| !pool.has(id)).collect();
    ui.info(&format!("  {date}: {} aircraft nearby, {} to fetch", ids.len(), new.len()));

    let mut absent = Vec::new();
    if !new.is_empty() {
        if layout.marks.is_empty() {
            layout.add_marks(remote, http::MAX_PARALLEL, &mut share(40_000_000, format!("flight data, {date}, finding their tracks"))).map_err(judged)?;
            layout = pool.keep_layout(&remote.version, layout)?;
        }
        let dir = pool.traces();
        let (day, unusable) = (day0(date), std::sync::Mutex::new(Vec::new()));
        let save = |name: &str, bytes: &[u8]| {
            unusable.lock().unwrap().extend(keep_trace(&dir, day, name, bytes)?);
            Ok(())
        };
        let est = 2_000_000 * new.len() as u64;
        absent = read_traces(remote, &layout, &new, http::MAX_PARALLEL, budget, &save, &mut share(est, format!("flight data, {date}, their tracks")))
            .map_err(judged)?;
        absent.extend(unusable.into_inner().unwrap());
    }
    // Of the ones just asked for: those fetched earlier say nothing about this archive.
    if absent.len() * 10 > new.len().max(10) {
        return Err(anyhow!("{} of the {} aircraft nearby have no usable track in the archive", absent.len(), new.len()).context(Unusable));
    }
    if !absent.is_empty() {
        absent.sort_unstable();
        ui.info(&format!("  no usable track in the archive for {}, so they can't be found", absent.join(", ")));
    }
    if ids.is_empty() && std::fs::read_dir(pool.traces())?.next().is_none() {
        // Nothing flew there: an empty answer, not a store.
        std::fs::create_dir_all(area_root(cache).join("store"))?;
    } else {
        let opts = IngestOptions { typedb_dir: Some(cache.typedb()), day0: Some(day0(date)), ..IngestOptions::default() };
        ingest_day(&pool.traces(), &area_root(cache).join("store"), &opts).with_context(|| format!("processing the {date} flights"))?;
    }
    // What `spans` promises has to be on the disk before it.
    crate::files::sync_all(&pool.traces())?;
    let kept = pool.count();
    pool.spans.extend(spans.iter().map(|w| Span { bbox: b, t0: w.0, t1: w.1, absent: absent.clone(), kept }));
    write_whole(&pool.dir.join("spans.json"), &serde_json::to_vec(&pool.spans)?)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    const B: Bbox = (40.0, -84.0, 41.0, -83.0);

    fn pool(spans: &[(Bbox, f64, f64)]) -> Pool {
        Pool { dir: PathBuf::new(), spans: spans.iter().map(|&(bbox, t0, t1)| Span { bbox, t0, t1, absent: Vec::new(), kept: 0 }).collect() }
    }

    #[test]
    fn a_pool_covers_only_what_was_fetched() {
        let wide = (39.0, -85.0, 42.0, -82.0);
        let p = pool(&[(wide, 200.0, 300.0), (B, 0.0, 210.0), ((40.2, -84.0, 41.0, -83.0), 300.0, 900.0)]);
        assert!(p.covers(B, (10.0, 290.0)));
        assert!(!p.covers(B, (10.0, 310.0)));
        assert!(!p.covers(wide, (100.0, 250.0)));
        assert!(!pool(&[]).covers(B, (0.0, 0.0)));
        assert!(p.covers(B, (50.0, 50.0)) && !p.covers(B, (950.0, 950.0)), "a moment");
    }

    #[test]
    fn a_pool_with_files_missing_is_not_trusted() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = Cache { root: tmp.path().into() };
        let date = "2026-12-20";
        let p = Pool::open(&cache, date);
        let trace = |id: u32| p.traces().join(format!("trace_full_{}.json", crate::adsb::model::format_icao(id)));
        std::fs::create_dir_all(p.traces()).unwrap();
        for id in [1, 2] {
            std::fs::write(trace(id), format!(r#"{{"icao":"{id:06x}","timestamp":1797724800,"trace":[[0,40.5,-83.2,1000]]}}"#)).unwrap();
        }
        let s = Span { bbox: B, t0: 0.0, t1: 1.0, absent: Vec::new(), kept: 2 };
        write_whole(&p.dir.join("spans.json"), &serde_json::to_vec(&[s]).unwrap()).unwrap();
        let known = || Pool::open(&cache, date).spans.len();
        assert_eq!(known(), 0, "the store is gone");
        let day = crate::adsb::manifest::day_dir(&area_root(&cache).join("store"), date);
        std::fs::create_dir_all(&day).unwrap();
        std::fs::write(day.join("manifest.json"), serde_json::to_vec(&crate::adsb::manifest::Manifest::default()).unwrap()).unwrap();
        assert_eq!(known(), 1);
        std::fs::remove_file(trace(1)).unwrap();
        assert_eq!(known(), 0, "a trace is gone");
        assert!(p.has(2) && !p.has(1));
        std::fs::write(trace(2), "{\"icao\":\"000002\",\"timestamp\":1797724800,\"trace\":[[0,40.5,-83.2,1000]]}\n").unwrap();
        assert!(p.has(2));
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(format!(r#"{{"icao":"000002","timestamp":1797724800,"trace":[{}[1,40.5,-83.2,1000]]}}"#, "[0,40.5,-83.2,1000],".repeat(500)).as_bytes()).unwrap();
        let gz = gz.finish().unwrap();
        std::fs::write(trace(2), &gz).unwrap();
        assert!(p.has(2), "gzip, as in the archive");
        for cut in [1, 5, gz.len() / 2] {
            std::fs::write(trace(2), &gz[..gz.len() - cut]).unwrap();
            assert!(!p.has(2), "cut short by {cut}");
        }
        for other in ["xxx", r#"{"icao":"000003","timestamp":1797724800,"trace":[[0,40.5,-83.2,1000]]}"#, r#"{"icao":"000002","timestamp":1797724800,"trace":[]}"#, r#"{"icao":"000002","timestamp":1797724800,"trace":[1,"x"]}"#,
            r#"{"icao":"000002","timestamp":1797724800,"trace":[[null,null,null,null]]}"#, r#"{"icao":"000002","timestamp":1797724800,"trace":[[0,140.5,-83.2,1000]]}"#, r#"{"icao":"000002","timestamp":1797724800,"trace":[[0,40.5,-83.2,null]]}"#,
            r#"{"icao":"000002","timestamp":1797638400,"trace":[[0,40.5,-83.2,1000]]}"#, r#"{"icao":"000002","timestamp":1797724800,"trace":[[0,40.5,-83.2,1e308]]}"#] {
            let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            z.write_all(other.as_bytes()).unwrap();
            std::fs::write(trace(2), z.finish().unwrap()).unwrap();
            assert!(!p.has(2), "good gzip without this aircraft's trace");
        }
        let mut worn = gz.clone();
        worn[gz.len() / 2] ^= 0x10;
        for bad in [&worn[..], b"{}", b"{\"icao\":\"000002\",\"timestamp\":1797724800,\"trace\":[[0,40.5,\0\0\0]]}"] {
            std::fs::write(trace(2), bad).unwrap();
            assert!(!p.has(2), "damaged in the middle, or empty");
        }
        std::fs::write(trace(2), "{\"icao\":").unwrap();
        assert!(!p.has(2), "damaged");
        let l = p.keep_layout("a 1 x", Layout { size: 7, ..Layout::default() }).unwrap();
        assert_eq!((p.layout("a 1 x"), p.layout("a 1 y")), (Some(l), None));
        let mut p = Pool::open(&cache, date);
        p.renew("a 1 x").unwrap();
        assert!(p.dir.is_dir());
        p.renew("a 1 y").unwrap();
        assert!(!p.dir.is_dir());
    }

    #[test]
    fn a_fetched_trace_that_is_of_no_use_is_told_and_not_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let day = day0("2026-12-20");
        let keep = |bytes: &str| keep_trace(tmp.path(), day, "trace_full_000001.json", bytes.as_bytes()).unwrap();
        for bad in ["xx", r#"{"icao":"000002","timestamp":1797724800,"trace":[[0,40.5,-83.2,1000]]}"#, r#"{"icao":"000001","timestamp":1797638400,"trace":[[0,40.5,-83.2,1000]]}"#] {
            assert_eq!(keep(bad).as_deref(), Some("000001"), "{bad}");
        }
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
        assert_eq!(keep(r#"{"icao":"000001","timestamp":1797724800,"trace":[[0,40.5,-83.2,1000]]}"#), None);
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    #[test]
    fn only_a_damaged_archive_calls_for_the_whole_day() {
        let damaged = || Err::<(), _>(anyhow!("no tar header")).context(Unusable).context("reading it").unwrap_err();
        let lost = Err::<(), _>(anyhow!("timed out")).context(NotReached).context(Unusable).unwrap_err();
        assert!(damaged().is::<Unusable>() && !damaged().is::<NotReached>());
        assert!(lost.is::<Unusable>() && lost.is::<NotReached>());
    }

    #[test]
    fn aircraft_without_a_track_are_remembered() {
        let mut p = pool(&[(B, 0.0, 100.0), (B, 200.0, 300.0), ((10.0, -84.0, 11.0, -83.0), 0.0, 300.0)]);
        for (s, id) in p.spans.iter_mut().zip(["a1", "a2", "a3"]) {
            s.absent = vec![id.into()];
        }
        assert_eq!(p.absent(B, (50.0, 90.0)), BTreeSet::from(["a1"]));
        assert_eq!(p.absent(B, (50.0, 250.0)), BTreeSet::from(["a1", "a2"]));
        let old: Vec<Span> = serde_json::from_str(r#"[{"bbox":[40.0,-84.0,41.0,-83.0],"t0":0.0,"t1":1.0}]"#).unwrap();
        assert!(old[0].absent.is_empty());
    }

    #[test]
    fn a_pool_read_back_from_disk_still_covers_its_own_box() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = Cache { root: tmp.path().into() };
        let (date, d) = ("2026-12-20", day0("2026-12-20"));
        let dir = Pool::open(&cache, date).dir;
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..2000 {
            let a = Area { lat: 41.49657 + f64::from(i) * 1e-3 / 7.0, lon: -94.09552 - f64::from(i) / 97.0, radius_km: 10.0, label: String::new() };
            let (b, w) = (bbox(&a, 15_000.0), (d + f64::from(i) / 3.0, d + 9000.0 + f64::from(i) / 7.0));
            write_whole(&dir.join("spans.json"), &serde_json::to_vec(&[Span { bbox: b, t0: w.0, t1: w.1, absent: Vec::new(), kept: 0 }]).unwrap()).unwrap();
            assert!(Pool::open(&cache, date).covers(b, w), "{b:?}");
        }
    }

    #[test]
    fn a_change_to_the_area_store_waits_for_searches_reading_it() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = Cache { root: tmp.path().into() };
        let (told, waited) = std::sync::mpsc::channel();
        let reading = [hold(&cache, false, &|| ()).unwrap(), hold(&cache, false, &|| panic!("readers wait for each other")).unwrap()];
        std::thread::scope(|s| {
            let change = s.spawn(|| hold(&cache, true, &|| told.send(()).unwrap()).unwrap());
            waited.recv_timeout(Duration::from_secs(20)).expect("the change waits");
            assert!(!change.is_finished());
            drop(reading);
            change.join().unwrap();
        });
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_cache_that_cannot_be_written_can_still_be_read() {
        // Not even root can make a folder here.
        let cache = Cache { root: "/sys/dopplerprint".into() };
        assert!(hold(&cache, false, &|| ()).unwrap().is_none());
        assert!(hold(&cache, true, &|| ()).is_err());
    }

    /// The chance check's times are fetched even when an earlier search already covers the recording's own.
    #[test]
    fn a_pool_lacks_the_times_not_fetched_yet() {
        let d = day0("2026-09-08");
        let p = pool(&[(B, d + 1000.0, d + 5000.0)]);
        let spans = [(d + 2000.0, d + 3000.0), (d + 4000.0, d + 6000.0), (d + 5500.0, d + 7000.0), (d - 900.0, d - 100.0)];
        assert_eq!(p.lacks(B, &spans, "2026-09-08"), [(d + 4000.0, d + 7000.0)]);
        assert!(p.lacks(B, &spans[..1], "2026-09-08").is_empty());
    }

    #[test]
    fn spans_are_cut_at_midnight_and_merged() {
        let d = day0("2026-09-08");
        assert_eq!(d, 1_788_825_600.0);
        assert_eq!(clipped(&[(d - 50.0, d + 10.0), (d + 5.0, d + 20.0), (d + 90.0, d + 95.0)], "2026-09-08"), [(d, d + 20.0), (d + 90.0, d + 95.0)]);
        assert!(clipped(&[(d - 50.0, d - 10.0)], "2026-09-08").is_empty());
    }

    #[test]
    fn the_cache_limit_is_checked_before_anything_is_asked_of_the_archive() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = Cache { root: tmp.path().into() };
        let o = FetchOptions { offline: false, yes: true, keep_raw: false, max_cache_gb: 0.2 };
        // No such day, so asking the archive would fail in another way.
        let near = Near { bbox: B, max_alt_m: 9000.0, spans: &[(0.0, 60.0)] };
        let e = fetch_area(&cache, &["1970-01-01".into()], &near, &o, &super::super::ui::QuietUi).unwrap_err();
        assert!(e.downcast_ref::<NeedsInput>().unwrap().0.contains("needs up to 0.3 GB"), "{e:#}");
        assert_eq!(roughly(&[(3600.0, 3660.0), (9000.0, 9060.0)], "1970-01-01"), 4 * HEATMAP_BYTES + TRACES_BYTES);
    }

    #[test]
    fn a_cached_day_is_used_and_an_area_needs_a_place() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = Cache { root: tmp.path().into() };
        let o = FetchOptions { offline: true, yes: false, keep_raw: false, max_cache_gb: 20.0 };
        let t = day0("2026-09-08") + 3600.0;
        let get = |s, near| {
            let w = Wanted { source: s, near, max_alt_m: 9000.0, window: (t, t + 60.0), others: &[] };
            ensure(&cache, &w, &o, &super::super::ui::QuietUi)
        };
        let msg = |r: Result<Flights>| r.err().unwrap().downcast::<NeedsInput>().unwrap().0;
        assert!(msg(get(Source::Area, None)).contains("--near"));
        assert!(msg(get(Source::Auto, Some(B))).contains("this area"));
        assert!(msg(get(Source::Auto, None)).contains("~3.5 GB"));
        let day = crate::adsb::manifest::day_dir(&cache.store(), "2026-09-08");
        std::fs::create_dir_all(&day).unwrap();
        std::fs::write(day.join("manifest.json"), serde_json::to_vec(&crate::adsb::manifest::Manifest::default()).unwrap()).unwrap();
        let f = get(Source::Area, Some(B)).unwrap();
        assert_eq!((f.info.source, f.store.clone()), (Source::Day, cache.store()));
        assert!(f.covers((t - 60.0, t)) && !f.covers((t - 7200.0, t)));
    }

    /// Every trace stored by real downloads is recognised: `DP_CACHE=... cargo test -- --ignored real_traces`.
    #[test]
    #[ignore = "needs a cache with a downloaded area"]
    fn real_traces_are_recognised() {
        let cache = Cache { root: std::env::var_os("DP_CACHE").expect("DP_CACHE").into() };
        let mut n = 0;
        for day in std::fs::read_dir(area_root(&cache).join("raw")).unwrap().flatten() {
            let p = Pool::open(&cache, day.file_name().to_str().unwrap());
            for f in std::fs::read_dir(p.traces()).unwrap().flatten() {
                let name = f.file_name().into_string().unwrap();
                let id = name.strip_prefix("trace_full_").and_then(|s| s.strip_suffix(".json")).and_then(crate::adsb::model::parse_icao);
                assert!(id.is_some_and(|id| p.has(id)), "{name}");
                n += 1;
            }
        }
        assert!(n > 0);
        eprintln!("{n} traces");
    }
}
