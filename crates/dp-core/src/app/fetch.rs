//! Make sure the cache holds the ADS-B days a search needs: adsb.lol `globe_history_YYYY` release parts are
//! downloaded (after asking), ingested with `adsb::ingest_day`, and the raw parts deleted.

use std::io::Read;
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};

use super::NeedsInput;
use super::cache::{Cache, gb};
use super::http::{self, Fetched};
use super::ui::Ui;
use super::watch::Stopped;
use crate::adsb::{BadArchive, IngestOptions, ingest_day};

/// docs/DATA.md: a ~3.5 GB day becomes a ~1.5 GB store.
const STORE_PER_RAW: f64 = 0.45;
const TAR_END: u64 = 1024;
const TYPES_URL: &str = "https://raw.githubusercontent.com/wiedehopf/tar1090-db/master/db/icao_aircraft_types.js";
const REGISTRY_URL: &str = "https://raw.githubusercontent.com/wiedehopf/tar1090-db/csv/aircraft.csv.gz";

#[derive(Clone, Debug)]
pub struct FetchOptions {
    pub offline: bool,
    pub yes: bool,
    pub keep_raw: bool,
    pub max_cache_gb: f64,
}

#[derive(Clone, Debug)]
pub(super) struct Asset {
    pub name: String,
    pub size: u64,
    pub url: String,
}

#[derive(Clone, Debug)]
pub(super) struct Day {
    pub date: String,
    pub tag: String,
    pub parts: Vec<Asset>,
}

impl Day {
    fn bytes(&self) -> u64 {
        self.parts.iter().map(|a| a.size).sum()
    }
}

/// adsb.lol collects with two separate servers; `staging` stands in on days `prod` was not published.
const SERVERS: [&str; 2] = ["prod", "staging"];

/// adsb.lol published nothing usable for a day, so no other try will help for now.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct NoArchive(String);

/// adsb.lol release tag for a UTC date (`YYYY-MM-DD`).
pub fn release_tag(date: &str, server: &str) -> String {
    format!("v{}-planes-readsb-{server}-0", date.replace('-', "."))
}

/// The archive of `date`, from the first server that has it.
pub(super) fn release(date: &str) -> Result<Day> {
    let of = |server: &str| -> Result<Option<Day>> {
        let tag = release_tag(date, server);
        let parts = parts_by_name(date, &tag)?;
        if !parts.is_empty() && whole(&parts)? {
            return Ok(Some(Day { date: date.into(), tag, parts }));
        }
        // Other names, or a part among them that wasn't found.
        let day = listed(date, tag).or_else(|e| if parts.is_empty() { not_there(date, e) } else { Err(e) });
        match day? {
            Some(d) if !whole(&d.parts)? => Err(NoArchive(format!("the adsb.lol archive {} is not complete", d.tag)).into()),
            d => Ok(d),
        }
    };
    first_good(&SERVERS, of)?.ok_or_else(|| NoArchive(format!("adsb.lol has no archive for {date} (yet); days are published a day or two later")).into())
}

/// GitHub limits how often its list is asked for. With none of the usual files there, the day is most likely not out yet.
fn not_there(date: &str, e: anyhow::Error) -> Result<Option<Day>> {
    if !e.is::<http::Refused>() {
        return Err(e);
    }
    Err(e.context(NoArchive(format!("adsb.lol seems to have no archive for {date} yet (days are published a day or two later), and GitHub wouldn't confirm it"))))
}

/// What the first of `from` to have something has. A failure counts only when none has.
fn first_good<T>(from: &[&str], of: impl Fn(&str) -> Result<Option<T>>) -> Result<Option<T>> {
    let mut failed = None;
    for s in from {
        match of(s) {
            Ok(Some(d)) => return Ok(Some(d)),
            Ok(None) => {}
            Err(e) => failed = failed.or(Some(e)),
        }
    }
    failed.map_or(Ok(None), Err)
}

/// Whether `parts` are all there are: a tar ends in two empty blocks, and one cut into parts only does so at the end.
fn whole(parts: &[Asset]) -> Result<bool> {
    let Some(last) = parts.last().filter(|p| p.size >= TAR_END) else { return Ok(false) };
    let end = http::range(&last.url, last.size - TAR_END, TAR_END as usize).with_context(|| format!("reading the end of {}", last.name))?;
    Ok(end.iter().all(|&b| b == 0))
}

