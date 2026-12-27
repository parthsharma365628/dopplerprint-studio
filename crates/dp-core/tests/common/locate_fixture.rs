//! An offline `locate` setup shared by dp-core's and dp-cli's tests (`#[path]`-included): a cache holding a
//! store built from the ADS-B fixtures, and audio synthesised by `sim` for an observer under the fixture C172.

use std::path::{Path, PathBuf};

use dp_core::adsb::manifest::civil_date;
use dp_core::adsb::{IngestOptions, TrackQuery, ingest_day, load_tracks};
use dp_core::dem::geoid_undulation;
use dp_core::geo::{Geodetic, ecef_to_geodetic, geodetic_to_ecef, east_north, up_vector};
use dp_core::physics::{Atmosphere, cpa::approaches};
use dp_core::sim::{self, Scenario};
use dp_core::track::Track;

/// The C172 (a03a42, N1134F) flies a downwind leg west at ~480 m over Marion, OH around this time.
const T_MID: f64 = 1_788_873_860.0;
const DURATION_S: f64 = 120.0;
const OFFSET_SOUTH_M: f64 = 700.0;

/// What to record: a window of the C172's flight and where the microphone stands.
#[derive(Clone, Debug)]
pub struct Setup {
    pub t_start: f64,
    pub duration_s: f64,
    /// (lat, lon); `None` is 700 m south of the leg at `T_MID`.
    pub mic: Option<(f64, f64)>,
}

impl Default for Setup {
    fn default() -> Self {
        Setup { t_start: T_MID - DURATION_S / 2.0, duration_s: DURATION_S, mic: None }
    }
}

pub struct Fixture {
    pub tmp: tempfile::TempDir,
    pub cache: PathBuf,
    pub audio: PathBuf,
    /// Fewer refined cells and a narrower clock sweep than the defaults keep a locate to a few seconds.
    pub config: PathBuf,
    /// Observer (lat, lon, h_ell).
    pub obs: (f64, f64, f64),
    /// UNIX start of the recording.
    pub start: f64,
    /// Every closest approach heard (seconds into the recording).
    #[allow(dead_code, reason = "dp-cli has no use for it")]
    pub closest_s: Vec<f64>,
}

impl Fixture {
    pub fn build() -> Self {
        Self::with(&Setup::default())
    }

    pub fn with(setup: &Setup) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join("cache");
        cache_with_store(&cache);
        level_ground(&cache.join("dem"));
        let tr = c172(&cache.join("adsb/store"), setup.t_start + setup.duration_s / 2.0);
        let obs = setup.mic.map_or_else(|| observer(&tr), |(lat, lon)| (lat, lon, geoid_undulation(lat, lon)));
        let start = setup.t_start;
        let r = sim::render(&scenario(&tr, obs, start, setup.duration_s));
        let rec = tmp.path().join("rec");
        sim::write_outputs(&r, &rec).unwrap();
        let config = tmp.path().join("fast.toml");
        std::fs::write(&config, "[search]\nkeep_top = 40\n[search.score]\nclock_sweep_s = 2.0\n").unwrap();
        let mic = geodetic_to_ecef(Geodetic { lat_deg: obs.0, lon_deg: obs.1, h_ell_m: obs.2 });
        let passes = approaches(&tr, mic, &Atmosphere::default(), 10_000.0, (start, start + setup.duration_s));
        let closest_s = passes.iter().map(|c| c.t_arrive - start).collect();
        Fixture { cache, audio: rec.join("audio.wav"), config, obs, start, closest_s, tmp }
    }

    /// `near` 1.5 km around a point ~700 m off the observer, as a user would roughly give it.
    pub fn near(&self) -> String {
        format!("{:.4},{:.4},1.5", self.obs.0 + 0.006, self.obs.1 - 0.004)
    }
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../dp-core/tests/fixtures/adsb")
}

