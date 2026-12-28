//! Flights for a search of one or many days: what that costs, and getting them day by day.

use std::collections::BTreeMap;

use anyhow::Result;

use super::cache::{Cache, gb};
use super::days::{Days, Plan};
use super::decoy;
use super::engine::Engine;
use super::fetch::{FetchOptions, NoArchive, dates_between};
use super::flights::{self, Flights, Info, MAX_ALT_M, Need, Wanted};
use super::inputs::{around, claimed, past_start, resolve_area, start_prior, Given};
use super::ui::Ui;
use super::watch::Stopped;
use super::{LocateRequest, NeedsInput};
use crate::adsb::heatmap::Bbox;
use crate::adsb::TrackQuery;
use crate::adsb::manifest::civil_date;
use crate::config::Config;
use crate::search::Backend;
use crate::search::score::ScoreMode;
use crate::track::Track;

/// The flights of all days searched.
pub struct Fleet(Vec<Flights>);

impl Fleet {
    pub fn covers(&self, w: (f64, f64)) -> bool {
        self.0.iter().any(|f| f.covers(w))
    }

    pub fn tracks(&self, q: &TrackQuery, ui: &dyn Ui) -> Result<Vec<Track>> {
        let w = (q.t_start, q.t_end);
        // Whole days and single areas are kept apart; a time can be in either.
        let from = if self.0.len() == 1 { self.0.first() } else { self.0.iter().find(|f| f.covers(w)) };
        from.map_or_else(|| Ok(Vec::new()), |f| f.tracks(q, ui))
    }

    pub fn info(&self) -> Option<Info> {
        Info::sum(self.0.iter().map(|f| f.info.clone()))
    }
}

impl Info {
    fn sum(mut it: impl Iterator<Item = Info>) -> Option<Info> {
        let mut all = it.next()?;
        for i in it {
            all.downloaded += i.downloaded;
            all.no_track += i.no_track;
            all.dates.extend(i.dates);
            all.mixed |= i.source != all.source;
        }
        all.dates.sort();
        all.dates.dedup();
        Some(all)
    }
}

/// The times the chance check would like, cut at midnight so that each day's part can be fetched with that day.
fn others(plan: &Plan) -> Vec<(f64, f64)> {
    let moved = plan.shifts(&|_| true, decoy::REGIONAL_SHIFTS);
    let all = moved.iter().flat_map(|d| (0..plan.windows.len()).map(|i| plan.load(&plan.moved(i, *d))));
    all.flat_map(|w| dates_between(w.0, w.1).into_iter().map(move |d| flights::clip(w, &d))).collect()
}

fn wanted<'a>(req: &LocateRequest, near: Option<Bbox>, window: (f64, f64), others: &'a [(f64, f64)]) -> Wanted<'a> {
    Wanted { source: req.flights, near, max_alt_m: MAX_ALT_M, window, others }
}

/// What still has to be downloaded for `plan`, by date.
fn needs(cache: &Cache, req: &LocateRequest, near: Option<Bbox>, plan: &Plan) -> BTreeMap<String, Need> {
    let others = others(plan);
    let mut all: BTreeMap<String, Need> = BTreeMap::new();
    for (_, b) in plan.blocks() {
        for (date, n) in flights::need(cache, &wanted(req, near, b, &others)) {
            let n = all.remove(&date).map_or(n, |o| o.and(n));
            all.insert(date, n);
        }
    }
    all
}

/// Total download, and the most disk space taken at any time.
fn total(needs: &BTreeMap<String, Need>) -> (u64, u64) {
    let download = needs.values().map(|n| n.download).sum();
    let kept: u64 = needs.values().map(|n| n.kept).sum();
    (download, kept + needs.values().map(|n| n.download).max().unwrap_or(0) * 2)
}