/// The archive under its usual names: parts, or one file for most days before 2026. Needs no GitHub API call, which are limited to 60 an hour per network.
fn parts_by_name(date: &str, tag: &str) -> Result<Vec<Asset>> {
    by_name(date, tag, |url| Ok(http::resolve(url)?.map(|f| f.size)))
}

fn by_name(date: &str, tag: &str, size_of: impl Fn(&str) -> Result<Option<u64>>) -> Result<Vec<Asset>> {
    let find = |end: &str| -> Result<Option<Asset>> {
        let name = format!("{tag}.tar{end}");
        let url = format!("https://github.com/adsblol/globe_history_{}/releases/download/{tag}/{name}", &date[..4]);
        Ok(size_of(&url)?.map(|size| Asset { name, size, url }))
    };
    let mut parts = Vec::new();
    for c in 'a'..='z' {
        let Some(part) = find(&format!(".a{c}"))? else { break };
        parts.push(part);
    }
    if parts.is_empty() {
        parts.extend(find("")?);
    }
    Ok(parts)
}

/// The release as GitHub lists it, for parts with other names.
fn listed(date: &str, tag: String) -> Result<Option<Day>> {
    let url = format!("https://api.github.com/repos/adsblol/globe_history_{}/releases/tags/{tag}", &date[..4]);
    let v = match http::get_json(&url, &[]).context("asking GitHub for the adsb.lol release")? {
        Fetched::Json(v) => v,
        Fetched::NotFound => return Ok(None),
    };
    let parts = usable(&v);
    if parts.is_empty() || parts.iter().any(|p| p.size == 0 || !p.url.starts_with("https://github.com/")) {
        bail!("the adsb.lol release {tag} doesn't list a usable .tar");
    }
    Ok(Some(Day { date: date.into(), tag, parts }))
}

/// The parts of the archive among a release's files, in order, or the one file that holds all of it.
fn usable(release: &serde_json::Value) -> Vec<Asset> {
    let all: Vec<Asset> = release["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let name = a["name"].as_str()?.to_string();
            let safe = !name.contains(['/', '\\']) && !name.starts_with('.');
            safe.then(|| Asset { size: a["size"].as_u64().unwrap_or(0), url: a["browser_download_url"].as_str().unwrap_or("").into(), name })
        })
        .collect();
    let (mut parts, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(|a| a.name.rsplit_once(".tar.a").is_some_and(|(_, s)| s.len() == 1));
    parts.sort_by(|a, b| a.name.cmp(&b.name));
    if parts.is_empty() { rest.into_iter().find(|a| a.name.ends_with(".tar")).into_iter().collect() } else { parts }
}

/// Download and ingest every date in `dates` that the cache doesn't hold yet. Returns the bytes downloaded.
pub fn ensure_days(cache: &Cache, dates: &[String], o: &FetchOptions, ui: &dyn Ui) -> Result<u64> {
    let missing: Vec<&String> = dates.iter().filter(|d| !cache.has_day(d)).collect();
    if missing.is_empty() {
        return Ok(0);
    }
    let list = missing.iter().map(|d| d.as_str()).collect::<Vec<_>>().join(" and ");
    if o.offline {
        return Err(NeedsInput(format!(
            "The cache has no ADS-B data for {list} and --offline is set; run without --offline to download it (~3.5 GB per day)."
        ))
        .into());
    }
    ui.info(&format!("Looking up adsb.lol archives for {list}..."));
    let days: Vec<Day> = missing.iter().map(|d| release(d)).collect::<Result<_>>()?;
    let total: u64 = days.iter().map(Day::bytes).sum();
    let (used, limit) = (cache.size_bytes(), (o.max_cache_gb * 1e9) as u64);
    let need = used + total + (total as f64 * STORE_PER_RAW) as u64;
    if need > limit {
        return Err(NeedsInput(format!(
            "Downloading ADS-B for {list} needs {:.1} GB of cache ({:.1} GB in use, limit {:.0} GB); raise --max-cache-gb or free space in {}.",
            gb(need),
            gb(used),
            o.max_cache_gb,
            cache.root.display()
        ))
        .into());
    }
    let raw = days.iter().map(Day::bytes).max().unwrap_or(0);
    cache.room((total as f64 * STORE_PER_RAW) as u64 + raw)?;
    let question = format!(
        "Download ADS-B for {list} from adsb.lol: {:.2} GB now, ~{:.1} GB kept in {} after processing?",
        gb(total),
        gb((total as f64 * STORE_PER_RAW) as u64),
        cache.root.display()
    );
    if !o.yes && !ui.confirm(&question) {
        return Err(NeedsInput(format!(
            "Need ADS-B data for {list} ({:.2} GB download); rerun with --yes to download it.",
            gb(total)
        ))
        .into());
    }
    ensure_typedb(cache, ui)?;
    for d in &days {
        fetch_day(cache, d, o.keep_raw, ui)?;
    }
    Ok(total)
}

