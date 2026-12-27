//! The whole chain on made-up sound: renders what each microphone records with `sim`, a clap at the start included, and hands it
//! to `app::plane` as the site does. `cargo run --release -p dp-core --example plane_from_mics_audio -- [passes] [seed]
//! [clap|times] [microphones] [folder]`. With a folder, the recordings and answer of each pass are written there.

use dp_core::app::plane::{Clocks, Mic, find};
use dp_core::array::simulate::Path;
use dp_core::audio::Audio;
use dp_core::geo::radii_of_curvature;
use dp_core::sim::{noise::Pcg, render_toml};
use serde_json::{Value, json};

/// Length of the first recording, and when the aircraft is nearest the middle of the microphones in it.
const LONG_S: f64 = 150.0;
const MIDDLE_S: f64 = 80.0;
const CLAP_S: f64 = 4.0;
const ORIGIN: (f64, f64) = (40.4246, -83.2120);

/// What a recorder at `mic` hears that was started `early` seconds before the first one.
fn sound(p: &Path, f0: f64, mic: [f64; 2], early: f64, seed: u64) -> anyhow::Result<Audio> {
    let (s, c) = p.heading_deg.to_radians().sin_cos();
    let (aside, along) = (p.offset_m + mic[0] * c - mic[1] * s, mic[0] * s + mic[1] * c);
    let mut r = render_toml(&format!(
        "seed = {seed}\nsample_rate = 4000\nduration_s = {}\nstart_unix = 1725827400.0\n\
         [observer]\nlat_deg = 40.0\nlon_deg = -100.0\nh_ell_m = 300.0\nmic_height_m = 1.5\n\
         [ground]\nreflection = 0.6\n[noise]\nsnr_db = 30.0\nred_db = 15.0\n\
         [[aircraft]]\nid = \"a\"\n[aircraft.source]\nf0 = {f0}\nharmonics = [1.0, 0.8, 0.6, 0.4, 0.3]\njitter_frac = 0.0008\n\
         [aircraft.straight]\nheading_deg = {}\nspeed_mps = {}\nalt_agl_m = {}\ncpa_offset_m = {aside}\ncpa_time_s = {}\n",
        LONG_S + early, p.heading_deg, p.speed, p.height_m, MIDDLE_S + early + along / p.speed
    ))?;
    let (mut rng, fs) = (Pcg::new(seed + 77), f64::from(r.sample_rate));
    let at = ((CLAP_S + early) * fs).round() as usize;
    for k in 0..(0.08 * fs) as usize {
        r.samples[at + k] = (r.samples[at + k] + 0.8 * rng.gauss() as f32 * (-(k as f64) / (0.012 * fs)).exp() as f32).clamp(-1.0, 1.0);
    }
    Ok(Audio { samples: r.samples, sample_rate: r.sample_rate })
}

/// Metres east and north of the origin.
fn metres(p: &Value) -> [f64; 2] {
    let (m, n) = radii_of_curvature(ORIGIN.0);
    [(p[0].as_f64().unwrap() - ORIGIN.1).to_radians() * n * ORIGIN.0.to_radians().cos(), (p[1].as_f64().unwrap() - ORIGIN.0).to_radians() * m]
}

