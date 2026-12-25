//! Which propeller planes and helicopters are about to pass a place, from the live positions of adsb.lol or adsb.fi, so that someone can
//! be recording when one does. The idea is that of overhead alerts such as Overhead; no code of theirs is used.

use std::sync::OnceLock;

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};

use super::cache::Cache;
use super::fetch::ensure_typedb;
use super::http::{Fetched, get_json};
use super::inputs::resolve_area;
use super::place::Area;
use super::ui::Ui;
use super::LocateRequest;
use crate::adsb::typedb::TypeDb;
use crate::adsb::model::parse_icao;
use crate::dem::geoid_undulation;
use crate::geo::{radii_of_curvature, wrap_lon};
use crate::track::EngineClass;

/// Looked for this far ahead. Planes turn, so a longer look is mostly wrong (docs/research/live_passes_2026-12-25.md).
pub const AHEAD_S: f64 = 300.0;
/// Heard well enough to use within about this distance on the ground, and below this height above it.
pub const NEAR_M: f64 = 2_500.0;
const LOW_M: f64 = 2_500.0;
/// Asked for around the place: 5 minutes at 250 knots.
const REACH_NM: u32 = 21;
/// Older positions say too little about where a plane is now.
const STALE_S: f64 = 30.0;
const HOVER_MPS: f64 = 2.0;
const FT: f64 = 0.3048;
const KT: f64 = 0.514_444;
const NM_PER_DEG: f64 = 60.0;

/// Where a plane is and how it moves: ground speed (m/s) and course (degrees from north).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moving {
    pub lat: f64,
    pub lon: f64,
    pub speed: f64,
    pub course: f64,
}

/// Seconds until `m` is nearest to a place if it flies straight on (negative when that is past), and how near (m).
pub fn closest(m: &Moving, lat: f64, lon: f64) -> (f64, f64) {
    let (north, east) = radii_of_curvature(lat);
    let (x, y) = (wrap_lon(m.lon - lon).to_radians() * east * lat.to_radians().cos(), (m.lat - lat).to_radians() * north);
    let (vx, vy) = (m.speed * m.course.to_radians().sin(), m.speed * m.course.to_radians().cos());
    let t = -(x * vx + y * vy) / (m.speed * m.speed).max(1e-6);
    (t, (x + vx * t).hypot(y + vy * t))
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Coming {
    pub icao24: String,
    /// Registration or call sign.
    pub name: Option<String>,
    pub type_code: Option<String>,
    pub engine: EngineClass,
    /// Seconds from now until it is nearest, and how near on the ground, if it flies straight on.
    pub in_s: f64,
    pub distance_m: f64,
    /// Above sea level.
    pub altitude_m: f64,
}

/// Who is asked. Both answer in ADS-B Exchange's form and allow one request a second.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum Network {
    #[default]
    #[serde(rename = "adsb.lol")]
    AdsbLol,
    /// For personal, non-commercial use only (github.com/adsbfi/opendata), so only when the person picks it.
    #[serde(rename = "adsb.fi")]
    AdsbFi,
}

impl std::str::FromStr for Network {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self> {
        [Self::AdsbLol, Self::AdsbFi].into_iter().find(|n| n.name() == s).ok_or_else(|| anyhow!("\"{s}\" is not adsb.lol or adsb.fi"))
    }
}

