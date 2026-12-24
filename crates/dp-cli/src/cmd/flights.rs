use std::path::PathBuf;

use dp_core::adsb::geojson::tracks_geojson;
use dp_core::app::flights::{Source, nearby};
use dp_core::app::when::fmt_utc;
use dp_core::app::{self, ConsoleUi, LocateRequest, NeedsInput};
use dp_core::dem::geoid_undulation;
use dp_core::geo::{Geodetic, ecef_to_geodetic, geodetic_to_ecef};
use dp_core::track::Track;

#[derive(clap::Args)]
pub struct Args {
    /// Where: a place ("Livermore, CA"), lat,lon, lat,lon,radius_km or west,south,east,north.
    #[arg(long, value_name = "WHERE")]
    pub near: String,
    /// From when: "2026-05-14 10:02 -07:00" or "2026-05-14T17:02Z".
    #[arg(long, value_name = "WHEN")]
    pub start: String,
    /// For how long.
    #[arg(long, value_name = "HOURS", default_value_t = 1.0)]
    pub hours: f64,
    /// Radius around --near (default 10 km, max 50).
    #[arg(long, value_name = "KM")]
    pub radius: Option<f64>,
    /// What to download when the cache lacks it: auto, area or day.
    #[arg(long, value_name = "SOURCE", default_value = "auto")]
    pub flights: Source,
    /// Write the tracks as GeoJSON.
    #[arg(long, value_name = "FILE")]
    pub geojson: Option<PathBuf>,
    /// Print the list as JSON.
    #[arg(long)]
    pub json: bool,
    /// Download without asking.
    #[arg(short, long)]
    pub yes: bool,
    /// Never download; use only the cache.
    #[arg(long)]
    pub offline: bool,
    /// Cache directory [default: $DOPPLERPRINT_CACHE or ~/.cache/dopplerprint].
    #[arg(long, value_name = "DIR")]
    pub cache: Option<PathBuf>,
    /// Refuse downloads that would grow the cache past this.
    #[arg(long, value_name = "GB", default_value_t = app::DEFAULT_MAX_CACHE_GB)]
    pub max_cache_gb: f64,
}

#[derive(serde::Serialize)]
struct Pass {
    track: String,
    type_code: Option<String>,
    engine: String,
    /// Closest approach to the centre of the area, on the ground beneath it.
    closest_utc: String,
    distance_m: f64,
    /// Above sea level.
    altitude_m: f64,
}

/// The closest approach of `t` to `ground` within `window`, to the nearest second.
fn closest(t: &Track, ground: Geodetic, window: (f64, f64)) -> Option<Pass> {
    let here = geodetic_to_ecef(ground);
    let (a, b) = (t.t_start().max(window.0), t.t_end().min(window.1));
    let at = |i: usize| a + i as f64;
    let (when, pos, d) = (0..=(b - a).max(0.0) as usize)
        .filter_map(|i| t.state_at(at(i)).map(|s| (at(i), s.pos, (s.pos - here).norm())))
        .min_by(|x, y| x.2.total_cmp(&y.2))?;
    Some(Pass {
        track: t.id.clone(),
        type_code: t.type_code.clone(),
        engine: format!("{:?}", t.engine).to_lowercase(),
        closest_utc: fmt_utc(when),
        distance_m: d.round(),
        altitude_m: (ecef_to_geodetic(pos).h_ell_m - ground.h_ell_m).round(),
    })
}

pub fn run(a: Args) -> anyhow::Result<u8> {
    let req = LocateRequest {
        near: Some(a.near),
        start: Some(a.start),
        radius_km: a.radius,
        flights: a.flights,
        yes: a.yes,
        offline: a.offline,
        cache: a.cache,
        max_cache_gb: a.max_cache_gb,
        ..LocateRequest::default()
    };
    anyhow::ensure!(a.hours > 0.0 && a.hours <= 24.0, "--hours must be over 0 and at most 24");
    let (found, window) = match nearby(&req, a.hours, &ConsoleUi::new(true, a.json)) {
        Ok(f) => (f.0, f.1),
        Err(e) => {
            eprintln!("{}", e.downcast::<NeedsInput>()?.0);
            return Ok(app::Status::NeedsInput.exit_code());
        }
    };
    let ground = Geodetic { lat_deg: found.area.lat, lon_deg: found.area.lon, h_ell_m: geoid_undulation(found.area.lat, found.area.lon) };
    let mut passes: Vec<Pass> = found.tracks.iter().filter_map(|t| closest(t, ground, window)).collect();
    passes.sort_by(|x, y| x.distance_m.total_cmp(&y.distance_m));
    if let Some(p) = a.geojson {
        std::fs::write(&p, serde_json::to_vec(&tracks_geojson(&found.tracks))?)?;
    }
    if a.json {
        println!("{}", serde_json::to_string_pretty(&serde_json::json!({ "area": found.area, "flights": found.info, "passes": passes }))?);
        return Ok(0);
    }
    println!("{} flights within {:.0} km of {} from {}:", passes.len(), found.area.radius_km, found.area.label, fmt_utc(window.0));
    for p in &passes {
        println!(
            "  {:<24} {:<5} {:<10} {}  {:>6.1} km away, {:>5.0} m up",
            p.track,
            p.type_code.as_deref().unwrap_or("-"),
            p.engine,
            p.closest_utc,
            p.distance_m / 1000.0,
            p.altitude_m
        );
    }
    Ok(0)
}
