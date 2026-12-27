//! On-disk job directory: `<jobs>/<id>/{job.json, audio.<ext>, results/}`. Disk is the source of truth.

use crate::backend::{LocateOutcome, Progress};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// What a job.json that can't be read is renamed to.
const DAMAGED: &str = "job.json.damaged";

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct JobForm {
    pub start: Option<String>,
    pub tolerance_s: Option<f64>,
    pub near: Option<String>,
    pub radius_km: Option<f64>,
    /// A place to check the recording against; see `LocateOptions::claim`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claim: Option<String>,
    /// "auto", "area" or "day"; see `LocateOptions::flights`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flights: Option<String>,
    /// See `LocateOptions::days` and `LocateOptions::max_gb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub days: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_gb: Option<f64>,
    /// "standard" or "geodoppler"; see `LocateOptions::engine`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    /// See `LocateOptions::device`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    /// Changed detection settings and hand-picked passes, passed to the backend as they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passes: Option<serde_json::Value>,
    /// Flight logs from `POST /api/logs`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub logs: Vec<Log>,
    /// Other recordings from the same spot to search together with this one. Their own forms say when they were made.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<Also>,
}

/// Another recording, with its name kept in case it is deleted later.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Also {
    pub id: String,
    #[serde(default)]
    pub name: String,
}

/// A flight log of the user's own. Several searches can use one.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Log {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Queued,
    Running,
    Done,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub created: u64,
    pub updated: u64,
    /// Sanitised original name, display only.
    pub file_name: String,
    /// File name of the stored audio inside the job dir.
    pub audio: String,
    pub bytes: u64,
    /// The job this recording was first uploaded as, and how many searches it has had, this one included.
    /// Retrying until something passes weakens the chance check, so the page says how often it was tried.
    #[serde(default)]
    pub source: String,
    #[serde(default = "first")]
    pub attempt: u32,
    pub form: JobForm,
    pub state: State,
    #[serde(default)]
    pub events: Vec<Progress>,
    /// Artifact paths are relative to the job dir.
    pub outcome: Option<LocateOutcome>,
}

fn first() -> u32 {
    1
}

pub struct Store {
    root: PathBuf,
    /// Jobs whose newest state couldn't be written, mostly because the disk is full. Shown from here until it can be.
    unsaved: Mutex<HashMap<String, Job>>,
    /// Held while a search gets its number among those of one recording.
    numbering: Mutex<()>,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Ids are `<12 hex unix ms>-<6 hex random>`: sortable by creation and free of path syntax.
pub fn valid_id(id: &str) -> bool {
    id.len() == 19
        && id.bytes().enumerate().all(|(i, b)| if i == 12 { b == b'-' } else { b.is_ascii_digit() || (b'a'..=b'f').contains(&b) })
}

fn new_id() -> String {
    let t = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(t.as_nanos());
    format!("{:012x}-{:06x}", t.as_millis() as u64 & 0xffff_ffff_ffff, h.finish() & 0xff_ffff)
}

impl Store {
    pub fn open(root: &Path) -> Result<Store> {
        std::fs::create_dir_all(root).with_context(|| format!("creating jobs dir {}", root.display()))?;
        Ok(Store { root: root.to_path_buf(), unsaved: Mutex::default(), numbering: Mutex::default() })
    }