impl Network {
    pub fn name(self) -> &'static str {
        match self {
            Self::AdsbLol => "adsb.lol",
            Self::AdsbFi => "adsb.fi",
        }
    }

    /// Everything within `nm` of a place, which is named to a tenth of a degree: that is all they need to know.
    fn url(self, lat: f64, lon: f64, nm: u32) -> String {
        let (lat, lon) = (format!("{lat:.1}"), format!("{lon:.1}"));
        match self {
            Self::AdsbLol => format!("https://api.adsb.lol/v2/point/{lat}/{lon}/{nm}"),
            Self::AdsbFi => format!("https://opendata.adsb.fi/api/v3/lat/{lat}/lon/{lon}/dist/{nm}"),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Overhead {
    pub source: Network,
    pub area: Area,
    pub planes: Vec<Coming>,
}

/// readsb's JSON for one aircraft, as adsb.lol, adsb.fi and airplanes.live give it.
#[derive(Deserialize)]
struct Live {
    hex: String,
    r: Option<String>,
    flight: Option<String>,
    t: Option<String>,
    category: Option<String>,
    lat: Option<f64>,
    lon: Option<f64>,
    gs: Option<f64>,
    track: Option<f64>,
    /// Feet, or "ground".
    alt_baro: Option<serde_json::Value>,
    alt_geom: Option<f64>,
    seen_pos: Option<f64>,
}

/// `ground_m` is above sea level.
fn coming(planes: Vec<serde_json::Value>, db: &TypeDb, lat: f64, lon: f64, ground_m: f64) -> Vec<Coming> {
    let one = |v: serde_json::Value| -> Option<Coming> {
        let a: Live = serde_json::from_value(v).ok()?;
        let (here, over) = (a.lat?, a.lon?);
        // Heights from GPS are above the ellipsoid.
        let geom = a.alt_geom.map(|h| h * FT - geoid_undulation(here, over));
        let altitude_m = geom.or_else(|| Some(a.alt_baro.as_ref()?.as_f64()? * FT))?;
        if a.alt_baro.as_ref().is_some_and(|b| b == "ground") {
            return None;
        }
        // Without an age the position may be old.
        let age = a.seen_pos?;
        let icao = parse_icao(&a.hex)?;
        let kind = db.classify(icao, a.t.as_deref(), a.category.as_deref());
        let m = Moving { lat: here, lon: over, speed: a.gs? * KT, course: a.track.unwrap_or(0.0) };
        // One that hovers is as near as it gets, and has no course.
        let hovers = m.speed < HOVER_MPS;
        if !hovers {
            a.track?;
        }
        let m = Moving { speed: if hovers { 0.0 } else { m.speed }, ..m };
        let (t, distance_m) = closest(&m, lat, lon);
        let in_s = if hovers { 0.0 } else { t - age };
        let heard = matches!(kind.engine, EngineClass::Piston | EngineClass::Turboprop | EngineClass::Helicopter) && !kind.non_aircraft;
        let fits = heard && age <= STALE_S && (0.0..=AHEAD_S).contains(&in_s) && distance_m <= NEAR_M && altitude_m <= ground_m + LOW_M;
        let name = [a.r, a.flight].into_iter().flatten().map(|s| s.trim().to_string()).find(|s| !s.is_empty());
        fits.then_some(Coming { icao24: a.hex, name, type_code: kind.type_code, engine: kind.engine, in_s, distance_m, altitude_m })
    };
    let mut out: Vec<Coming> = planes.into_iter().filter_map(one).collect();
    out.sort_by(|a, b| a.in_s.total_cmp(&b.in_s));
    out
}

/// The table of types, kept because the page asks every few seconds. Without the registry, which is large: live
/// positions name the type themselves.
fn types(cache: &Cache, ui: &dyn Ui) -> Result<&'static TypeDb> {
    static TYPES: OnceLock<TypeDb> = OnceLock::new();
    if let Some(db) = TYPES.get() {
        return Ok(db);
    }
    ensure_typedb(cache, ui)?;
    let db = TypeDb { registry: Default::default(), ..TypeDb::load_dir(&cache.typedb())? };
    Ok(TYPES.get_or_init(|| db))
}

/// Planes about to pass `req.near`, where the ground is `ground_m` above sea level. Tells `source` roughly where that is.
pub fn overhead(req: &LocateRequest, ground_m: f64, source: Network, ui: &dyn Ui) -> Result<Overhead> {
    let cache = Cache::resolve(req.cache.as_deref())?;
    let area = resolve_area(req, &cache, ui)?;
    let db = types(&cache, ui)?;
    let slack = (0.05 * NM_PER_DEG * std::f64::consts::SQRT_2).ceil() as u32;
    let (url, name) = (source.url(area.lat, area.lon, REACH_NM + slack), source.name());
    let Fetched::Json(v) = get_json(&url, &[]).with_context(|| format!("asking {name} which planes are flying now"))? else { bail!("{name} has no live positions there") };
    // Versions of this format differ in the name.
    let planes = v["ac"].as_array().or(v["aircraft"].as_array()).cloned().with_context(|| format!("{name} sent live positions in a form this version can't read"))?;
    let planes = coming(planes, db, area.lat, area.lon, ground_m);
    Ok(Overhead { source, area, planes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_straight_flight_is_nearest_where_geometry_says() {
        // 0.03 degrees south, going north, 0.01 degrees to the east.
        let m = Moving { lat: 40.0 - 0.03, lon: -83.0 + 0.01, speed: 50.0, course: 0.0 };
        let (t, d) = closest(&m, 40.0, -83.0);
        assert!((t - 3330.8 / 50.0).abs() < 0.1 && (d - 853.9).abs() < 1.0, "{t} {d}");
        assert!(closest(&Moving { lat: 0.0, lon: -179.99, speed: 50.0, course: 270.0 }, 0.0, 179.99).0 < 60.0, "across the 180th meridian");
        assert!(closest(&Moving { course: 180.0, ..m }, 40.0, -83.0).0 < 0.0);
        assert!(closest(&Moving { speed: 0.0, ..m }, 40.0, -83.0).1.is_finite());
    }

    #[test]
    fn places_are_named_only_roughly() {
        assert_eq!(Network::AdsbLol.url(40.5831, -83.1299, 26), "https://api.adsb.lol/v2/point/40.6/-83.1/26");
        assert_eq!("adsb.fi".parse::<Network>().unwrap().url(40.5831, -83.1299, 26), "https://opendata.adsb.fi/api/v3/lat/40.6/lon/-83.1/dist/26");
        assert!("elsewhere".parse::<Network>().is_err());
        assert_eq!(serde_json::to_value(Network::AdsbFi).unwrap(), Network::AdsbFi.name());
    }

    #[test]
    fn only_low_propeller_planes_on_their_way_are_named() {
        let mut db = TypeDb::default();
        db.types.extend([("C172", "L1P"), ("B738", "L2J")].map(|(k, v)| (k.to_string(), v.to_string())));
        let c172 = json!({ "hex": "a03a42", "r": "N1134F", "flight": "N1134F  ", "t": "C172", "lat": 39.95, "lon": -83.0, "gs": 100.0, "track": 0.0, "alt_baro": 2000, "alt_geom": 2100, "seen_pos": 4.0 });
        let but = |k: &str, v: serde_json::Value| {
            let mut c = c172.clone();
            c[k] = v;
            c
        };
        let all = vec![but("t", json!("B738")), but("track", json!(180.0)), but("alt_baro", json!("ground")), but("alt_geom", json!(20_000)), but("seen_pos", json!(50.0)), but("gs", json!(30.0)), but("lat", json!(null)), json!({ "hex": "a1" }), json!(7), c172.clone()];
        assert_eq!(coming(vec![but("seen_pos", json!(null))], &db, 40.0, -83.0, 0.0).len(), 0, "of unknown age");
        let mut hover = but("gs", json!(0.0));
        hover["lat"] = json!(40.001);
        assert_eq!(coming(vec![hover], &db, 40.0, -83.0, 0.0)[0].in_s, 0.0, "hovering overhead");
        let high = but("alt_geom", json!(12_000));
        assert!(coming(vec![high.clone()], &db, 40.0, -83.0, 0.0).is_empty());
        assert_eq!(coming(vec![high], &db, 40.0, -83.0, 1600.0).len(), 1, "low over high ground");
        let got = coming(all, &db, 40.0, -83.0, 0.0);
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!((got[0].name.as_deref(), got[0].engine), (Some("N1134F"), EngineClass::Piston));
        assert!((got[0].in_s - (5551.6 / 51.44 - 4.0)).abs() < 0.5 && got[0].distance_m < 1.0, "{got:?}");
        assert!((got[0].altitude_m - (640.0 + 34.0)).abs() < 2.0, "above the sea, not the ellipsoid");
    }
}