/// Gets the flights for every day of `plan`. Times without any are taken out of it and returned.
pub fn gather(cache: &Cache, req: &LocateRequest, near: Option<Bbox>, plan: &mut Plan, fo: &FetchOptions, ui: &dyn Ui) -> Result<(Fleet, Vec<String>)> {
    if !plan.many() {
        let window = plan.load(&plan.windows[0]);
        // Uncut, because a time that runs into another day is no reason to fetch that day.
        let others: Vec<_> = plan.shifts(&|w| dates_between(w.0, w.1).iter().all(|d| dates_between(window.0, window.1).contains(d)), decoy::REGIONAL_SHIFTS)
            .iter()
            .map(|d| (window.0 + d, window.1 + d))
            .collect();
        return Ok((Fleet(vec![flights::ensure(cache, &wanted(req, near, window, &others), fo, ui)?]), Vec::new()));
    }
    let mut fo = fo.clone();
    let blocks = plan.blocks();
    let needs = needs(cache, req, near, plan);
    if !needs.is_empty() && !fo.offline {
        let (download, disk) = total(&needs);
        let (used, limit) = (cache.size_bytes(), fo.max_cache_gb);
        let what = format!("the flights of {} dates: about {:.0} GB to download, up to {:.0} GB of disk space", needs.len(), gb(download).ceil(), gb(disk).ceil());
        if gb(used + disk) > limit {
            return Err(NeedsInput(format!(
                "This search needs {what}. {:.1} GB are in use and the limit is {limit:.0} GB; raise --max-cache-gb, search fewer days, or free space in {}.",
                gb(used),
                cache.root.display()
            ))
            .into());
        }
        cache.room(disk)?;
        if !fo.yes && !ui.confirm(&format!("Download {what}?")) {
            return Err(NeedsInput(format!("This search needs {what}; rerun with --yes to download them.")).into());
        }
        fo.yes = true;
    }
    let others = others(plan);
    let (mut fleet, mut why) = (Vec::new(), None);
    for (k, (day, window)) in blocks.iter().enumerate() {
        if ui.stopped() {
            return Err(Stopped.into());
        }
        ui.step("download", 0.2 + 0.25 * k as f64 / blocks.len() as f64, &format!("Getting flights, day {} of {}...", k + 1, blocks.len()));
        // The next date may not be published yet: then what lies within one date is still searched.
        let middle = civil_date(0.5 * (window.0 + window.1));
        let part = flights::clip(*window, &middle);
        // Midnight itself already counts as the next date.
        let within = (part.0, if part.1 < window.1 { part.1 - 1.0 } else { part.1 });
        for w in [*window, within] {
            match flights::ensure(cache, &wanted(req, near, w, &others), &fo, ui) {
                Ok(f) => {
                    fleet.push(f);
                    break;
                }
                // Offline, a day that isn't in the cache is as good as one never published.
                Err(e) if e.is::<NoArchive>() || (fo.offline && e.is::<NeedsInput>()) => {
                    ui.info(&format!("Day {}: {e:#}", day + 1));
                    why = why.or(Some(e));
                    if within == *window {
                        break;
                    }
                }
                Err(e) => return Err(e),
            }
        }
    }
    let fleet = Fleet(fleet);
    let skipped = plan.keep(&|w| fleet.covers(w));
    match why {
        Some(e) if plan.windows.is_empty() => Err(e),
        _ => Ok((fleet, skipped)),
    }
}

/// What a search would take, before it is started.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Estimate {
    /// Days searched, without those still to come.
    pub days: usize,
    /// When those begin.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub future_from_utc: Option<String>,
    /// Separate searches, one per stretch of start times, not counting the chance check.
    pub windows: usize,
    /// Whether enough other times are left to tell a match from chance.
    pub checkable: bool,
    pub download_gb: f64,
    pub disk_gb: f64,
    pub used_gb: f64,
    pub limit_gb: f64,
    /// Room left on the disk, where the system says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub free_gb: Option<f64>,
    /// Rough time for the searches (s), from the time one takes on a processor: without and with the chance check.
    pub search_s: (f64, f64),
    /// "cpu" or "cuda (<name>)".
    pub device: String,
}

