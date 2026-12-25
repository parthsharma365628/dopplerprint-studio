//! A flight log the user has: GPX, KML (`gx:Track`), CSV (Flightradar24, OpenSky or any with a header) or a readsb
//! trace. Its aircraft is searched along with the public flights.

use anyhow::{Context, Result, bail, ensure};
use quick_xml::events::Event;

use super::model::{NON_ICAO_BIT, enu_to_track_point, parse_icao};
use super::trace::{Alt, parse_trace};
use crate::app::when::parse_instant;
use crate::dem::geoid_undulation;
use crate::geo::{radii_of_curvature, wrap_lon};
use crate::track::{EngineClass, Track};

/// A longer silence than this splits the log: a straight line across it would be a guess.
const MAX_GAP_S: f64 = 60.0;
/// Fixes closer in time than this are one.
const MIN_STEP_S: f64 = 0.5;
const FT: f64 = 0.3048;
/// Moving faster and further than this between two fixes is a jump. Faster than anything that a propeller
/// could be mistaken for.
const JUMP_MPS: f64 = 700.0;
const JUMP_M: f64 = 1000.0;
/// Bad fixes in a row that are left out, and how many runs back to look for where the aircraft was before them.
const STRAYS: usize = 5;
const LOOK_BACK: usize = 50;
/// Going further and faster than this and straight back is not flying. Circling is slower: even at 230 m/s, half a turn
/// in a minute ends less than 9 km away.
const BACK_M: f64 = 2000.0;
const BACK_MPS: f64 = 150.0;
/// Heights outside this are typing or unit mistakes.
const HEIGHTS_M: std::ops::RangeInclusive<f64> = -500.0..=20_000.0;
/// Two aircraft this close all the time are one, logged twice.
const SAME_M: f64 = 400.0;
const SAME_FIXES: usize = 3;
/// This far apart all the time, they are not one flight, whatever their address says.
const ELSEWHERE_M: f64 = 2000.0;

/// Height above sea level.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fix {
    t: f64,
    lat: f64,
    lon: f64,
    alt_m: f64,
}

#[derive(Clone, Debug)]
pub struct FlightLog {
    pub name: String,
    pub icao24: u32,
    pub tracks: Vec<Track>,
}

/// `file` names the aircraft when the log doesn't. `nth` keeps logs without an ICAO address apart.
pub fn read(bytes: &[u8], file: &str, nth: u32) -> Result<FlightLog> {
    let file = file.rsplit(['/', '\\']).next().unwrap_or(file);
    let stem = file.rsplit_once('.').map_or(file, |s| s.0).to_string();
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(2000)]).trim_start_matches('\u{feff}').trim_start().to_string();
    let (name, icao, mut fixes) = if bytes.starts_with(&[0x1f, 0x8b]) || head.starts_with('{') {
        trace(bytes)?
    } else if head.starts_with('<') {
        let (name, fixes) = xml(bytes)?;
        (name, None, fixes)
    } else {
        table(bytes)?
    };
    ensure!(!fixes.is_empty(), "{file} has no positions with a time and a height");
    fixes.retain(|f| f.lat.abs() <= 90.0 && f.lon.abs() <= 180.0 && HEIGHTS_M.contains(&f.alt_m) && f.t.is_finite());
    fixes.sort_by(|a, b| a.t.total_cmp(&b.t));
    fixes.dedup_by(|b, a| b.t - a.t < MIN_STEP_S);
    ensure!(drop_strays(&mut fixes), "the positions in {file} jump back and forth, as if it holds more than one aircraft; give a file with only one");
    let icao24 = icao.unwrap_or(NON_ICAO_BIT | (0xff_ff00 + nth));
    let tracks: Vec<Track> = fixes
        .chunk_by(|a, b| b.t - a.t <= MAX_GAP_S && !jump(a, b))
        .filter(|c| c.len() >= 2)
        .enumerate()
        .map(|(i, c)| track(c, icao24, format!("log-{:06x}-{nth}-{i}", icao24 & 0xff_ffff)))
        .collect();
    ensure!(!tracks.is_empty(), "the positions in {file} are more than {MAX_GAP_S:.0} s apart, or further than an aircraft could fly in the time, too few to follow it");
    Ok(FlightLog { name: name.unwrap_or(stem), icao24, tracks })
}

