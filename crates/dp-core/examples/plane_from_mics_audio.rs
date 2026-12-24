//! The whole chain on made-up sound: renders what three microphones hear with `sim`, traces the engine note with the app's
//! own tracker, and solves. `cargo run --release -p dp-core --example plane_from_mics_audio -- [passes] [seed]`.

use dp_core::array::simulate::Path;
use dp_core::array::{Curve, Flight, Outcome, Recording, Trust, solve::locate};
use dp_core::audio::Audio;
use dp_core::events::{DiscoverConfig, discover_audio};
use dp_core::sim::{noise::Pcg, render_toml};

const MIDDLE_S: f64 = 90.0;

fn sound(p: &Path, f0: f64, mic: [f64; 2], seed: u64) -> anyhow::Result<Audio> {
    let (s, c) = p.heading_deg.to_radians().sin_cos();
    let (aside, along) = (p.offset_m + mic[0] * c - mic[1] * s, mic[0] * s + mic[1] * c);
    let r = render_toml(&format!(
        "seed = {seed}\nsample_rate = 4000\nduration_s = {}\nstart_unix = 1725827400.0\n\
         [observer]\nlat_deg = 40.0\nlon_deg = -100.0\nh_ell_m = 300.0\nmic_height_m = 1.5\n\
         [ground]\nreflection = 0.6\n[noise]\nsnr_db = 30.0\nred_db = 15.0\n\
         [[aircraft]]\nid = \"a\"\n[aircraft.source]\nf0 = {f0}\nharmonics = [1.0, 0.8, 0.6, 0.4, 0.3]\njitter_frac = 0.0008\n\
         [aircraft.straight]\nheading_deg = {}\nspeed_mps = {}\nalt_agl_m = {}\ncpa_offset_m = {aside}\ncpa_time_s = {}\n",
        2.0 * MIDDLE_S, p.heading_deg, p.speed, p.height_m, MIDDLE_S + along / p.speed
    ))?;
    Ok(Audio { samples: r.samples, sample_rate: r.sample_rate })
}

/// Middle of each second of the strongest tone and its rest note, as the fundamental the tracker chose.
fn trace(a: &Audio) -> (Curve, f64) {
    let events = discover_audio(a, &DiscoverConfig::default());
    let mut out = Curve::default();
    let Some(e) = events.iter().max_by(|a, b| a.snr.total_cmp(&b.snr)) else { return (out, 1.0) };
    let h = f64::from(e.ridge_harmonic.max(1));
    for s in 0..(2.0 * MIDDLE_S) as usize {
        let mut v: Vec<(f64, f64)> = e.ridge.t.iter().zip(&e.ridge.f_hz).filter(|(t, _)| **t as usize == s).map(|(t, f)| (*f, *t)).collect();
        if v.is_empty() {
            continue;
        }
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (f, t) = v[v.len() / 2];
        out.t.push(t);
        out.f_hz.push(f / h);
    }
    (out, e.fit.best.f0 / h)
}

/// The tracker may take another harmonic for the fundamental: brings a curve of rest note `f` to `to` by a ratio of small
/// numbers.
fn ratio(f: f64, to: f64) -> f64 {
    let ratios = (1..=6).flat_map(|p| (1..=6).map(move |q| f64::from(p) / f64::from(q)));
    ratios.min_by(|a, b| (a * f / to).ln().abs().total_cmp(&(b * f / to).ln().abs())).unwrap_or(1.0)
}

fn main() -> anyhow::Result<()> {
    let arg = |i: usize, d: u64| std::env::args().nth(i).and_then(|a| a.parse().ok()).unwrap_or(d);
    println!("| Pass | Speed m/s, height m, aside m | Points traced | Verdict | Place m (90 % reach) | Height m (± 90 %) | Speed m/s | Heading ° |\n|---|---|---|---|---|---|---|---|");
    for i in 0..arg(1, 10) {
        let mut rng = Pcg::new(arg(2, 1) * 1000 + i);
        let mut spin = |lo: f64, hi: f64| lo + (hi - lo) * rng.uniform();
        let p = Path {
            speed: spin(40.0, 90.0), heading_deg: spin(0.0, 360.0), height_m: 200.0 * 10f64.powf(spin(0.0, 0.9)), offset_m: spin(-1500.0, 1500.0),
            climb_mps: 0.0, turn_dps: 0.0, turn_from: 0.0,
        };
        let (f0, side) = (spin(60.0, 110.0), spin(600.0, 1200.0));
        let mics = [[-0.5 * side, -0.4 * side], [0.5 * side, -0.4 * side], [0.1 * side, 0.6 * side]];
        let traced = std::thread::scope(|s| {
            let jobs = mics.map(|m| s.spawn(move || sound(&p, f0, m, 100 + i).map(|a| trace(&a))));
            jobs.into_iter().map(|j| j.join().unwrap()).collect::<anyhow::Result<Vec<_>>>()
        })?;
        let first = traced[0].1;
        let curves: Vec<Curve> = traced
            .into_iter()
            .map(|(mut c, f)| {
                let r = ratio(f, first);
                c.f_hz.iter_mut().for_each(|v| *v *= r);
                c
            })
            .collect();
        let points: Vec<String> = curves.iter().map(|c| c.t.len().to_string()).collect();
        let rec = Recording { mics: mics.iter().map(|m| [m[0], m[1], 1.5]).collect(), curves, lags: vec![] };
        let (verdict, f): (String, Option<Flight>) = match locate(&rec, &Trust::default()) {
            Outcome::Located(f) => ("one".into(), Some(f)),
            Outcome::Several(f) => (format!("{} alternatives", f.len()), f.first().copied()),
            Outcome::CantTell(w, f) => (format!("can't tell: {w:?}"), f.first().copied()),
        };
        let found = f.map_or("– | – | – | –".into(), |f| {
            let at = p.at(f.t - MIDDLE_S);
            let turn = (f.heading_deg() - p.heading_deg + 540.0).rem_euclid(360.0) - 180.0;
            format!(
                "{:.0} ({:.0}) | {:.0} (± {:.0}) | {:.1} | {:.1} |",
                (f.east_m - at[0]).hypot(f.north_m - at[1]), f.reach_m(), (f.height_m - at[2]).abs(), f.height_reach_m(), (f.speed() - p.speed).abs(), turn.abs()
            )
        });
        println!("| {} | {:.0}, {:.0}, {:.0} | {} | {verdict} | {found}", i + 1, p.speed, p.height_m, p.offset_m.abs(), points.join(" / "));
    }
    Ok(())
}