/// Processor seconds one search took per km², times the root of its width in minutes, for a clip with one pass
/// (docs/research/many_days_2026-12-25.md).
const CPU_S_PER_KM2: f64 = 0.1;
/// Processor seconds of one search of the whole country (docs/research/nationwide_app_2026-11-04.md).
const CPU_S_NATIONWIDE: f64 = 2400.0;
/// Length assumed for a recording that isn't there yet.
const TYPICAL_S: f64 = 120.0;

/// `req.audio` is not read, so the start has to be given.
pub fn estimate(req: &LocateRequest, ui: &dyn Ui) -> Result<Estimate> {
    req.check()?;
    let cache = Cache::resolve(req.cache.as_deref())?;
    let start = past_start(req.start.as_deref().ok_or_else(super::when::missing_start)?)?;
    let prior = start_prior(&Given::User(start), req.start_tolerance.as_deref(), TYPICAL_S)?;
    let plan = super::run::plan(req, &prior, TYPICAL_S)?;
    let area = match (&req.near, claimed(req, &cache, ui)?) {
        (Some(_), _) => Some(resolve_area(req, &cache, ui)?),
        (None, Some(c)) => Some(around(&c.place, req.radius_km)?),
        _ => None,
    };
    let near = area.as_ref().map(|a| flights::bbox(a, super::run::TRACK_REACH_M));
    let (download, disk) = total(&needs(&cache, req, near, &plan));
    let cfg = match &req.config {
        Some(p) => Config::from_toml(&std::fs::read_to_string(p)?)?,
        None => Config::default(),
    };
    let width = plan.windows.first().map_or(0.0, |w| w.hi - w.lo);
    let threads = rayon::current_num_threads() as f64;
    let one = area.map_or(CPU_S_NATIONWIDE, |a| CPU_S_PER_KM2 * (width / 60.0).max(1.0).sqrt() * std::f64::consts::PI * a.radius_km.powi(2)) / threads;
    let backend = req.backend.unwrap_or(cfg.search.backend);
    // Only the standard engine's usual scoring has a GPU version.
    let device = if req.engine == Engine::Standard && cfg.search.score.mode != ScoreMode::PowerLlr { crate::search::device(backend) } else { "cpu".into() };
    if req.engine == Engine::Standard && backend == Backend::Cuda && device == "cpu" {
        return Err(NeedsInput("--backend cuda needs an NVIDIA GPU that can be used, and there is none; use auto or cpu.".into()).into());
    }
    let Days { checkable, future_from_utc, .. } = plan.report();
    let rounds = match () {
        () if !checkable => 0.0,
        () if near.is_none() => decoy::NATIONWIDE as f64,
        // The geodoppler engine, recordings searched together and power scores repeat the whole search each time.
        () if req.engine == Engine::Geodoppler || !req.also.is_empty() || cfg.search.score.mode == ScoreMode::PowerLlr => decoy::REGIONAL as f64,
        () => decoy::REGIONAL as f64 * decoy::QUICK_SHARE,
    };
    let search = one * plan.windows.len() as f64;
    Ok(Estimate {
        days: plan.searched_days(),
        future_from_utc,
        windows: plan.windows.len(),
        checkable,
        download_gb: gb(download),
        disk_gb: gb(disk),
        used_gb: gb(cache.size_bytes()),
        limit_gb: req.max_cache_gb,
        free_gb: cache.free_bytes().map(gb),
        search_s: (search, search * (1.0 + rounds)),
        device,
    })
}

#[cfg(test)]
mod tests {
    use super::super::flights::Source;
    use super::*;