fn main() -> anyhow::Result<()> {
    let arg = |i: usize| std::env::args().nth(i);
    let count = |i: usize, d: u64| arg(i).and_then(|a| a.parse().ok()).unwrap_or(d);
    let clocks = if arg(3).as_deref() == Some("times") { Clocks::Times } else { Clocks::Clap };
    let n = count(4, 3) as usize;
    println!("| Pass | Speed m/s, height m, aside m | Verdict | Place m (90 % reach) | Height m (± 90 %) | Speed m/s | Heading ° |\n|---|---|---|---|---|---|---|");
    for i in 0..count(1, 10) {
        let mut rng = Pcg::new(count(2, 1) * 1000 + i);
        let mut spin = |lo: f64, hi: f64| lo + (hi - lo) * rng.uniform();
        let p = Path {
            speed: spin(40.0, 90.0), heading_deg: spin(0.0, 360.0), height_m: 200.0 * 10f64.powf(spin(0.0, 0.9)), offset_m: spin(-1500.0, 1500.0),
            climb_mps: 0.0, turn_dps: 0.0, turn_from: 0.0,
        };
        let (f0, side) = (spin(60.0, 110.0), spin(600.0, 1200.0));
        let places = [[-0.5 * side, -0.4 * side], [0.5 * side, -0.4 * side], [0.1 * side, 0.6 * side]];
        let early = [0.0, spin(-3.0, 9.0), spin(-3.0, 9.0)];
        let (m, e) = radii_of_curvature(ORIGIN.0);
        let mut mics = vec![];
        for (j, at) in places.iter().take(n).enumerate() {
            let audio = sound(&p, f0, *at, early[j], 100 + 10 * i + j as u64)?;
            // The clap is marked by ear, the start read off a clock that is half a second out.
            let at_s = if clocks == Clocks::Clap { CLAP_S + early[j] + spin(-0.8, 0.8) } else { 36_000.0 - early[j] + 0.5 * Pcg::new(i * 10 + j as u64).gauss() };
            mics.push(Mic { name: format!("mic-{}.wav", j + 1), audio, lat: ORIGIN.0 + (at[1] / m).to_degrees(), lon: ORIGIN.1 + (at[0] / (e * ORIGIN.0.to_radians().cos())).to_degrees(), at_s });
        }
        let r = find(&mics, clocks)?;
        // Of several flights the nearest counts.
        let near = r["flights"].as_array().unwrap().iter().map(|f| {
            let t = f["at_s"].as_f64().unwrap();
            let (times, track) = (f["times"].as_array().unwrap(), f["track"].as_array().unwrap());
            let k = times.iter().position(|x| x.as_f64().unwrap() >= t).unwrap_or(times.len() - 1);
            let (at, true_at) = (metres(&track[k]), p.at(times[k].as_f64().unwrap() - MIDDLE_S));
            ((at[0] - true_at[0]).hypot(at[1] - true_at[1]), f)
        }).min_by(|a, b| a.0.total_cmp(&b.0));
        let row = near.as_ref().map_or("– | – | – | –".into(), |(off, f)| {
            let g = |k: &str| f[k].as_f64().unwrap_or(f64::NAN);
            let turn = (g("heading_deg") - p.heading_deg + 540.0).rem_euclid(360.0) - 180.0;
            format!("{off:.0} ({:.0}) | {:.0} (± {:.0}) | {:.1} | {:.1}", g("reach_m"), (g("height_m") - p.height_m).abs(), g("height_pm"), (g("speed_mps") - p.speed).abs(), turn.abs())
        });
        println!("| {} | {:.0}, {:.0}, {:.0} | {} {} | {row} |", i + 1, p.speed, p.height_m, p.offset_m.abs(), r["status"].as_str().unwrap(), r["flights"].as_array().unwrap().len());
        if let Some(dir) = arg(5) {
            let dir = std::path::Path::new(&dir).join((i + 1).to_string());
            std::fs::create_dir_all(&dir)?;
            for m in &mics {
                let spec = hound::WavSpec { channels: 1, sample_rate: m.audio.sample_rate, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
                let mut w = hound::WavWriter::create(dir.join(&m.name), spec)?;
                m.audio.samples.iter().try_for_each(|x| w.write_sample((x.clamp(-1.0, 1.0) * 32767.0) as i16))?;
                w.finalize()?;
            }
            let example = json!({ "speed_mps": p.speed, "heading_deg": p.heading_deg.round(), "height_m": p.height_m, "off_m": near.map(|n| n.0) });
            let form = mics.iter().map(|m| json!({ "name": m.name, "lat": m.lat, "lon": m.lon, "at_s": m.at_s })).collect::<Vec<_>>();
            std::fs::write(dir.join("plane.json"), json!({ "result": r, "example": example, "form": form }).to_string())?;
        }
    }
    Ok(())
}
