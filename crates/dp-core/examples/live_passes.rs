//! How often "a plane will pass you" comes true, from a logged day: at random places and times, every propeller plane that
//! would pass within `NEAR_M` if it flew straight on is checked against what it then did.
//!
//!     cargo run --release -p dp-core --example live_passes -- <cache>/adsb/store 2026-12-20 [places]

use dp_core::adsb::{TrackQuery, load_tracks};
use dp_core::app::live::{AHEAD_S, Moving, NEAR_M, closest};
use dp_core::geo::{Geodetic, ecef_to_geodetic, east_north, geodetic_to_ecef};
use dp_core::track::{EngineClass, Track};

/// Seconds ahead when named, passed within `NEAR_M`, within twice that, seconds early or late.
type Named = (f64, bool, bool, f64);

fn moving(t: &Track, at: f64) -> Option<(Moving, f64)> {
    let s = t.state_at(at)?;
    let g = ecef_to_geodetic(s.pos);
    let (e, n) = east_north(g.lat_deg, g.lon_deg);
    let (ve, vn) = (s.vel.dot(e), s.vel.dot(n));
    Some((Moving { lat: g.lat_deg, lon: g.lon_deg, speed: ve.hypot(vn), course: ve.atan2(vn).to_degrees() }, g.h_ell_m))
}

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let day0 = dp_core::app::when::parse_start(&format!("{}T00:00Z", a[1]))?.t;
    let places: usize = a.get(2).map_or(Ok(200), |n| n.parse())?;
    let mut seen: Vec<Named> = Vec::new();
    let mut x = 88_172_645_463_325_252_u64;
    let mut rnd = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut tried = 0;
    while tried < places {
        let now = day0 + 3600.0 * (15.0 + 9.0 * rnd());
        let (lat, lon) = (30.0 + 15.0 * rnd(), -120.0 + 45.0 * rnd());
        let b = (lat - 0.4, lon - 0.5, lat + 0.4, lon + 0.5);
        let q = TrackQuery { t_start: now - 30.0, t_end: now + 2.0 * AHEAD_S, bbox: Some(b), max_alt_m: Some(2500.0), exclude_engines: vec![] };
        let tracks: Vec<Track> = load_tracks(a[0].as_ref(), &q)?.into_iter().filter(|t| matches!(t.engine, EngineClass::Piston | EngineClass::Turboprop | EngineClass::Helicopter)).collect();
        // Somewhere people and planes are: near a plane, but not chosen by where it goes.
        let Some((m, _)) = tracks.first().and_then(|t| moving(t, now)) else { continue };
        tried += 1;
        let (lat, lon) = (m.lat + 0.16 * (rnd() - 0.5), m.lon + 0.2 * (rnd() - 0.5));
        let here = geodetic_to_ecef(Geodetic { lat_deg: lat, lon_deg: lon, h_ell_m: 0.0 });
        let (e, n) = east_north(lat, lon);
        for t in &tracks {
            let Some((m, h)) = moving(t, now) else { continue };
            let (ahead, d) = closest(&m, lat, lon);
            if !(0.0..=AHEAD_S).contains(&ahead) || d > NEAR_M || h > 2500.0 {
                continue;
            }
            let real = (0..(2.0 * AHEAD_S) as usize).filter_map(|i| t.state_at(now + i as f64).map(|s| (i as f64, (s.pos - here).dot(e).hypot((s.pos - here).dot(n))))).min_by(|a, b| a.1.total_cmp(&b.1));
            let (at, r) = real.unwrap_or((0.0, f64::INFINITY));
            seen.push((ahead, r <= NEAR_M, r <= 2.0 * NEAR_M, at - ahead));
        }
    }
    println!("{places} places, {} passes named", seen.len());
    for (lo, hi) in [(0.0, 60.0), (60.0, 120.0), (120.0, 180.0), (180.0, 300.0)] {
        let v: Vec<_> = seen.iter().filter(|s| s.0 >= lo && s.0 < hi).collect();
        let share = |f: &dyn Fn(&&&Named) -> bool| 100.0 * v.iter().filter(f).count() as f64 / v.len().max(1) as f64;
        let mut off: Vec<f64> = v.iter().filter(|s| s.1).map(|s| s.3.abs()).collect();
        off.sort_by(f64::total_cmp);
        let p = |q: f64| off.get((q * (off.len().max(1) - 1) as f64) as usize).copied().unwrap_or(f64::NAN);
        println!("{lo:>3}-{hi:<3} s ahead: n {:>4}, came within {:.1} km {:>3.0} %, {:.1} km {:>3.0} %, time off median {:.0} s, p90 {:.0} s", v.len(), NEAR_M / 1e3, share(&|s| s.1), NEAR_M / 500.0, share(&|s| s.2), p(0.5), p(0.9));
    }
    Ok(())
}