    fn req(days: u32, tolerance: &str, near: Option<&str>, cache: &std::path::Path) -> LocateRequest {
        LocateRequest {
            start: Some("2026-09-01T12:00Z".into()),
            start_tolerance: Some(tolerance.into()),
            days,
            near: near.map(Into::into),
            cache: Some(cache.into()),
            ..LocateRequest::default()
        }
    }

    #[test]
    fn an_estimate_grows_with_the_days_and_says_when_chance_cannot_be_checked() {
        let tmp = tempfile::tempdir().unwrap();
        let get = |days, tol, near| estimate(&req(days, tol, near, tmp.path()), &super::super::QuietUi).unwrap();
        let near = Some("40.42,-83.21");
        let (day, week, month) = (get(1, "10m", near), get(7, "10m", near), get(31, "10m", near));
        assert_eq!((day.windows, week.windows, month.windows), (1, 7, 31));
        assert!(week.download_gb > 6.0 * day.download_gb && month.download_gb > 4.0 * week.download_gb, "{week:?}");
        assert!(week.checkable && week.search_s.1 > 2.0 * week.search_s.0);
        let any = get(7, "12h", near);
        assert!(any.windows == 168 && !any.checkable && any.search_s.0 == any.search_s.1, "{any:?}");
        // The whole country needs whole days.
        assert!((get(7, "10m", None).download_gb - 7.0 * 3.5).abs() < 0.1);
    }

    #[test]
    fn parts_of_one_date_needed_twice_are_added_up() {
        let part = |download| Need { download, kept: 100_000_000 };
        let both = part(300_000_000).and(part(200_000_000));
        assert_eq!((both.download, both.kept), (500_000_000, 100_000_000));
        let day = Need { download: 3_500_000_000, kept: 1_600_000_000 };
        assert_eq!((day.and(day).download, day.and(part(1)).kept), (day.download, day.kept), "never more than the whole archive");
    }

    #[test]
    fn the_device_named_is_the_one_that_scores() {
        let tmp = tempfile::tempdir().unwrap();
        let near = Some("40.42,-83.21");
        let geo = LocateRequest { engine: Engine::Geodoppler, ..req(1, "10m", near, tmp.path()) };
        assert_eq!(estimate(&geo, &super::super::QuietUi).unwrap().device, "cpu");
        if crate::search::device(Backend::Cuda) == "cpu" {
            let gpu = LocateRequest { backend: Some(Backend::Cuda), ..req(1, "10m", near, tmp.path()) };
            assert!(estimate(&gpu, &super::super::QuietUi).unwrap_err().is::<NeedsInput>());
        }
    }

    #[test]
    fn whole_days_and_areas_together_are_called_mixed() {
        let info = |source| Info { provider: "adsb.lol", source, mixed: false, dates: Vec::new(), downloaded: 1, no_track: 0 };
        let all = |s: &[Source]| Info::sum(s.iter().map(|s| info(*s))).unwrap();
        assert!(all(&[Source::Area, Source::Day]).mixed && all(&[Source::Day, Source::Area]).mixed);
        assert!(!all(&[Source::Area, Source::Area]).mixed);
        assert_eq!(Info::sum(std::iter::empty()), None);
    }

    #[test]
    fn a_search_too_big_for_the_cache_is_refused_before_it_starts() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = Cache { root: tmp.path().into() };
        let r = req(31, "10m", None, tmp.path());
        let prior = start_prior(&Given::User(past_start(r.start.as_deref().unwrap()).unwrap()), r.start_tolerance.as_deref(), 120.0).unwrap();
        let mut plan = super::super::run::plan(&r, &prior, 120.0).unwrap();
        let fo = FetchOptions { offline: false, yes: true, keep_raw: false, max_cache_gb: 20.0 };
        let e = gather(&cache, &r, None, &mut plan, &fo, &super::super::QuietUi).err().unwrap();
        assert!(e.downcast_ref::<NeedsInput>().unwrap().0.contains("the limit is 20 GB"), "{e:#}");
    }
}
