//! The contract between the web app and whatever actually locates a recording.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// What the user asked for. `audio` and `out_dir` are server-owned paths inside the job directory.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct LocateRequest {
    pub audio: PathBuf,
    /// Artifacts (result.html, result.geojson, result.json) must be written here.
    pub out_dir: PathBuf,
    /// Recording start as entered: ISO 8601 with an explicit UTC offset, e.g. `2026-05-01T14:03:00-07:00`.
    pub start: Option<String>,
    /// Half-width of the start-time window, seconds.
    pub tolerance_s: Option<f64>,
    /// Place name or `lat, lon`.
    pub near: Option<String>,
    #[serde(default)]
    pub options: LocateOptions,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct LocateOptions {
    pub radius_km: Option<f64>,
    /// Where someone says it was made, to be checked; written as `near`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claim: Option<String>,
    /// What to download when it is missing: "auto", "area" or "day".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flights: Option<String>,
    /// How many days to search, from `start` on; one when not given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub days: Option<u32>,
    /// Disk space the person agreed to use for flight data (GB), when it is more than the app's own limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_gb: Option<f64>,
    /// Search method: "standard" or "geodoppler".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    /// What scores the light and heavy parts: "auto" (processor, NVIDIA card), "cpu", "cuda" (the card for both) or "cuda-light"
    /// (card, processor). Without a usable card the processor does everything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    /// Detection settings and hand-picked passes, in the backend's own format; see `trace`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passes: Option<serde_json::Value>,
    /// The user's own flight logs, searched along with the public flights.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flight_logs: Vec<PathBuf>,
    /// Other recordings made at the same spot, searched together with this one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<Other>,
}

/// Another recording, as its own form describes it.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Other {
    pub audio: PathBuf,
    /// Its file name as uploaded, for messages.
    pub name: String,
    pub start: Option<String>,
    pub tolerance_s: Option<f64>,
    pub settings: Option<serde_json::Value>,
    pub passes: Option<serde_json::Value>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Found,
    NeedsInput,
    Inconclusive,
    Error,
}

impl Status {
    /// Mirrors `dopplerprint locate`'s exit codes.
    pub fn exit_code(self) -> i32 {
        match self {
            Status::Found => 0,
            Status::Error => 1,
            Status::NeedsInput => 2,
            Status::Inconclusive => 3,
        }
    }

