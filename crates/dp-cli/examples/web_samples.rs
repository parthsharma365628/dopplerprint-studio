//! Builds the site's bundled example results: real ADS-B (the test fixture's C172 over Marion, OH), engine sound
//! synthesised by `sim` for a microphone on the ground, then the unmodified locate pipeline.
//!
//! `cargo run --release -p dp-cli --example web_samples -- <out dir> [<cache dir>]`
//!
//! With a cache directory, also keeps the example day there, so the whole site can be tried offline:
//! `dopplerprint serve --cache <cache dir> --allow-download false`

#[path = "../../dp-core/tests/common/locate_fixture.rs"]
#[allow(dead_code)]
mod locate_fixture;

use dp_core::app::{self, LocateRequest, QuietUi};
use locate_fixture::{Fixture, Setup};

fn copy_dir(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let dst = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &dst)?;
        } else {
            std::fs::copy(e.path(), &dst)?;
        }
    }
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let out = std::path::PathBuf::from(std::env::args().nth(1).expect("output directory"));
    // Two legs of the flight, then one leg with a start time an hour out.
    for (name, setup, clock_error_s) in [
        ("two-passes", Setup { t_start: 1_788_873_325.0, duration_s: 270.0, mic: Some((40.5030, -83.2010)) }, 25.0),
        ("one-pass", Setup::default(), 12.0),
        ("wrong-hour", Setup::default(), 1800.0),
    ] {
        let fx = Fixture::with(&setup);
        let dir = out.join(name);
        std::fs::create_dir_all(&dir)?;
        std::fs::copy(&fx.audio, dir.join("recording.wav"))?;
        let near = format!("{:.4},{:.4},4", fx.obs.0 + 0.012, fx.obs.1 - 0.011);
        let req = LocateRequest {
            audio: dir.join("recording.wav"),
            start: Some(locate_fixture::local_edt(fx.start + clock_error_s)),
            start_tolerance: Some("60s".into()),
            near: Some(near),
            cache: Some(fx.cache.clone()),
            out: Some(dir.clone()),
            offline: true,
            ..LocateRequest::default()
        };
        let rep = app::locate(&req, &QuietUi)?;
        if let Some(keep) = std::env::args().nth(2) {
            copy_dir(&fx.cache, keep.as_ref())?;
        }
        std::fs::write(dir.join("result.json"), serde_json::to_vec_pretty(&rep)?)?;
        let truth = serde_json::json!({ "lat": fx.obs.0, "lon": fx.obs.1, "start_unix": fx.start });
        std::fs::write(dir.join("truth.json"), truth.to_string())?;
        println!("{name}: {:?} {:?} truth {truth}", rep.status, rep.location.map(|l| (l.lat, l.lon)));
    }
    Ok(())
}