    pub fn numbering(&self) -> std::sync::MutexGuard<'_, ()> {
        self.numbering.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Callers must have checked `valid_id`.
    pub fn dir(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    /// Reserves a fresh, empty job directory.
    pub fn reserve(&self) -> Result<(String, PathBuf)> {
        loop {
            let id = new_id();
            let dir = self.dir(&id);
            match std::fs::create_dir(&dir) {
                Ok(()) => return Ok((id, dir)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e).context("creating job dir"),
            }
        }
    }

    pub fn discard(&self, id: &str) {
        if valid_id(id) {
            self.unsaved().remove(id);
            let _ = std::fs::remove_dir_all(self.dir(id));
        }
    }

    /// A folder for a recording that is only looked at. The caller removes it; `drop_looks` one that a crash left.
    pub fn reserve_look(&self) -> Result<PathBuf> {
        let dir = self.root.join("looks").join(new_id());
        std::fs::create_dir_all(&dir).context("creating a folder for the recording")?;
        Ok(dir)
    }

    /// Deletes the recordings that were being looked at. For the start, when nobody looks at one.
    pub fn drop_looks(&self) {
        let _ = std::fs::remove_dir_all(self.root.join("looks"));
    }

    /// Where a log is kept: apart from the recordings, under its own name, since that may be all that names the aircraft.
    pub fn log(&self, l: &Log) -> Option<PathBuf> {
        (valid_id(&l.id) && l.name == crate::upload::display_name(&l.name)).then(|| self.root.join("logs").join(&l.id).join(&l.name))
    }

    pub fn reserve_log(&self, name: String) -> Result<(Log, PathBuf)> {
        let l = Log { id: new_id(), name };
        let path = self.log(&l).context("naming the log")?;
        std::fs::create_dir_all(path.parent().context("naming the log")?).context("creating the log's folder")?;
        Ok((l, path))
    }

    /// Deletes those of `logs` that no recording uses any more.
    pub fn drop_logs(&self, logs: &[Log]) {
        if logs.is_empty() {
            return;
        }
        let used: Vec<String> = self.list(usize::MAX).into_iter().flat_map(|j| j.form.logs).map(|l| l.id).collect();
        for l in logs.iter().filter(|l| valid_id(&l.id) && !used.contains(&l.id)) {
            let _ = std::fs::remove_dir_all(self.root.join("logs").join(&l.id));
        }
    }

    /// Deletes logs that no recording uses and that are older than `age_s`, so that one just chosen stays.
    pub fn drop_unused_logs(&self, age_s: u64) {
        let used: Vec<String> = self.list(usize::MAX).into_iter().flat_map(|j| j.form.logs).map(|l| l.id).collect();
        for e in std::fs::read_dir(self.root.join("logs")).into_iter().flatten().flatten() {
            let Ok(id) = e.file_name().into_string() else { continue };
            // Ids begin with the time they were made, in ms.
            let made = id.get(..12).and_then(|t| u64::from_str_radix(t, 16).ok()).unwrap_or(0) / 1000;
            if valid_id(&id) && !used.contains(&id) && made + age_s <= now() {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }

    fn unsaved(&self) -> std::sync::MutexGuard<'_, HashMap<String, Job>> {
        self.unsaved.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Saves `job`, or remembers it as long as this runs when it can't be saved, so that a search always ends for the
    /// page that waits for it.
    pub fn keep(&self, job: &Job) {
        match self.save(job) {
            Ok(()) => {
                self.unsaved().remove(&job.id);
            }
            Err(e) => {
                // Said once. `eprintln!` would panic when that goes to a file on the same full disk, as in the Mac app.
                if self.unsaved().insert(job.id.clone(), job.clone()).is_none() {
                    let _ = writeln!(std::io::stderr(), "job {}: not saved: {e:#}", job.id);
                }
            }
        }
    }

    pub fn save(&self, job: &Job) -> Result<()> {
        let dir = self.dir(&job.id);
        let tmp = dir.join("job.json.tmp");
        let bytes = serde_json::to_vec_pretty(job)?;
        // Written out before it takes the old one's place: after a power cut there must be one or the other.
        let written = std::fs::File::create(&tmp).and_then(|mut f| f.write_all(&bytes).and_then(|()| f.sync_all()));
        written.inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })?;
        // On Windows a virus scanner may hold a new file for a moment. That mustn't cost a finished search.
        for wait in [10, 100, 500, 1500] {
            match std::fs::rename(&tmp, dir.join("job.json")) {
                Err(e) if cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32)) => std::thread::sleep(std::time::Duration::from_millis(wait)),
                r => return Ok(r?),
            }
        }
        Ok(std::fs::rename(&tmp, dir.join("job.json"))?)
    }