fn go_on(ui: &dyn Ui) -> Result<()> {
    if ui.stopped() { Err(Stopped.into()) } else { Ok(()) }
}

/// Notices that a download doesn't get on, which it is told of again and again while a lost connection is waited for.
#[derive(Default)]
struct Waits {
    at: Option<(u64, Instant)>,
    said: bool,
}

/// Shorter breaks aren't worth a word.
const BREAK: Duration = Duration::from_secs(4);

impl Waits {
    fn seen(&mut self, done: u64, ui: &dyn Ui) {
        let (at, since) = *self.at.get_or_insert((done, Instant::now()));
        let lost = done == at && since.elapsed() >= BREAK;
        if done != at {
            self.at = Some((done, Instant::now()));
        }
        if lost != self.said && (lost || done != at) {
            ui.info(if lost { http::LOST } else { http::BACK });
            self.said = lost;
        }
    }
}

fn fetch_day(cache: &Cache, d: &Day, keep_raw: bool, ui: &dyn Ui) -> Result<()> {
    let dir = cache.raw().join(&d.tag);
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let n = d.parts.len();
    for (i, a) in d.parts.iter().enumerate() {
        let label = format!("flight data, {} part {}/{n}", d.date, i + 1);
        let mut waits = Waits::default();
        http::download(&a.url, &dir.join(&a.name), Some(a.size), &mut |done, total| {
            waits.seen(done, ui);
            ui.progress(&label, done, total);
            go_on(ui)
        })?;
    }
    ui.info(&format!("Processing {} into the track store (about a minute, ~2.5 GB RAM)...", d.date));
    let opts = IngestOptions { typedb_dir: Some(cache.typedb()), ..IngestOptions::default() };
    let mf = ingest_day(&dir.join(&d.parts[0].name), &cache.store(), &opts)
        .inspect_err(|e| {
            // It would be damaged the next time as well. Any other failure leaves a good archive.
            if e.is::<BadArchive>() {
                let _ = crate::files::remove_dir_all(&dir);
            }
        })
        .with_context(|| format!("processing the {} archive", d.date))?;
    ui.info(&format!("  {}: {} aircraft, {} tracks", mf.date, mf.aircraft, mf.tracks));
    if mf.date != d.date {
        bail!("the {} archive holds {} traces, not {}", d.tag, mf.date, d.date);
    }
    if !keep_raw {
        crate::files::remove_dir_all(&dir).with_context(|| format!("removing {}", dir.display()))?;
    }
    Ok(())
}

/// Whether `path` starts like the JSON or gzip file it should be, and not like a web page.
fn is_table(path: &Path) -> bool {
    let mut head = [0; 2];
    let read = std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut head));
    read.is_ok() && (head == [0x1f, 0x8b] || head[0] == b'{')
}

/// tar1090-db type table and registry (~8 MB), fetched once.
pub fn ensure_typedb(cache: &Cache, ui: &dyn Ui) -> Result<()> {
    let dir = cache.typedb();
    std::fs::create_dir_all(&dir)?;
    for (url, name) in [(TYPES_URL, "icao_aircraft_types.js"), (REGISTRY_URL, "aircraft.csv.gz")] {
        if !is_table(&dir.join(name)) {
            ui.info(&format!("Fetching aircraft type table {name} (tar1090-db)..."));
            let _ = std::fs::remove_file(dir.join(name));
            let mut waits = Waits::default();
            http::download(url, &dir.join(name), None, &mut |done, _| {
                waits.seen(done, ui);
                go_on(ui)
            })?;
            ensure!(is_table(&dir.join(name)), "{url} sent something else than the aircraft table; a network that asks to sign in does that");
        }
    }
    Ok(())
}

