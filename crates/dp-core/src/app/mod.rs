//! `dopplerprint locate`: one call from an audio file to a location, a short report and result files.
//! The CLI and the Python package both call `locate`; flags and defaults are documented in docs/USAGE.md.

pub mod cache;
pub mod claim;
pub mod clock;
pub mod days;
pub mod decoy;
pub mod engine;
pub mod fetch;
pub mod filetime;
pub mod flights;
pub mod flown;
pub mod geocode;
pub mod http;
mod inputs;
pub mod live;
pub mod look;
mod many;
mod rivals;
mod nationwide;
pub mod place;
pub mod plane;
pub mod possible;
pub mod posterior;
pub mod report;
pub mod results;
mod run;
pub mod text;
pub mod together;
pub mod tracing;
pub mod trouble;
pub mod ui;
mod watch;
pub mod weather;
pub mod when;
pub mod why;

use std::path::PathBuf;

pub use inputs::missing_fields;
pub use many::{Estimate, estimate};
pub use report::{Report, Status};
pub use run::{own_log, out_dir};
pub use trouble::explain;
pub use ui::{ConsoleUi, QuietUi, Ui, size_text};
pub use watch::Stopped;

/// Something only the user can supply (a time, a place, consent to download). The message is one sentence
/// saying what to add, with an example.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct NeedsInput(pub String);

/// Default cache cap; one adsb.lol day is ~3.5 GB while downloading and ~1.5 GB once processed.
pub const DEFAULT_MAX_CACHE_GB: f64 = 20.0;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LocateRequest {
    pub audio: PathBuf,
    /// Recording start, e.g. "2026-05-14 10:02 -07:00", optionally with "±10m".
    pub start: Option<String>,
    /// Overrides the tolerance in `start` (default ±2 min).
    pub start_tolerance: Option<String>,
    /// Days searched, from `start` on, each at the same time of day; for a recording whose date isn't known.
    pub days: u32,
    /// "lat,lon", "lat,lon,radius_km", "west,south,east,north" or a place name.
    pub near: Option<String>,
    pub radius_km: Option<f64>,
    /// Where flights come from when the cache doesn't have them.
    pub flights: flights::Source,
    /// Where someone says it was recorded, written as `near`: the report then says whether the recording fits that.
    pub claim: Option<String>,
    pub engine: engine::Engine,
    /// Where the standard engine's sweep runs; overrides the config.
    pub backend: Option<crate::search::Backend>,
    /// The user's own logs of aircraft, searched along with the public flights (`adsb::flightlog`).
    pub flight_logs: Vec<PathBuf>,
    pub cache: Option<PathBuf>,
    /// Result directory (default ./dopplerprint-results/<audio stem>).
    pub out: Option<PathBuf>,
    pub dem: Option<PathBuf>,
    /// Search as if the ground were at sea level, instead of stopping when there are no heights for the area.
    pub flat_ground: bool,
    /// Mains hum to notch (50 or 60 Hz).
    pub mains_hz: Option<f64>,
    /// Experiment TOML (`config::Config`) overriding spectrogram and search defaults.
    pub config: Option<PathBuf>,
    pub offline: bool,
    /// Search in still air (the config's atmosphere) instead of archived winds aloft and temperature.
    pub no_weather: bool,
    /// Download without asking.
    pub yes: bool,
    pub keep_raw: bool,
    pub max_cache_gb: f64,
    /// Strongest passes used in the search.
    pub max_events: usize,
    /// Detection settings other than the defaults.
    pub tuning: Option<tracing::Tuning>,
    /// Passes picked or drawn by hand, used instead of the ones found.
    pub passes: Option<Vec<tracing::PassSpec>>,
    /// Other recordings made at the same spot, searched together with this one.
    pub also: Vec<together::Also>,
}

impl Default for LocateRequest {
    fn default() -> Self {
        Self {
            audio: PathBuf::new(),
            start: None,
            start_tolerance: None,
            days: 1,
            near: None,
            radius_km: None,
            flights: flights::Source::Auto,
            claim: None,
            engine: Default::default(),
            backend: None,
            flight_logs: Vec::new(),
            cache: None,
            out: None,
            dem: None,
            flat_ground: false,
            mains_hz: None,
            config: None,
            offline: false,
            no_weather: false,
            yes: false,
            keep_raw: false,
            max_cache_gb: DEFAULT_MAX_CACHE_GB,
            max_events: 4,
            tuning: None,
            passes: None,
            also: Vec::new(),
        }
    }
}

impl LocateRequest {
    /// Numbers that can't be meant. Some would search nothing or lift a limit without a word.
    pub(crate) fn check(&self) -> Result<(), NeedsInput> {
        let say = |m: String| Err(NeedsInput(m));
        if !(self.max_cache_gb.is_finite() && self.max_cache_gb >= 0.0) {
            return say(format!("--max-cache-gb must be a number of GB, 0 or more, not {}.", self.max_cache_gb));
        }
        if let Some(m) = self.mains_hz.filter(|m| !MAINS_HZ.contains(m)) {
            return say(format!("--mains is the frequency of the power grid, 50 or 60, not {m}."));
        }
        if self.max_events == 0 {
            return say("--max-events must be at least 1.".into());
        }
        Ok(())
    }
}

/// Power grids run at 50 or 60 Hz, and a recorder with a slow or fast clock may hear that a little off.
pub const MAINS_HZ: std::ops::RangeInclusive<f64> = 45.0..=65.0;

/// Run the whole pipeline. Missing input becomes a `NeedsInput` report, a search that can't decide an
/// `Inconclusive` one; `Err` is reserved for real failures (unreadable file, network, disk).
pub fn locate(req: &LocateRequest, ui: &dyn Ui) -> anyhow::Result<Report> {
    run::run(req, ui)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_that_cannot_be_meant_are_refused() {
        let ok = LocateRequest::default();
        assert!(ok.check().is_ok() && LocateRequest { mains_hz: Some(49.9), max_cache_gb: 0.0, ..ok.clone() }.check().is_ok());
        for gb in [f64::NAN, f64::INFINITY, -1.0] {
            assert!(LocateRequest { max_cache_gb: gb, ..ok.clone() }.check().is_err());
        }
        for hz in [10.0, -50.0, f64::NAN] {
            assert!(LocateRequest { mains_hz: Some(hz), ..ok.clone() }.check().is_err());
        }
        let rep = locate(&LocateRequest { audio: concat!(env!("CARGO_MANIFEST_DIR"), "/src/audio/testdata/tone250.webm").into(), max_events: 0, ..ok }, &QuietUi).unwrap();
        assert_eq!(rep.status, Status::NeedsInput);
        assert!(rep.message.unwrap().contains("--max-events"));
    }
}
