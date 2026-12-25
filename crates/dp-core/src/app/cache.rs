//! The user cache: `--cache`, else `$DOPPLERPRINT_CACHE`, else `$XDG_CACHE_HOME/dopplerprint`, else
//! `~/.cache/dopplerprint`, else `%LOCALAPPDATA%\dopplerprint`. Layout: docs/USAGE.md#cache.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use super::NeedsInput;

/// Left free for the results and for everything else that runs on the computer.
const SPARE: u64 = 300_000_000;

#[derive(Clone, Debug)]
pub struct Cache {
    pub root: PathBuf,
}

impl Cache {
    pub fn resolve(explicit: Option<&Path>) -> Result<Cache> {
        let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        let root = explicit
            .map(Path::to_path_buf)
            .or_else(|| env("DOPPLERPRINT_CACHE"))
            .or_else(|| env("XDG_CACHE_HOME").map(|p| p.join("dopplerprint")))
            .or_else(|| env("HOME").map(|p| p.join(".cache/dopplerprint")))
            .or_else(|| env("LOCALAPPDATA").map(|p| p.join("dopplerprint")))
            .context("no cache directory: pass --cache DIR or set DOPPLERPRINT_CACHE")?;
        Ok(Cache { root })
    }

    pub fn store(&self) -> PathBuf {
        self.root.join("adsb/store")
    }

    pub fn raw(&self) -> PathBuf {
        self.root.join("adsb/raw")
    }

    pub fn typedb(&self) -> PathBuf {
        self.root.join("typedb")
    }

    pub fn dem_dir(&self) -> PathBuf {
        self.root.join("dem")
    }

    pub fn weather_dir(&self) -> PathBuf {
        self.root.join("weather")
    }

    pub fn geocode_file(&self) -> PathBuf {
        self.root.join("geocode.json")
    }

    pub fn has_day(&self, date: &str) -> bool {
        crate::adsb::manifest::day_whole(&crate::adsb::manifest::day_dir(&self.store(), date))
    }

    /// Room left on the disk the cache is on; `None` where the system doesn't say.
    pub fn free_bytes(&self) -> Option<u64> {
        // The folder itself may still have to be made.
        self.root.ancestors().find_map(|p| fs4::available_space(if p.as_os_str().is_empty() { Path::new(".") } else { p }).ok())
    }

    /// Refuses, before anything is downloaded, what the disk has no room for.
    pub fn room(&self, need: u64) -> Result<(), NeedsInput> {
        match self.free_bytes().filter(|free| *free < need.saturating_add(SPARE)) {
            None => Ok(()),
            Some(free) => Err(NeedsInput(format!(
                "The disk doesn't have enough room: the flight data needs about {:.1} GB and {:.1} GB are free where {} is. Free some, then search again.",
                gb(need + SPARE),
                gb(free),
                self.root.display()
            ))),
        }
    }

    /// Total bytes under the cache root (0 if it doesn't exist yet).
    pub fn size_bytes(&self) -> u64 {
        dir_size(&self.root)
    }
}

fn dir_size(p: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(p) else { return 0 };
    rd.filter_map(|e| e.ok())
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map_or(0, |m| m.len()),
            _ => 0,
        })
        .sum()
}

pub fn gb(bytes: u64) -> f64 {
    bytes as f64 / 1e9
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_download_the_disk_has_no_room_for_is_refused_first() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache { root: dir.path().join("not/made/yet") };
        assert!(cache.free_bytes().is_some_and(|b| b > 0));
        assert!(cache.room(u64::MAX / 2).unwrap_err().0.contains("enough room"));
        assert!(!cache.root.exists());
    }
}