    pub fn load(&self, id: &str) -> Option<Job> {
        if !valid_id(id) {
            return None;
        }
        if let Some(job) = self.unsaved().get(id) {
            return Some(job.clone());
        }
        let bytes = std::fs::read(self.dir(id).join("job.json")).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    fn ids(&self) -> Vec<String> {
        let names = std::fs::read_dir(&self.root).into_iter().flatten().flatten();
        names.filter_map(|e| e.file_name().into_string().ok()).filter(|n| valid_id(n)).collect()
    }

    pub fn count(&self) -> usize {
        self.ids().len()
    }

    /// Newest first.
    pub fn list(&self, limit: usize) -> Vec<Job> {
        self.list_before(None, limit)
    }

    /// Newest first, starting after the recording `before`. Ids sort by when they were made, so a recording added or
    /// deleted meanwhile neither repeats nor hides another.
    pub fn list_before(&self, before: Option<&str>, limit: usize) -> Vec<Job> {
        let mut ids = self.ids();
        ids.retain(|id| before.is_none_or(|b| id.as_str() < b));
        ids.sort_unstable_by(|a, b| b.cmp(a));
        ids.iter().filter_map(|id| self.load(id)).take(limit).collect()
    }

    /// The recording in a folder whose job.json is damaged, under what is still known of it; `None` when it has no sound.
    fn salvage(&self, id: &str) -> std::io::Result<Option<Job>> {
        let dir = self.dir(id);
        let mut found = None;
        for e in std::fs::read_dir(&dir)? {
            let e = e?;
            if let Some(name) = e.file_name().into_string().ok().filter(|n| n.starts_with("audio.")) {
                found = Some((name, e.metadata()?.len()));
            }
        }
        let Some((audio, bytes)) = found else { return Ok(None) };
        // Gone already when the last start saved the sound but had no room to write the new job.json.
        if dir.join("job.json").exists() {
            std::fs::rename(dir.join("job.json"), dir.join(DAMAGED))?;
        }
        let made = id.get(..12).and_then(|t| u64::from_str_radix(t, 16).ok()).unwrap_or(0) / 1000;
        Ok(Some(Job {
            id: id.into(),
            source: id.into(),
            attempt: 1,
            created: made,
            updated: now(),
            file_name: audio.clone(),
            audio,
            bytes,
            form: JobForm::default(),
            state: State::Done,
            events: Vec::new(),
            outcome: Some(LocateOutcome::error(
                "The details of this recording were damaged, perhaps because the computer lost power. The sound is still here: fill in the start time and place again to search.",
            )),
        }))
    }

    /// After a restart: returns queued ids oldest first, fails jobs that were mid-run, and clears up what an upload that
    /// was cut short left behind.
    pub fn recover(&self) -> Vec<String> {
        for id in self.ids() {
            let damaged = match std::fs::read(self.dir(&id).join("job.json")) {
                Ok(b) => serde_json::from_slice::<Job>(&b).is_err(),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    if !self.dir(&id).join(DAMAGED).exists() {
                        self.discard(&id);
                        continue;
                    }
                    true
                }
                // Another program may hold it for now, which says nothing about what is in it.
                Err(_) => false,
            };
            if damaged {
                match self.salvage(&id) {
                    Ok(Some(job)) => self.keep(&job),
                    Ok(None) => self.discard(&id),
                    Err(_) => {}
                }
            }
        }
        let mut queued = Vec::new();
        for mut job in self.list(usize::MAX).into_iter().rev() {
            match job.state {
                State::Queued => queued.push(job.id),
                State::Running => {
                    job.state = State::Done;
                    job.updated = now();
                    job.outcome = Some(LocateOutcome::error(
                        "The app was closed while this recording was being analysed. Use \"Run again\" to restart it.",
                    ));
                    self.keep(&job);
                }
                State::Done => {}
            }
        }
        queued
    }

    /// Absolute path of a named artifact (`html`, `geojson`, `json`, `gpkg`, `spectrogram`) of a finished job, if it stays
    /// inside the job dir.
    pub fn artifact(&self, job: &Job, kind: &str) -> Option<PathBuf> {
        let o = job.outcome.as_ref()?;
        let rel = match kind {
            "html" => o.html.as_ref(),
            "geojson" => o.geojson.as_ref(),
            "json" => o.json.as_ref(),
            _ => None,
        };
        let sibling;
        // A possible match has its own values and map in a folder beside the result: `possible-<rank>.json` or `.geojson`.
        if let Some((rank, ext)) = kind.strip_prefix("possible-").and_then(|k| k.split_once('.')) {
            let rank: u8 = rank.parse().ok()?;
            let name = ["json", "geojson"].contains(&ext).then(|| format!("possible-{rank}/result.{ext}"))?;
            return self.inside(job, &o.json.as_ref()?.with_file_name(name));
        }
        let rel = match (rel, kind) {
            (Some(r), _) => r,
            // The pipeline writes these next to result.geojson.
            (None, "gpkg") => { sibling = o.geojson.as_ref()?.with_file_name("result.gpkg"); &sibling }
            (None, "spectrogram") => { sibling = o.geojson.as_ref()?.with_file_name("spectrogram.json"); &sibling }
            _ => return None,
        };
        self.inside(job, rel)
    }

    /// `rel` in the job's folder, if it exists and stays in there.
    fn inside(&self, job: &Job, rel: &Path) -> Option<PathBuf> {
        let dir = self.dir(&job.id).canonicalize().ok()?;
        let path = dir.join(rel).canonicalize().ok()?;
        path.starts_with(&dir).then_some(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logs_no_recording_uses_are_dropped_after_a_while() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::open(tmp.path()).unwrap();
        let (l, path) = store.reserve_log("N1 track.kml".into()).unwrap();
        std::fs::write(&path, "x").unwrap();
        assert_eq!(store.log(&l), Some(path.clone()));
        for (id, name) in [("../../../../etc-000000", "a"), (l.id.as_str(), "../a"), (l.id.as_str(), "")] {
            assert_eq!(store.log(&Log { id: id.into(), name: name.into() }), None, "{id} {name}");
        }
        store.drop_unused_logs(3600);
        assert!(path.is_file());
        store.drop_unused_logs(0);
        assert!(!path.exists());
    }
}