/// UTC dates (`YYYY-MM-DD`) touched by `[t0, t1]` (UNIX s).
pub fn dates_between(t0: f64, t1: f64) -> Vec<String> {
    let (d0, d1) = ((t0 / 86_400.0).floor() as i64, (t1 / 86_400.0).floor() as i64);
    (d0..=d1).map(|d| crate::adsb::manifest::civil_date(d as f64 * 86_400.0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_and_dates() {
        assert_eq!(release_tag("2026-05-14", "prod"), "v2026.05.14-planes-readsb-prod-0");
        let t = 1_778_778_120.0;
        assert_eq!(dates_between(t - 900.0, t + 3600.0), ["2026-05-14"]);
        assert_eq!(dates_between(t, t + 86_400.0), ["2026-05-14", "2026-05-15"]);
    }

    #[test]
    fn a_day_in_one_file_is_found() {
        // BUG-20261227-10: most days before 2026 aren't cut into parts.
        let tag = release_tag("2024-04-09", "prod");
        let names = |there: &[&str]| -> Vec<String> {
            let find = |url: &str| Ok(there.iter().any(|t| url.ends_with(&format!("globe_history_2024/releases/download/{tag}/{tag}{t}"))).then_some(9));
            by_name("2024-04-09", &tag, find).unwrap().into_iter().map(|a| a.name.replace(&tag, "")).collect()
        };
        assert_eq!(names(&[".tar"]), [".tar"]);
        assert_eq!(names(&[".tar.aa", ".tar.ab", ".tar"]), [".tar.aa", ".tar.ab"]);
        assert!(names(&[]).is_empty());
        let listed = |all: &[&str]| -> Vec<String> {
            let assets: Vec<_> = all.iter().map(|n| serde_json::json!({ "name": n, "size": 9, "browser_download_url": "https://github.com/x" })).collect();
            usable(&serde_json::json!({ "assets": assets })).into_iter().map(|a| a.name).collect()
        };
        assert_eq!(listed(&["notes.txt", "day.tar"]), ["day.tar"]);
        assert_eq!(listed(&["d.tar.ab", "d.tar", "d.tar.aa"]), ["d.tar.aa", "d.tar.ab"]);
        assert!(listed(&["notes.txt", "../x.tar"]).is_empty());
    }

    #[test]
    fn a_refusal_by_github_is_explained() {
        let e = Err::<(), _>(http::Refused(403)).context("GET x").unwrap_err();
        let said = format!("{:#}", not_there("2026-12-24", e).unwrap_err());
        assert!(said.contains("no archive for 2026-12-24 yet") && said.contains("try again in an hour"), "{said}");
        assert_eq!(not_there("2026-12-24", anyhow::anyhow!("no route")).unwrap_err().to_string(), "no route");
    }

    #[test]
    fn a_broken_server_is_passed_over_and_reported_only_when_no_other_has_the_day() {
        let of = |s: &str| match s {
            "broken" => bail!("not complete"),
            "none" => Ok(None),
            s => Ok(Some(s.to_string())),
        };
        assert_eq!(first_good(&["broken", "good"], of).unwrap().as_deref(), Some("good"));
        assert!(first_good(&["none"], of).unwrap().is_none());
        assert_eq!(first_good(&["broken", "none"], of).unwrap_err().to_string(), "not complete");
    }

    #[test]
    fn offline_miss_needs_input() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache { root: dir.path().into() };
        let o = FetchOptions { offline: true, yes: false, keep_raw: false, max_cache_gb: 20.0 };
        let e = ensure_days(&cache, &["2026-05-14".into()], &o, &super::super::ui::QuietUi).unwrap_err();
        let msg = &e.downcast_ref::<NeedsInput>().unwrap().0;
        assert!(msg.contains("2026-05-14") && msg.contains("--offline"), "{msg}");
    }
}
