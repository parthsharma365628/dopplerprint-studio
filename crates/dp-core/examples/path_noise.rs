//! How well logged paths explain tones traced in recordings made at a known place and time, with and without `track::smooth`.
//! `cargo run --release -p dp-core --example path_noise -- STORE CASES`, one case a line, tab separated:
//! name, start (UNIX s), latitude, longitude, height (m), ICAO address (hex), `discover --out` file.
//! First line printed per setting: how surprising the logged points themselves are (lower is better); no sound is used there.

use dp_core::adsb::{LoadOptions, TrackQuery, load_tracks_with};
use dp_core::events::Event;
use dp_core::geo::{Geodetic, geodetic_to_ecef};
use dp_core::physics::{Atmosphere, emission};
use dp_core::track::{Track, smooth::{Noise, smooth}};

const OFFSETS: i32 = 30;

/// Root mean square misfit (% of pitch) at the best start-time offset within 3 s.
fn misfit(tr: &Track, ev: &Event, start: f64, obs: dp_core::geo::Vec3) -> f64 {
    let atm = Atmosphere::default();
    (-OFFSETS..=OFFSETS).map(|k| {
        let t: Vec<f64> = ev.ridge.t.iter().map(|t| start + t + f64::from(k) * 0.1).collect();
        let mut r: Vec<f64> = emission::emissions(tr, obs, &t, &atm).zip(&ev.ridge.f_hz).filter_map(|(e, f)| Some(f.ln() - e?.factor.ln())).collect();
        if r.len() * 10 < t.len() * 9 { return f64::INFINITY; }
        let m = r.iter().sum::<f64>() / r.len() as f64;
        r.iter_mut().for_each(|x| *x = (*x - m).powi(2));
        100.0 * (r.iter().sum::<f64>() / r.len() as f64).sqrt()
    }).fold(f64::INFINITY, f64::min)
}

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let mut cases = Vec::new();
    for l in std::fs::read_to_string(&a[2])?.lines() {
        let c: Vec<&str> = l.split('\t').collect();
        let n = |i: usize| c[i].parse::<f64>().unwrap();
        let (start, lat, lon) = (n(1), n(2), n(3));
        let q = TrackQuery { t_start: start - 120.0, t_end: start + 300.0, bbox: Some((lat - 0.15, lon - 0.2, lat + 0.15, lon + 0.2)), max_alt_m: None, exclude_engines: vec![] };
        let icao = u32::from_str_radix(c[5], 16)?;
        let evs: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(c[6])?)?;
        let evs: Vec<Event> = serde_json::from_value(evs.get("events").cloned().unwrap_or(evs))?;
        let obs = geodetic_to_ecef(Geodetic { lat_deg: lat, lon_deg: lon, h_ell_m: n(4) - 32.0 });
        cases.push((c[0].to_string(), start, obs, icao, evs, load_tracks_with(a[1].as_ref(), &q, &LoadOptions { as_logged: true, ..LoadOptions::default() })?));
    }
    let mut set: Vec<Option<Noise>> = vec![None];
    let mut around = |pos_m, vel_mps, turn| set.push(Some(Noise { pos_m, vel_mps, turn }));
    for pos_m in [2.0, 4.0, 8.0] { around(pos_m, 1.0, 3.0); }
    for vel_mps in [0.5, 2.0] { around(4.0, vel_mps, 3.0); }
    for turn in [0.3, 1.0, 10.0] { around(4.0, 1.0, turn); }
    for n in set {
        let (mut all, mut nll) = (Vec::new(), Vec::new());
        for (name, start, obs, icao, evs, tracks) in &cases {
            let mut best = f64::INFINITY;
            for t in tracks {
                let mut t = t.clone();
                if let Some(n) = &n { nll.extend(smooth(&mut t.points, n)); }
                if t.icao24 == *icao { best = evs.iter().map(|e| misfit(&t, e, *start, *obs)).fold(best, f64::min); }
            }
            all.push((name.clone(), best));
        }
        nll.sort_by(f64::total_cmp);
        let q = |p: f64| nll.get((nll.len() as f64 * p) as usize).copied().unwrap_or(f64::NAN);
        let mean = nll.iter().map(|x| x.min(40.0)).sum::<f64>() / nll.len() as f64;
        let mut v: Vec<f64> = all.iter().map(|x| x.1).filter(|x| x.is_finite()).collect();
        v.sort_by(f64::total_cmp);
        println!("{n:?}: log mean {mean:.2} median {:.2} 90% {:.2}; tones n {} median {:.3} mean {:.3} 80% {:.3}", q(0.5), q(0.9), v.len(), v[v.len() / 2], v.iter().sum::<f64>() / v.len() as f64, v[v.len() * 4 / 5]);
        if std::env::var("EACH").is_ok() { for (n, x) in &all { println!("  {n} {x:.2}"); } }
    }
    Ok(())
}
