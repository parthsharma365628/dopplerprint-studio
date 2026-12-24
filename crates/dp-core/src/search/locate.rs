//! One-call search for a recording: whitened scoring plane + in-memory catalogue + coarse-to-fine search.

use super::hypothesis::EventSpec;
use super::pipeline::{Region, SearchInput, SearchParams, SearchResult, search_watched};
use super::score::ScoringPlane;
use super::{MemCatalog, Scorer};
use crate::audio::{Audio, SpecParams};
use crate::dem::Dem;
use crate::events::Event;
use crate::track::Track;

impl EventSpec {
    /// Search bounds from a discovered event. The fit is of harmonic `ridge_harmonic`, so f0 is rescaled
    /// to the fundamental that the scorer's harmonic comb expects.
    pub fn from_event(e: &Event) -> Self {
        let mut s = Self::straight(e);
        if e.turns() {
            s.window = span(&e.ridge.t);
            s.tone = Some(super::path::tone(&e.ridge, e.ridge_harmonic.max(1) as f64 / base_harmonic(e)));
        }
        s
    }

    /// The same, always from the straight fit and the part of the ridge it describes.
    pub fn straight(e: &Event) -> Self {
        // Score from the lowest detected harmonic: the comb's heavy h=1,2 teeth then land on real lines.
        let h = e.ridge_harmonic.max(1) as f64 / base_harmonic(e);
        let window = e.fit_span.unwrap_or_else(|| span(&e.ridge.t));
        EventSpec {
            window,
            t_cpa_audio: e.fit.best.t_cpa_arrive,
            d_range: e.fit.d_range,
            v_range: e.fit.v_range,
            f0_range: (e.fit.f0_range.0 / h, e.fit.f0_range.1 / h),
            t_cpa_halfwidth_s: 0.5 * (e.fit.t_cpa_range.1 - e.fit.t_cpa_range.0),
            kappa_range: e.fit.kappa_range,
            tone: None,
        }
    }
}

fn base_harmonic(e: &Event) -> f64 {
    e.harmonics.iter().copied().min().unwrap_or(1).max(1) as f64
}

fn span(t: &[f64]) -> (f64, f64) {
    t.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &t| (a.min(t), b.max(t)))
}

impl SearchResult {
    pub fn to_json(&self) -> anyhow::Result<String> {
        Ok(serde_json::to_string(self)?)
    }
    pub fn from_json(s: &str) -> anyhow::Result<Self> {
        Ok(serde_json::from_str(s)?)
    }

    /// No cell beats the all-unexplained null, so no location should be reported.
    pub fn abstains(&self) -> bool {
        self.null_score.is_some_and(|n| self.ranked.first().is_none_or(|b| b.score.partial_cmp(&n) != Some(std::cmp::Ordering::Greater)))
    }
}

/// `p.assoc.t_start_prior` and `p.flat_h_ell_m` must already be set by the caller.
/// Fails only when `p.backend` is `Cuda` and no usable GPU is present.
pub fn locate(
    audio: &Audio,
    events: &[EventSpec],
    tracks: Vec<Track>,
    region: Region,
    dem: Option<&Dem>,
    spec: &SpecParams,
    p: &SearchParams,
) -> anyhow::Result<SearchResult> {
    Ok(locate_watched(audio, events, tracks, region, dem, spec, p, &mut |_, _| true)?.expect("nothing stops it"))
}

/// `locate`, telling `seen` how it goes; see `pipeline::search_watched`.
#[allow(clippy::too_many_arguments)]
pub fn locate_watched(
    audio: &Audio,
    events: &[EventSpec],
    tracks: Vec<Track>,
    region: Region,
    dem: Option<&Dem>,
    spec: &SpecParams,
    p: &SearchParams,
    seen: &mut dyn FnMut(usize, usize) -> bool,
) -> anyhow::Result<Option<SearchResult>> {
    let plane = ScoringPlane::build(audio, spec, &p.score);
    let scorer = Scorer::new(&plane, p.backend)?;
    let catalog = MemCatalog::new(tracks);
    let inp = SearchInput { scorer: &scorer, events, catalog: &catalog, region, duration_s: audio.duration_s(), dem };
    let mut p = p.clone();
    p.assoc.silence.measure_recording(audio, spec);
    Ok(search_watched(&inp, &p, seen))
}