/// How far apart, in metres.
fn between(a: &Fix, b: &Fix) -> f64 {
    let (m, n) = radii_of_curvature(a.lat);
    let east = wrap_lon(b.lon - a.lon).to_radians() * n * a.lat.to_radians().cos();
    east.hypot((b.lat - a.lat).to_radians() * m).hypot(b.alt_m - a.alt_m)
}

/// Too far apart for one aircraft in that time.
fn jump(a: &Fix, b: &Fix) -> bool {
    let d = between(a, b);
    d > JUMP_M && d > JUMP_MPS * (b.t - a.t)
}

/// Takes out bad fixes. Says whether what is left can be one aircraft: when two are mixed, many fixes go, or it keeps
/// jumping between longer runs.
fn drop_strays(fixes: &mut Vec<Fix>) -> bool {
    let n = fixes.len();
    drop_jumps(fixes);
    drop_detours(fixes);
    let jumps = fixes.windows(2).filter(|w| jump(&w[0], &w[1])).count();
    n - fixes.len() <= (n / 5).max(2) && jumps <= (n / 10).max(2)
}

/// Takes out single fixes that an aircraft would have to go far out of its way for, and straight back.
fn drop_detours(fixes: &mut Vec<Fix>) {
    let far = |a: &Fix, b: &Fix| {
        let d = between(a, b);
        if b.t - a.t <= MAX_GAP_S && d > BACK_M.max(BACK_MPS * (b.t - a.t)) { Some(d) } else { None }
    };
    let mut kept: Vec<Fix> = Vec::with_capacity(fixes.len());
    for (i, f) in fixes.iter().enumerate() {
        let detour = kept.last().zip(fixes.get(i + 1)).is_some_and(|(a, b)| match (far(a, f), far(f, b)) {
            (Some(there), Some(back)) => between(a, b) < 0.5 * there.min(back),
            _ => false,
        });
        if !detour {
            kept.push(*f);
        }
    }
    *fixes = kept;
}

/// Takes out runs of up to `STRAYS` bad fixes: the ones left over when following the aircraft through as many fixes as
/// possible without a jump. A longer run stays, as a track of its own.
fn drop_jumps(fixes: &mut Vec<Fix>) {
    let runs: Vec<&[Fix]> = fixes.chunk_by(|a, b| !jump(a, b)).collect();
    // For each run: the most fixes on a way that ends with it, and the run before it on that way.
    let mut ways: Vec<(usize, Option<usize>)> = Vec::with_capacity(runs.len());
    for (i, r) in runs.iter().enumerate() {
        let from = (i.saturating_sub(LOOK_BACK)..i).filter(|&k| !jump(&runs[k][runs[k].len() - 1], &r[0])).max_by_key(|&k| ways[k].0);
        ways.push((r.len() + from.map_or(0, |k| ways[k].0), from));
    }
    let mut good = vec![false; runs.len()];
    let mut at = (0..runs.len()).max_by_key(|&i| ways[i].0);
    while let Some(i) = at {
        good[i] = true;
        at = ways[i].1;
    }
    let kept = runs.iter().zip(good).filter(|(r, good)| *good || r.len() > STRAYS).flat_map(|(r, _)| r.iter().copied()).collect();
    *fixes = kept;
}