fn cache_with_store(root: &Path) {
    let typedb = root.join("typedb");
    std::fs::create_dir_all(&typedb).unwrap();
    for f in ["aircraft.csv", "icao_aircraft_types.json"] {
        std::fs::copy(fixtures().join("typedb").join(f), typedb.join(f)).unwrap();
    }
    let opts = IngestOptions { typedb_dir: Some(typedb), batch_files: 3, ..IngestOptions::default() };
    ingest_day(&fixtures().join("traces"), &root.join("adsb/store"), &opts).unwrap();
}

/// Heights of 0 m for 150 km around the flight, on a 1 km raster.
fn level_ground(dir: &Path) {
    const N: usize = 301;
    std::fs::create_dir_all(dir).unwrap();
    let mid = dp_core::geo::albers::forward(40.45, -83.2);
    let header = format!(
        r#"{{"format": "dp-dem-u16-v1", "crs": "EPSG:5070", "x0": {}, "y0": {}, "step_m": 1000.0, "ncols": {N}, "nrows": {N}, "scale_m": 0.1, "offset_m": -100.0, "nodata": 0, "sources": []}}"#,
        mid.x - 150_000.0,
        mid.y + 150_000.0
    );
    std::fs::write(dir.join("level.json"), header).unwrap();
    std::fs::write(dir.join("level.u16"), 1000u16.to_le_bytes().repeat(N * N)).unwrap();
}

fn c172(store: &Path, t_mid: f64) -> Track {
    let q = TrackQuery { t_start: t_mid - 600.0, t_end: t_mid + 600.0, bbox: None, max_alt_m: None, exclude_engines: vec![] };
    let tracks = load_tracks(store, &q).unwrap();
    tracks.into_iter().find(|t| t.id.contains("/a03a42-") && t.state_at(t_mid).is_some()).expect("C172 track mid-recording")
}

/// Observer on level ground at the geoid, south of the leg.
fn observer(tr: &Track) -> (f64, f64, f64) {
    let g = ecef_to_geodetic(tr.state_at(T_MID).unwrap().pos);
    let lat = g.lat_deg - OFFSET_SOUTH_M / 111_000.0;
    (lat, g.lon_deg, geoid_undulation(lat, g.lon_deg))
}

/// Waypoints along the real track (in the observer's tangent frame), so `sim` renders the logged flight.
fn scenario(tr: &Track, (lat, lon, h): (f64, f64, f64), start: f64, duration_s: f64) -> Scenario {
    let ground = geodetic_to_ecef(Geodetic { lat_deg: lat, lon_deg: lon, h_ell_m: h });
    let ((e, n), u) = (east_north(lat, lon), up_vector(lat, lon));
    let (a, b) = ((start - 30.0).max(tr.t_start()), (start + duration_s + 30.0).min(tr.t_end()));
    let points: Vec<String> = (0..)
        .map(|k| a + 2.0 * k as f64)
        .take_while(|t| *t <= b)
        .map(|t| {
            let d = tr.state_at(t).unwrap().pos - ground;
            format!("[{:.3}, {:.2}, {:.2}, {:.2}]", t - start, d.dot(e), d.dot(n), d.dot(u))
        })
        .collect();
    let toml = format!(
        r#"seed = 7
sample_rate = 8000
duration_s = {duration_s}
start_unix = {start}
[observer]
lat_deg = {lat}
lon_deg = {lon}
h_ell_m = {h}
mic_height_m = 1.5
[noise]
snr_db = 30.0
[[aircraft]]
id = "c172"
engine = "Piston"
amplitude = 1.0
[aircraft.source]
f0 = 84.0
harmonics = [1.0, 0.7, 0.5, 0.35]
[aircraft.waypoints]
points = [{}]
"#,
        points.join(", ")
    );
    Scenario::from_toml_str(&toml).unwrap()
}

/// `2026-09-08 13:00:20 -04:00` for a UNIX time, written in US Eastern daylight time as a user would.
pub fn local_edt(t: f64) -> String {
    let l = (t - 4.0 * 3600.0).round() as i64;
    let s = l.rem_euclid(86_400);
    format!("{} {:02}:{:02}:{:02} -04:00", civil_date(l as f64), s / 3600, s % 3600 / 60, s % 60)
}
