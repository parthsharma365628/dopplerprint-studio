//! A quick look at a recording before any search or download: the time its metadata gives, and whether a plane
//! that could place it is heard.

use std::path::Path;

use anyhow::Result;

use super::filetime::{FileTime, recording_time, wall_clock};
use super::inputs::to_come;
use super::run::no_passes;
use super::tracing::{Heard, Tuning};
use crate::events::{Event, noisy, select, usable};

/// Whether the recording has what a search needs. It is no promise of an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// At least one pass the search can use.
    Usable,
    /// A tone falls in pitch, but not much like an aircraft going by.
    Doubtful,
    /// Nothing to search with.
    Nothing,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Look {
    pub duration_s: f64,
    pub verdict: Verdict,
    /// When each usable pass is closest, seconds into the recording.
    pub passes_s: Vec<f64>,
    /// Noise nearly hides those passes, so it may change an answer.
    pub noisy: bool,
    /// Why there is nothing to search with.
    pub why: Option<String>,
}

/// Listens the way a search does, with the usual settings and at most `max_events` passes.
pub fn listen(path: &Path, max_events: usize) -> Result<Look> {
    let h = Heard::load(path, &Tuning::default())?;
    let events = &h.found;
    let passes: Vec<&Event> = select(events, max_events).into_iter().map(|i| &events[i]).filter(|e| usable(e)).collect();
    let passes_s: Vec<f64> = passes.iter().map(|e| e.fit.best.t_cpa_arrive.clamp(0.0, h.audio.duration_s())).collect();
    let noisy = !passes.is_empty() && (h.again || noisy(passes));
    let verdict = match (events.is_empty(), passes_s.is_empty()) {
        (true, _) => Verdict::Nothing,
        (_, true) => Verdict::Doubtful,
        _ => Verdict::Usable,
    };
    Ok(Look { duration_s: h.audio.duration_s(), verdict, passes_s, noisy, why: events.is_empty().then(|| no_passes(&h.audio)) })
}

/// When the file's own metadata says it was made.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Saved {
    /// UNIX seconds, when the metadata has a time zone.
    pub t: Option<f64>,
    /// What the clock showed, `2026-05-14T10:02:00`, when it has none.
    pub wall: Option<String>,
    /// Whether it is known to be the start. Otherwise it can be the start or the end.
    pub is_start: bool,
}

pub fn saved(path: &Path) -> Option<Saved> {
    match recording_time(path) {
        // The clock that wrote it was wrong, and a search turns it down.
        FileTime::Found(t, _) | FileTime::Started(t, _) if to_come(t) => None,
        FileTime::Found(t, _) => Some(Saved { t: Some(t), wall: None, is_start: false }),
        FileTime::Started(t, _) => Some(Saved { t: Some(t), wall: None, is_start: true }),
        FileTime::NoZone(raw) => wall_clock(&raw).map(|w| Saved { t: None, wall: Some(w), is_start: false }),
        FileTime::Unknown => None,
    }
}