fn track(c: &[Fix], icao24: u32, id: String) -> Track {
    let vel = |a: &Fix, b: &Fix| {
        let (m, n) = radii_of_curvature(a.lat);
        let s = 1.0 / (b.t - a.t);
        [wrap_lon(b.lon - a.lon).to_radians() * n * a.lat.to_radians().cos() * s, (b.lat - a.lat).to_radians() * m * s, (b.alt_m - a.alt_m) * s]
    };
    let points = (0..c.len())
        .map(|k| {
            let f = &c[k];
            // Between two unequal steps the nearer neighbour says more about the speed here.
            let v = match (k.checked_sub(1).map(|p| &c[p]), c.get(k + 1)) {
                (Some(p), Some(q)) => {
                    let (a, b, w) = (vel(p, f), vel(f, q), (f.t - p.t) / (q.t - p.t));
                    [0, 1, 2].map(|j| a[j] * (1.0 - w) + b[j] * w)
                }
                (Some(p), None) => vel(p, f),
                (None, Some(q)) => vel(f, q),
                (None, None) => [0.0; 3],
            };
            enu_to_track_point(f.t, f.lat, f.lon, f.alt_m + geoid_undulation(f.lat, f.lon), v)
        })
        .collect();
    Track { id, icao24, type_code: None, engine: EngineClass::Unknown, points }
}

type Parsed = (Option<String>, Option<u32>, Vec<Fix>);

fn trace(bytes: &[u8]) -> Result<Parsed> {
    let t = parse_trace(bytes).context("this JSON is not a readsb or tar1090 trace")?;
    let fixes = t
        .trace
        .iter()
        .filter_map(|p| {
            // Geometric heights are above the ellipsoid; take the geoid off, as the rest of the logs are above sea level.
            let geom = p.alt_geom_ft.map(|h| h * FT - geoid_undulation(p.lat, p.lon));
            let baro = if let Alt::Feet(h) = p.alt { Some(h * FT) } else { None };
            Some(Fix { t: t.timestamp + p.dt, lat: p.lat, lon: p.lon, alt_m: geom.or(baro)? })
        })
        .collect();
    Ok((t.r.clone(), parse_icao(&t.icao), fixes))
}

fn when(s: &str) -> Option<f64> {
    parse_instant(s.trim()).ok()
}

