use std::path::PathBuf;

use dp_core::app::{self, ConsoleUi, LocateRequest};

#[derive(clap::Args)]
#[command(after_help = "Example:\n  dopplerprint locate memo.m4a --start \"2026-05-14 10:02 -07:00\" --near \"Livermore, CA\"\n\n\
Writes result.html, .geojson, .gpkg and .json. Exit codes: 0 found, 1 error, 2 needs input, 3 inconclusive.\n\
More: docs/USAGE.md")]
pub struct Args {
    /// Recording (mp3, m4a/aac, wav, flac, ogg).
    pub audio: PathBuf,
    /// When it started, with UTC offset: "2026-05-14 10:02 -07:00" or "2026-05-14T17:02Z"; add "±10m" if unsure
    /// (default ±2m). Taken from the file's timestamp when omitted.
    #[arg(long, value_name = "WHEN")]
    pub start: Option<String>,
    /// Roughly where: a place ("Livermore, CA"), lat,lon, lat,lon,radius_km or west,south,east,north.
    #[arg(long, value_name = "WHERE")]
    pub near: Option<String>,
    /// Search radius around --near (default 10 km, max 50).
    #[arg(long, value_name = "KM")]
    pub radius: Option<f64>,
    /// Flight data to download when the cache lacks it: auto (only flights nearby when --near is given), area or day.
    #[arg(long, value_name = "SOURCE", default_value = "auto")]
    pub flights: dp_core::app::flights::Source,
    /// Check a claim: where someone says it was recorded, written as for --near. Says whether the recording fits that
    /// place and --start, doesn't fit, or can't tell. Without --near, the 10 km around it are searched.
    #[arg(long, value_name = "WHERE")]
    pub claim: Option<String>,
    /// Your own log of an aircraft, searched along with the public flights: GPX, KML, CSV or readsb trace (repeatable).
    #[arg(long, value_name = "FILE")]
    pub flight_log: Vec<PathBuf>,
    /// Another recording made at the same spot, at any time: FILE or "FILE@START", with START as for --start (repeatable, up
    /// to 7). All are searched as one, which needs --near or --claim.
    #[arg(long, value_name = "FILE[@START]")]
    pub also: Vec<dp_core::app::together::Also>,
    /// Search method: standard, or geodoppler (a separate method for a second opinion; needs --near).
    #[arg(long, value_name = "ENGINE", default_value = "standard")]
    pub engine: dp_core::app::engine::Engine,
    /// Start-time uncertainty, e.g. 90s or 10m (overrides "±..." in --start).
    #[arg(long, value_name = "DUR")]
    pub start_tolerance: Option<String>,
    /// Days to search, from --start on, when the date isn't known (up to 31). Each day is searched at the time of --start
    /// give or take --start-tolerance; 12h searches the whole day. Much slower, and more days mean more chance matches.
    #[arg(long, value_name = "N", default_value_t = 1)]
    pub days: u32,
    /// Say what the search would download and how long it might take, and stop.
    #[arg(long)]
    pub estimate: bool,
    /// Result directory [default: ./dopplerprint-results/<name>].
    #[arg(long, value_name = "DIR")]
    pub out: Option<PathBuf>,
    /// Print the report as JSON.
    #[arg(long)]
    pub json: bool,
    /// Only print the report.
    #[arg(short, long)]
    pub quiet: bool,
    /// Download ADS-B without asking.
    #[arg(short, long, help_heading = "Data")]
    pub yes: bool,
    /// Never download; use only the cache.
    #[arg(long, help_heading = "Data")]
    pub offline: bool,
    /// Cache directory [default: $DOPPLERPRINT_CACHE or ~/.cache/dopplerprint].
    #[arg(long, value_name = "DIR", help_heading = "Data")]
    pub cache: Option<PathBuf>,
    /// Refuse downloads that would grow the cache past this.
    #[arg(long, value_name = "GB", value_parser = super::gb, default_value_t = app::DEFAULT_MAX_CACHE_GB, help_heading = "Data")]
    pub max_cache_gb: f64,
    /// Keep the raw adsb.lol archives after processing.
    #[arg(long, help_heading = "Data")]
    pub keep_raw: bool,
    /// Search in still air instead of archived winds aloft and temperature (Open-Meteo).
    #[arg(long, help_heading = "Data")]
    pub no_weather: bool,
    /// Ground model (dp-dem-u16 .u16 file); default: downloaded for the search area
    /// and cached.
    #[arg(long, value_name = "FILE", help_heading = "Advanced")]
    pub dem: Option<PathBuf>,
    /// Search as if the ground were at sea level. On high ground the spot can be far off.
    #[arg(long, conflicts_with = "dem", help_heading = "Advanced")]
    pub flat_ground: bool,
    /// Notch mains hum at this frequency (50 or 60) and its harmonics.
    #[arg(long, value_name = "HZ", help_heading = "Advanced")]
    pub mains: Option<f64>,
    /// Where the standard engine scores: auto (heavy parts on an NVIDIA GPU if there is one), cpu,
    /// cuda (fails without a GPU), or cuda-light (only light parts on the GPU).
    #[arg(long, value_name = "WHERE", help_heading = "Advanced")]
    pub backend: Option<dp_core::search::Backend>,
    /// Experiment TOML overriding search defaults (see experiments/).
    #[arg(long, value_name = "FILE", help_heading = "Advanced")]
    pub config: Option<PathBuf>,
    /// Use at most this many of the strongest passes.
    #[arg(long, value_name = "N", default_value_t = 4, help_heading = "Advanced")]
    pub max_events: usize,
}

pub fn run(a: Args) -> anyhow::Result<u8> {
    let req = LocateRequest {
        audio: a.audio,
        start: a.start,
        start_tolerance: a.start_tolerance,
        days: a.days,
        backend: a.backend,
        near: a.near,
        radius_km: a.radius,
        flights: a.flights,
        claim: a.claim,
        engine: a.engine,
        flight_logs: a.flight_log,
        cache: a.cache,
        out: a.out,
        dem: a.dem,
        flat_ground: a.flat_ground,
        mains_hz: a.mains,
        config: a.config,
        offline: a.offline,
        no_weather: a.no_weather,
        yes: a.yes,
        keep_raw: a.keep_raw,
        max_cache_gb: a.max_cache_gb,
        max_events: a.max_events,
        also: a.also,
        ..LocateRequest::default()
    };
    let ui = ConsoleUi::new(true, a.quiet || a.json);
    if a.estimate {
        let e = app::estimate(&req, &ui)?;
        say!("{}", if a.json { serde_json::to_string_pretty(&e)? } else { app::text::estimate(&e) });
        return Ok(0);
    }
    let report = app::locate(&req, &ui);
    ui.close();
    let report = report?;
    if a.json {
        say!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        super::print(&app::text::render(&report))?;
        let why = app::why::path(&app::out_dir(&req));
        if !matches!(report.status, app::Status::Found | app::Status::NeedsInput) && why.is_file() {
            say!("Why, plane by plane: {}", why.display());
        }
    }
    Ok(report.status.exit_code())
}