    pub fn from_exit_code(code: i32) -> Self {
        match code {
            0 => Status::Found,
            2 => Status::NeedsInput,
            3 => Status::Inconclusive,
            _ => Status::Error,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Progress {
    /// Short machine-ish stage name, e.g. `audio`, `tracks`, `search`.
    pub stage: String,
    /// Overall completion 0..=1 when known.
    pub fraction: Option<f64>,
    /// One human sentence shown under the progress bar.
    pub message: String,
    /// Stage `first` only: the best match so far, which is still being checked and may be withheld in the end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Location>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Location {
    pub lat: f64,
    pub lon: f64,
    /// Radius of the 90% region, metres.
    pub radius_m: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Aircraft {
    /// Callsign, registration or hex — whatever identifies it best.
    pub label: String,
    pub type_code: Option<String>,
    /// Closest approach, seconds into the recording.
    pub t_audio_s: Option<f64>,
    pub jet: bool,
}

/// Display-ready digest of a result; the raw result JSON is kept alongside for download.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Summary {
    pub best: Option<Location>,
    /// Human label such as "high", "medium", "low".
    pub confidence: Option<String>,
    /// Mirror / along-track ambiguity explained in one sentence; `None` when unambiguous.
    pub ambiguity: Option<String>,
    /// Second-best mode (typically the mirror image across the flight path).
    pub alternative: Option<Location>,
    pub aircraft: Vec<Aircraft>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LocateOutcome {
    pub status: Status,
    /// Shown to the user verbatim; must be plain language.
    pub message: String,
    /// Form fields the user should fill for a `NeedsInput` retry: `start`, `near`.
    #[serde(default)]
    pub needs: Vec<String>,
    #[serde(default)]
    pub summary: Summary,
    /// The CLI's result JSON, passed through unchanged.
    pub result: Option<serde_json::Value>,
    pub html: Option<PathBuf>,
    pub geojson: Option<PathBuf>,
    pub json: Option<PathBuf>,
}

impl LocateOutcome {
    pub fn error(message: impl Into<String>) -> Self {
        Self::bare(Status::Error, message)
    }

    pub fn bare(status: Status, message: impl Into<String>) -> Self {
        LocateOutcome {
            status,
            message: message.into(),
            needs: Vec::new(),
            summary: Summary::default(),
            result: None,
            html: None,
            geojson: None,
            json: None,
        }
    }
}

/// One recording of an aircraft whose own path is asked for, and where it was made.
#[derive(Clone, Debug, Deserialize)]
pub struct PlaneMic {
    #[serde(skip)]
    pub audio: PathBuf,
    /// Its file name, for messages.
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    /// With `clocks` "clap", when the clap is heard, in seconds into the recording. With "times", the time of day it started, in seconds.
    pub at_s: f64,
    /// Size of the file.
    pub bytes: u64,
}

/// How a running search talks to the page.
pub struct Link<'a> {
    pub progress: &'a dyn Fn(Progress),
    /// Whether the person asked for this search to stop.
    pub stopped: &'a dyn Fn() -> bool,
}

pub trait LocateBackend: Send + Sync + 'static {
    /// Runs one locate. Called from a single worker thread, one job at a time.
    /// An `Err` is reported to the user as an error outcome with the error's message.
    fn locate(&self, req: LocateRequest, page: &Link<'_>) -> anyhow::Result<LocateOutcome>;

    /// The NVIDIA card that can score searches, by name.
    fn card(&self) -> Option<String> {
        None
    }

    /// How passes are found in a recording, step by step, under `settings` (null for the defaults).
    /// Called from request threads; an `Err` is shown to the user.
    fn trace(&self, _audio: &Path, _settings: &serde_json::Value) -> anyhow::Result<serde_json::Value> {
        anyhow::bail!("This engine can't show how passes are traced.")
    }

    /// When a file's metadata says it was made: `{t, wall, is_start}`, or null. Quick.
    fn saved_time(&self, _audio: &Path) -> serde_json::Value {
        serde_json::Value::Null
    }

    /// Whether a plane that could place the recording is heard: `{duration_s, verdict, passes_s, why}`.
    fn listen(&self, _audio: &Path) -> anyhow::Result<serde_json::Value> {
        anyhow::bail!("This engine can't check a recording first.")
    }

    /// The pass a hand-drawn curve gives: `draw` is `{points: [[s, Hz]], snap}`.
    fn fit(&self, _audio: &Path, _settings: &serde_json::Value, _draw: &serde_json::Value) -> anyhow::Result<serde_json::Value> {
        anyhow::bail!("This engine can't use drawn curves.")
    }

    /// Planes about to pass `near`, on ground `ground_m` above sea level, from `source` (adsb.lol or adsb.fi): `{source, area, planes: [{name, type_code, engine, in_s, distance_m, altitude_m}]}`.
    fn overhead(&self, _near: &str, _ground_m: f64, _source: &str) -> anyhow::Result<serde_json::Value> {
        anyhow::bail!("This engine can't look for planes.")
    }

    /// What a search would take, before it is started: `{days, windows, checkable, download_gb, disk_gb, used_gb, limit_gb,
    /// search_s: [without, with the chance check], device}`. The request has no recording.
    fn estimate(&self, _req: &LocateRequest) -> anyhow::Result<serde_json::Value> {
        anyhow::bail!("This engine can't say what a search would take.")
    }

    /// The path of an aircraft heard at two or three known places, without flight data. `clocks` is "clap" or "times".
    fn plane(&self, _mics: &[PlaneMic], _clocks: &str) -> anyhow::Result<serde_json::Value> {
        anyhow::bail!("This engine can't find a plane from several microphones.")
    }

    /// What a flight log of the user's own holds: `{aircraft, from, to, positions}`, times in UNIX s.
    fn read_log(&self, _path: &Path) -> anyhow::Result<serde_json::Value> {
        anyhow::bail!("This engine can't read flight logs.")
    }
}