/// GPX track points, or the paired `when` and `gx:coord` of a KML track.
fn xml(bytes: &[u8]) -> Result<(Option<String>, Vec<Fix>)> {
    let mut r = quick_xml::Reader::from_reader(bytes);
    let (mut fixes, mut times, mut coords) = (Vec::new(), Vec::new(), Vec::new());
    let mut name = None;
    let mut at: Option<(f64, f64)> = None;
    let (mut ele, mut time) = (None, None);
    let mut text = String::new();
    let mut lines = false;
    let mut buf = Vec::new();
    loop {
        match r.read_event_into(&mut buf).context("the file is not well-formed XML")? {
            Event::Start(e) => {
                text.clear();
                if e.local_name().as_ref() == b"Track" {
                    // Times and places pair up within one track only; a placemark can have times of its own.
                    (times, coords) = (Vec::new(), Vec::new());
                }
                if e.local_name().as_ref() == b"trkpt" {
                    let get = |k: &str| e.try_get_attribute(k).ok().flatten().and_then(|a| std::str::from_utf8(&a.value).ok()?.trim().parse().ok());
                    (at, ele, time) = (get("lat").zip(get("lon")), None, None);
                }
            }
            Event::Text(t) => text.push_str(&t.decode()?),
            Event::End(e) => {
                let s = text.trim();
                match e.local_name().as_ref() {
                    b"name" if name.is_none() && !s.is_empty() => name = Some(s.chars().take(40).collect()),
                    b"ele" => ele = s.parse().ok(),
                    b"time" if at.is_some() => time = when(s),
                    b"trkpt" => {
                        if let (Some((lat, lon)), Some(alt_m), Some(t)) = (at.take(), ele, time) {
                            fixes.push(Fix { t, lat, lon, alt_m });
                        }
                    }
                    b"when" => times.push(when(s)),
                    b"coord" => coords.push(s.split_whitespace().map(|v| v.parse().ok()).collect::<Option<Vec<f64>>>().filter(|v| v.len() == 3)),
                    b"Track" if times.len() == coords.len() => fixes.extend(
                        times.drain(..).zip(coords.drain(..)).filter_map(|(t, c)| c.zip(t).map(|(c, t)| Fix { t, lat: c[1], lon: c[0], alt_m: c[2] })),
                    ),
                    b"Track" => bail!("a track in this KML has {} times for {} places, so they can't be paired", times.len(), coords.len()),
                    b"coordinates" => lines = true,
                    _ => {}
                }
                text.clear();
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    if fixes.is_empty() && lines {
        bail!("this KML draws the path without times, so it can't be matched to a recording; export a track with times (gx:Track) or a CSV");
    }
    Ok((name, fixes))
}

/// Columns by their header names. Heights are in feet when the header says so or is Flightradar24's.
fn table(bytes: &[u8]) -> Result<Parsed> {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim_start_matches('\u{feff}');
    let first = text.lines().next().unwrap_or("");
    let delimiter = (*b",;\t").into_iter().max_by_key(|d| first.bytes().filter(|b| b == d).count()).unwrap_or(b',');
    let mut r = csv::ReaderBuilder::new().delimiter(delimiter).flexible(true).trim(csv::Trim::All).from_reader(text.as_bytes());
    let head: Vec<String> = r.headers()?.iter().map(|h| h.to_lowercase()).collect();
    let find = |names: &[&str]| names.iter().find_map(|n| head.iter().position(|h| h == n || h.split(['(', '[', ' ']).next() == Some(n)));
    let time = find(&["timestamp", "time", "unix", "utc", "datetime", "date_time"]);
    let (lat, lon, pair) = (find(&["lat", "latitude"]), find(&["lon", "lng", "long", "longitude"]), find(&["position"]));
    let alt = find(&["geoaltitude", "geo_altitude", "alt_geom", "altitude", "alt", "altitude_ft", "alt_ft", "altitude_m", "alt_m", "baroaltitude", "baro_altitude", "alt_baro", "elevation", "height"]);
    let (Some(time), Some(alt), true) = (time, alt, pair.is_some() || (lat.is_some() && lon.is_some())) else {
        bail!("the first line must name the columns time, latitude, longitude and altitude; add _ft or _m to altitude for its unit");
    };
    let h = &head[alt];
    // Flightradar24's export doesn't name the unit; any other table has to.
    let fr24 = pair.is_some() && find(&["callsign"]).is_some() && find(&["direction"]).is_some();
    let opensky = ["geoaltitude", "geo_altitude", "baroaltitude", "baro_altitude"];
    let metres = h.ends_with("_m") || h.contains("(m") || h.contains("[m") || opensky.contains(&h.as_str()) || matches!(h.as_str(), "elevation" | "height");
    let feet = h.ends_with("_ft") || h.contains("ft") || h.contains("feet") || fr24 || h.starts_with("alt_geom") || h.starts_with("alt_baro");
    ensure!(metres || feet, "\"{h}\" doesn't say whether it is in feet or metres; name the column altitude_ft or altitude_m");
    let unit = if metres { 1.0 } else { FT };
    let ellipsoid = ["geoaltitude", "geo_altitude", "alt_geom"].iter().any(|n| h.starts_with(n));
    let (who, icao) = (find(&["registration", "callsign", "flight"]), find(&["icao24", "icao", "hex"]));
    let (mut names, mut addresses, mut fixes) = (Vec::new(), Vec::new(), Vec::new());
    for row in r.records() {
        let row = row?;
        let num = |i: Option<usize>| row.get(i?)?.parse::<f64>().ok();
        let place = match pair {
            Some(p) => row.get(p).and_then(|s| s.split_once(',')).and_then(|(a, b)| Some((a.trim().parse().ok()?, b.trim().parse().ok()?))),
            None => num(lat).zip(num(lon)),
        };
        // Epoch seconds, or milliseconds.
        let t = row.get(time).and_then(|s| s.parse::<f64>().ok().map(|t| if t > 1e11 { t / 1000.0 } else { t }).or_else(|| when(s)));
        let (Some((lat, lon)), Some(t), Some(a)) = (place, t, num(Some(alt))) else { continue };
        // An empty cell says nothing about who this is.
        note(&mut addresses, icao.and_then(|i| parse_icao(row.get(i)?)));
        note(&mut names, who.and_then(|i| row.get(i)).filter(|s| !s.is_empty()).map(String::from));
        let below = if ellipsoid { geoid_undulation(lat, lon) } else { 0.0 };
        fixes.push(Fix { t, lat, lon, alt_m: a * unit - below });
    }
    // An address says who it is even when the call sign changes on the way.
    let several = addresses.len() > 1 || (addresses.is_empty() && names.len() > 1);
    ensure!(!several, "the table holds more than one aircraft; give a file with only one");
    Ok((names.into_iter().next(), addresses.pop(), fixes))
}

/// Adds `v` to what was seen; more than two are not needed to know that there are several.
fn note<T: PartialEq>(seen: &mut Vec<T>, v: Option<T>) {
    if let Some(v) = v.filter(|v| seen.len() < 2 && !seen.contains(v)) {
        seen.push(v);
    }
}

/// Adds the logs' aircraft to `tracks` and drops the public copy of the same flight, which would count as a second
/// aircraft that nobody heard. Says for each log whether it was in the air in `window`.
pub fn merge(tracks: &mut Vec<Track>, logs: &[FlightLog], window: (f64, f64)) -> Vec<bool> {
    let mut flew = Vec::with_capacity(logs.len());
    let mut own: Vec<Track> = Vec::new();
    for l in logs {
        let mine: Vec<&Track> = l.tracks.iter().filter(|t| t.t_end() >= window.0 && t.t_start() <= window.1).collect();
        let together = |t: &Track, m: &Track| t.t_end() >= m.t_start() && t.t_start() <= m.t_end();
        // A public copy that was elsewhere at the time stays: the log's clock may be wrong.
        tracks.retain(|t| !mine.iter().any(|m| same(t, m) || (t.icao24 == m.icao24 && together(t, m) && !elsewhere(t, m))));
        flew.push(!mine.is_empty());
        // Of two logs of one flight, the second adds only the times the first lacks.
        for m in mine {
            let mut parts = vec![m.clone()];
            for o in own.iter().filter(|o| together(o, m) && (o.icao24 == m.icao24 || same(o, m))) {
                parts = parts.into_iter().flat_map(|p| without(p, o.t_start(), o.t_end())).collect();
            }
            own.extend(parts);
        }
    }
    tracks.append(&mut own);
    flew
}

/// What `t` holds before `from` and after `to`.
fn without(t: Track, from: f64, to: f64) -> Vec<Track> {
    let part = |tail: &str, keep: &dyn Fn(f64) -> bool| {
        let points: Vec<_> = t.points.iter().filter(|p| keep(p.t)).copied().collect();
        (points.len() >= 2).then(|| Track { id: format!("{}{tail}", t.id), points, ..t.clone() })
    };
    [part("a", &|s| s < from), part("b", &|s| s > to)].into_iter().flatten().collect()
}

/// How far apart two aircraft were at the times `b` has a fix and `a` was in the air.
fn apart(a: &Track, b: &Track) -> Vec<f64> {
    b.points.iter().filter_map(|p| a.state_at(p.t).map(|s| (s.pos - p.pos).norm())).collect()
}

fn elsewhere(a: &Track, b: &Track) -> bool {
    let d = apart(a, b);
    d.len() >= SAME_FIXES && d.iter().all(|&d| d > ELSEWHERE_M)
}

fn same(a: &Track, b: &Track) -> bool {
    let (t0, t1) = (a.t_start().max(b.t_start()), a.t_end().min(b.t_end()));
    let far = b.points.iter().filter(|p| p.t >= t0 && p.t <= t1).map(|p| a.state_at(p.t).map_or(f64::INFINITY, |s| (s.pos - p.pos).norm()));
    let d: Vec<f64> = far.collect();
    d.len() >= SAME_FIXES && d.iter().all(|&d| d < SAME_M)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(l: &FlightLog, i: usize) -> (f64, f64, f64, f64) {
        let p = &l.tracks[0].points[i];
        let g = crate::geo::ecef_to_geodetic(p.pos);
        (p.t, g.lat_deg, g.lon_deg, g.h_ell_m - geoid_undulation(g.lat_deg, g.lon_deg))
    }
    fn near(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) {
        assert!((a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-6 && (a.2 - b.2).abs() < 1e-6 && (a.3 - b.3).abs() < 0.01, "{a:?} {b:?}");
    }
    const T: f64 = 1_788_873_300.0; // 2026-09-08T13:15:00Z

    #[test]
    fn reads_gpx_kml_and_tables_alike() {
        let gpx = r#"<?xml version="1.0"?><gpx><trk><name>N123AB</name><trkseg>
            <trkpt lat="40.5" lon="-83.2"><ele>500</ele><time>2026-09-08T13:15:00Z</time></trkpt>
            <trkpt lat="40.501" lon="-83.2"><ele>510</ele><time>2026-09-08T13:15:02Z</time></trkpt></trkseg></trk></gpx>"#;
        let kml = r#"<kml xmlns:gx="g"><Placemark><name>N123AB</name><gx:Track><when>2026-09-08T13:15:00.000Z</when><when>2026-09-08T13:15:02Z</when>
            <gx:coord>-83.2 40.5 500</gx:coord><gx:coord>-83.2 40.501 510</gx:coord></gx:Track></Placemark></kml>"#;
        let fr24 = "Timestamp,UTC,Callsign,Position,Altitude,Speed,Direction\n1788873300,2026-09-08T13:15:00Z,N123AB,\"40.5,-83.2\",1640.42,90,0\n1788873302,2026-09-08T13:15:02Z,N123AB,\"40.501,-83.2\",1673.228,90,0\n";
        let own = "time;latitude;longitude;altitude_m;registration\n2026-09-08T13:15:00Z;40.5;-83.2;500;N123AB\n2026-09-08T13:15:02Z;40.501;-83.2;510;N123AB\n";
        for s in [gpx, kml, fr24, own] {
            let l = read(s.as_bytes(), "x/log.txt", 0).unwrap();
            assert_eq!(l.name, "N123AB");
            near(at(&l, 0), (T, 40.5, -83.2, 500.0));
            near(at(&l, 1), (T + 2.0, 40.501, -83.2, 510.0));
            let v = l.tracks[0].points[0].vel.norm();
            assert!((v - 55.75).abs() < 0.3, "{v}");
        }
    }

    #[test]
    fn kml_times_outside_a_track_are_left_alone() {
        let track = |s: u32, lat: f64| format!("<Track><when>2026-09-08T13:15:0{s}Z</when><when>2026-09-08T13:15:0{}Z</when><coord>-83.2 {lat} 500</coord><coord>-83.2 {} 500</coord></Track>", s + 2, lat + 0.001);
        let kml = format!("<kml><TimeStamp><when>2026-09-08T10:00:00Z</when></TimeStamp>{}{}</kml>", track(0, 40.5), track(4, 40.502));
        assert_eq!(read(kml.as_bytes(), "a.kml", 0).unwrap().tracks[0].points.len(), 4);
    }

    #[test]
    fn says_what_is_wrong() {
        let err = |s: &str| read(s.as_bytes(), "a.csv", 0).unwrap_err().to_string();
        assert!(err("time,lat,lon,altitude\n1788873300,40,-83,1000\n").contains("feet or metres"));
        assert!(err("a,b\n1,2\n").contains("must name the columns"));
        assert!(err("<kml><LineString><coordinates>1,2,3</coordinates></LineString></kml>").contains("without times"));
        assert!(err("time,lat,lon,alt_ft\n1788873300,40,-83,1000\n1788873900,40.1,-83,1000\n").contains("60 s apart"));
        assert!(err("time,icao24,lat,lon,alt_ft\n1788873300,a00001,40,-83,1000\n1788873301,a00002,40.1,-83,1000\n").contains("more than one aircraft"));
        assert!(err("<kml><Track><when>2026-09-08T13:15:00Z</when></Track></kml>").contains("can't be paired"));
        assert!(err("{\"a\":1}").contains("not a readsb"));
    }

    #[test]
    fn speed_is_right_across_the_180th_meridian() {
        let l = read(b"time,lat,lon,alt_ft\n1788873300,0,179.999,1000\n1788873310,0,-179.999,1000\n", "a.csv", 0).unwrap();
        let v = l.tracks[0].points[0].vel.norm();
        assert!((v - 22.26).abs() < 0.1, "{v}");
    }

    #[test]
    fn two_aircraft_in_one_table_are_refused() {
        let table = |head: &str, row: &dyn Fn(usize) -> String| (0..20).fold(format!("time,lat,lon,alt_ft{head}\n"), |s, i| format!("{s}{},{}\n", T + i as f64, row(i)));
        let zigzag = table("", &|i| format!("{},-83.2,2000", 40.5 + (i % 2) as f64 * 0.1));
        assert!(read(zigzag.as_bytes(), "a.csv", 0).unwrap_err().to_string().contains("more than one aircraft"));
        let named = table(",registration", &|i| format!("40.5,-83.2,2000,N{}", i % 2));
        assert!(read(named.as_bytes(), "a.csv", 0).unwrap_err().to_string().contains("more than one aircraft"));
        let gaps = table(",icao24", &|i| format!("{},-83.2,2000,{}", 40.5 + i as f64 * 0.0005, if i % 3 == 1 { "a00001" } else { "" }));
        assert_eq!(read(gaps.as_bytes(), "a.csv", 0).unwrap().icao24, 0xa00001, "empty cells are not another aircraft");
        let one_bad = table("", &|i| format!("{},-83.2,2000", if i == 9 { 41.5 } else { 40.5 }));
        let l = read(one_bad.as_bytes(), "a.csv", 0).unwrap();
        assert_eq!((l.tracks.len(), l.tracks[0].points.len()), (1, 19), "one bad fix is left out");
        let left = |bad: &[usize]| {
            let t = table("", &|i| format!("{},-83.2,2000", if bad.contains(&i) { 41.5 } else { 40.5 }));
            read(t.as_bytes(), "a.csv", 0).unwrap().tracks.iter().map(|t| t.points.len()).collect::<Vec<_>>()
        };
        assert_eq!(left(&[9, 10]), [18], "two bad fixes in a row");
        assert_eq!(left(&[0, 1]), [18], "at the start");
        assert_eq!(left(&[3, 9, 15]), [17], "three single ones");
        let by = |step: f64, place: &dyn Fn(usize) -> (f64, f64)| {
            let row = |s, i: usize| format!("{s}{},{},{},2000\n", T + i as f64 * step, place(i).0, place(i).1);
            read((0..20).fold("time,lat,lon,alt_ft\n".to_string(), row).as_bytes(), "a.csv", 0).map(|l| l.tracks.iter().map(|t| t.points.len()).sum::<usize>())
        };
        assert_eq!(by(30.0, &|i| (if [3, 9, 15].contains(&i) { 40.6 } else { 40.5 }, -83.2)).unwrap(), 17, "slow ones too");
        assert_eq!(by(60.0, &|i| (40.5 + (i % 2) as f64 * 0.021, -83.2)).unwrap(), 20, "circling, with a fix each half turn");
        let around = (0..40).fold("time,lat,lon,alt_ft\n".to_string(), |s, i| format!("{s}{},{},-83.2,2000\n", T + i as f64, if i == 9 || i == 11 { 41.5 } else { 40.5 }));
        assert_eq!(read(around.as_bytes(), "a.csv", 0).unwrap().tracks[0].points.len(), 38, "the good fix between two bad ones stays");
        let slow = (0..20).fold("time,lat,lon,alt_ft\n".to_string(), |s, i| format!("{s}{},{},-83.2,2000\n", T + i as f64 * 30.0, 40.5 + (i % 2) as f64 * 0.1));
        assert!(read(slow.as_bytes(), "a.csv", 0).unwrap_err().to_string().contains("more than one aircraft"), "11 km apart, in turn every 30 s");
        let fast = table("", &|i| format!("{},-83.2,30000", 40.5 + i as f64 * 0.0045));
        assert_eq!(read(fast.as_bytes(), "a.csv", 0).unwrap().tracks[0].points.len(), 20, "500 m/s is a fast aircraft, not two");
        let renamed = table(",icao24,callsign", &|i| format!("{},-83.2,2000,a00001,{}", 40.5 + i as f64 * 0.0005, if i < 9 { "AB1" } else { "AB2" }));
        assert!(read(renamed.as_bytes(), "a.csv", 0).is_ok(), "one address, two call signs");
        let late = table(",icao24,callsign", &|i| format!("{},-83.2,2000,{},{}", 40.5 + i as f64 * 0.0005, if i < 12 { "" } else { "a00001" }, if i < 9 { "AB1" } else { "AB2" }));
        assert!(read(late.as_bytes(), "a.csv", 0).is_ok(), "also when the address comes later");
        let high = table("", &|i| format!("40.5,-83.2,{}", if i == 9 { 2e9 } else { 2000.0 }));
        assert_eq!(read(high.as_bytes(), "a.csv", 0).unwrap().tracks[0].points.len(), 19);
    }

    #[test]
    fn heights_need_a_unit_and_a_datum() {
        let row = "\n1788873300,\"40.5,-83.2\",500\n1788873302,\"40.501,-83.2\",500\n";
        assert!(read(format!("time,position,altitude{row}").as_bytes(), "a.csv", 0).unwrap_err().to_string().contains("feet or metres"));
        let alt = |h: &str| at(&read(format!("time,position,{h}{row}").as_bytes(), "a.csv", 0).unwrap(), 0).3;
        assert!((alt("altitude_m") - 500.0).abs() < 0.01);
        let geoid = geoid_undulation(40.5, -83.2);
        assert!((alt("geo_altitude") - (500.0 - geoid)).abs() < 0.01);
        assert!((alt("alt_geom (ft)") - (500.0 * FT - geoid)).abs() < 0.01);
        assert!((alt("baro_altitude") - 500.0).abs() < 0.01);
    }

    #[test]
    fn replaces_the_public_copy_of_the_same_flight() {
        let rows = |dlat: f64| (0..20).fold("time,lat,lon,alt_ft\n".to_string(), |s, i| format!("{s}{},{},-83.2,2000\n", T + i as f64 * 2.0, 40.5 + dlat + i as f64 * 0.001));
        let log = read(rows(0.0).as_bytes(), "mine.csv", 0).unwrap();
        let mut public = read(rows(0.001).as_bytes(), "a.csv", 7).unwrap().tracks;
        public.extend(read(rows(0.02).as_bytes(), "b.csv", 8).unwrap().tracks);
        assert_eq!(merge(&mut public, std::slice::from_ref(&log), (T, T + 10.0)), [true]);
        assert_eq!(public.iter().map(|t| t.icao24 & 0xff).collect::<Vec<_>>(), [8, 0]);
        assert_eq!(merge(&mut public, &[log], (T + 900.0, T + 910.0)), [false]);
        assert_eq!(public.len(), 2, "outside its own time a log adds nothing");
        let part = |from: usize, nth| {
            let row = |s, i: usize| format!("{s}{},a00001,{},-83.2,2000\n", T + i as f64 * 2.0, 40.5 + i as f64 * 0.001);
            read((from..from + 10).fold("time,icao24,lat,lon,alt_ft\n".to_string(), row).as_bytes(), "p.csv", nth).unwrap()
        };
        let mut both = Vec::new();
        merge(&mut both, &[part(0, 0), part(200, 1)], (T, T + 900.0));
        assert_eq!(both.len(), 2, "two logs of one aircraft at different times are both kept");
        assert_ne!(both[0].id, both[1].id);
        let mut both = Vec::new();
        merge(&mut both, &[part(0, 0), part(5, 1)], (T, T + 900.0));
        let times: Vec<Vec<f64>> = both.iter().map(|t| t.points.iter().map(|p| (p.t - T) / 2.0).collect()).collect();
        assert_eq!(times, [(0..10).map(f64::from).collect::<Vec<_>>(), (10..15).map(f64::from).collect()], "the second adds what the first lacks");
        assert_ne!(both[0].id, both[1].id);
        // The public copy of the same aircraft, far from where a log with a wrong clock puts it.
        let mut public = part(0, 0).tracks;
        for q in &mut public[0].points {
            q.pos.x += 30_000.0;
        }
        merge(&mut public, &[part(0, 1)], (T, T + 900.0));
        assert_eq!(public.len(), 2);
    }
}
