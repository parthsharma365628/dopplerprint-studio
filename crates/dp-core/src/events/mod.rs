//! Automatic discovery of Doppler events (ridges) and their constant-velocity fit. See docs/AUDIO.md.

mod candidate;
mod comb;
mod cvlm;
mod discover;
mod ends;
pub mod explain;
mod fit;
mod linalg;
mod merge;
mod passlike;
mod refine;
mod split;
mod stats;
mod stitch;
mod track;
mod turning;
mod window;

#[cfg(test)]
mod passlike_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod testsynth;
#[cfg(test)]
mod measure;

use crate::audio::{Audio, FrontEnd, IfRefiner, LogSpectrogram};
use crate::physics::cv::CvParams;

pub use fit::{FitParams, fit_cv_with};
pub use passlike::{MAX_EVENT_D_RATIO, MIN_PASS_P, PassFeatures, SAME_PASS_S, features as pass_features, noisy, pass_likeness, select, usable};

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Ridge {
    /// Audio-relative seconds.
    pub t: Vec<f64>,
    pub f_hz: Vec<f64>,
    pub snr: Vec<f32>,
}

/// Fitted CV parameters with generous bounds used to prune the search (never as hard truth).
/// `rmse_hz` is over Huber inliers (|r| ≤ 3σ).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct CvFit {
    pub best: CvParams,
    pub v_range: (f64, f64),
    pub d_range: (f64, f64),
    /// Bounds on the CPA curvature κ = v²/d (m/s²); None for a degenerate fit.
    #[serde(default)]
    pub kappa_range: Option<(f64, f64)>,
    pub f0_range: (f64, f64),
    pub t_cpa_range: (f64, f64),
    pub rmse_hz: f64,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Event {
    pub id: usize,
    /// Ridge of the strongest harmonic, in Hz (folded from all detected harmonics, times `ridge_harmonic`).
    pub ridge: Ridge,
    /// Harmonic numbers relative to the fundamental that were detected.
    pub harmonics: Vec<u32>,
    /// Fit of `ridge`, so `fit.best.f0` is the rest frequency of harmonic `ridge_harmonic`.
    pub fit: CvFit,
    #[serde(default)]
    pub ridge_harmonic: u32,
    /// Detection z: Stouffer combination of per-harmonic on-ridge vs off-ridge whitened power.
    #[serde(default)]
    pub snr: f64,
    /// Pass-likeness in (0, 1) (`passlike`); selection searches events with `pass_p ≥ MIN_PASS_P`.
    #[serde(default)]
    pub pass_p: f64,
    /// Set when the tone was joined from pieces because the aircraft turned (`turning`): `fit` then describes only
    /// this part (s) of `ridge`, as if it had flown straight there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit_span: Option<(f64, f64)>,
}

/// A straight flyby that misses the line by more than this share of its pitch says little about the aircraft.
pub const POOR_FIT_REL: f64 = 0.006;

impl Event {
    /// Whether the straight fit is unfit for choosing flights, so the search follows each flight's real path instead.
    pub fn turns(&self) -> bool {
        self.fit_span.is_some() || self.fit.rmse_hz > POOR_FIT_REL * self.fit.best.f0
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DiscoverParams {
    /// Comb size: harmonics 1..=H of a fundamental.
    pub harmonics: u32,
    pub min_duration_s: f64,
    /// Tracks shorter than this are discarded before stitching.
    pub min_fragment_s: f64,
    /// Minimum fitted fall over the ridge, relative to f0 (≈ 2v/c for a full pass).
    pub min_drop: f64,
    /// Steepest relative fall |ḟ|/f (1/s) the tracker can follow; ≈ v²/(c·d) at CPA.
    pub max_rel_slope: f64,
    /// Tracker: per-frame cost subtracted from the comb z (noise paths must drift negative).
    pub path_bias: f32,
    /// Tracker step costs, in comb-z units: one-bin fall, each extra bin of fall, one-bin rise.
    pub lam_down: f32,
    pub lam_steep: f32,
    pub lam_up: f32,
    pub min_path_score: f32,
    /// Presence threshold (z) for a harmonic on a track.
    pub harmonic_z: f64,
    pub min_snr: f64,
    /// Reject fits whose inlier rmse exceeds this fraction of f0.
    pub max_rmse_rel: f64,
    /// Physically implausible fits (partial ridges extrapolated to the clamp) are rejected.
    pub max_speed_mps: f64,
    pub min_cpa_m: f64,
    /// Try splitting a candidate whose CV fit rmse exceeds this fraction of f0 (line hops between aircraft).
    pub split_rmse_rel: f64,
    /// Frames per statistically independent sample (≈ win/hop).
    pub frames_per_indep: f64,
    pub max_gap_s: f64,
    pub max_tracks: usize,
    pub c: f64,
    pub fit: FitParams,
}

impl Default for DiscoverParams {
    fn default() -> Self {
        Self {
            harmonics: 6,
            min_duration_s: 10.0,
            min_fragment_s: 3.0,
            min_drop: 0.02,
            max_rel_slope: 0.25,
            path_bias: 1.2,
            lam_down: 0.2,
            lam_steep: 0.5,
            lam_up: 1.0,
            min_path_score: 12.0,
            harmonic_z: 3.0,
            min_snr: 6.0,
            max_rmse_rel: 0.03,
            max_speed_mps: 260.0,
            min_cpa_m: 10.0,
            split_rmse_rel: 0.008,
            frames_per_indep: 4.0,
            max_gap_s: 20.0,
            max_tracks: 400,
            c: 343.0,
            fit: FitParams::default(),
        }
    }
}

pub fn discover(spec: &LogSpectrogram) -> Vec<Event> {
    discover_with(spec, &DiscoverParams::default())
}

/// Front end + discovery settings as one flat JSON object (CLI `--params`, Python `**kwargs`).
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DiscoverConfig {
    #[serde(flatten)]
    pub front: FrontEnd,
    #[serde(flatten)]
    pub params: DiscoverParams,
}

impl DiscoverConfig {
    pub fn from_json(s: &str) -> anyhow::Result<Self> {
        let given: serde_json::Value = serde_json::from_str(s)?;
        // `flatten` lets a misspelled name pass, and the default would be used without a word.
        let known = serde_json::to_value(Self::default())?;
        if let Some(k) = given.as_object().and_then(|g| g.keys().find(|k| known.get(k).is_none())) {
            anyhow::bail!("there is no setting called {k:?}");
        }
        let cfg: Self = serde_json::from_value(given)?;
        cfg.front.check()?;
        Ok(cfg)
    }
}

pub fn discover_audio(audio: &Audio, cfg: &DiscoverConfig) -> Vec<Event> {
    discover_refined(audio, &cfg.front.spectrogram(audio), cfg)
}

/// Discovery on `spec` (the front-end image of `audio`), with event ridges re-measured on the complex STFT
/// before the fit. `discover_with` skips that step and keeps the whitened-image ridge.
pub fn discover_refined(audio: &Audio, spec: &LogSpectrogram, cfg: &DiscoverConfig) -> Vec<Event> {
    let r = IfRefiner::new(audio, cfg.front.f_max, &cfg.front.wins_s);
    discover::discover_impl(spec, Some(&r), &cfg.params)
}

/// Half-width of the levelling across pitch in the second listen, and how clear a tone must be there. Chosen on 20
/// of the 40 phone clips with noise mixed in: docs/research/noise_2026-12-26.md.
const AGAIN_OCTAVES: f64 = 0.5;
const AGAIN_MIN_SNR: f64 = 12.0;

/// What was heard, and the image and settings it was heard with.
pub struct Listened {
    pub spec: LogSpectrogram,
    pub cfg: DiscoverConfig,
    pub events: Vec<Event>,
    /// Nothing usable was heard at first, but something was with the background levelled out.
    pub again: bool,
}

/// Discovery, with a second listen when nothing usable is heard: wind, traffic and voices are levelled out across
/// pitch, which finds more tones but also more false ones, so a tone must be clearer there to count.
pub fn listen(audio: &Audio, cfg: &DiscoverConfig) -> Listened {
    let hear = |cfg: DiscoverConfig, again| {
        let spec = cfg.front.spectrogram(audio);
        let events = discover_refined(audio, &spec, &cfg);
        Listened { spec, cfg, events, again }
    };
    let first = hear(cfg.clone(), false);
    if first.events.iter().any(usable) {
        return first;
    }
    match again(cfg).map(|c| hear(c, true)) {
        Some(second) if second.events.iter().any(usable) => second,
        _ => first,
    }
}

/// Settings for the second listen, unless `cfg` levels the background already. Someone who asked for fainter tones than usual gets them here
/// too.
fn again(cfg: &DiscoverConfig) -> Option<DiscoverConfig> {
    let mut c = cfg.clone();
    c.front.local_octaves = AGAIN_OCTAVES;
    if cfg.params.min_snr >= DiscoverParams::default().min_snr {
        c.params.min_snr = c.params.min_snr.max(AGAIN_MIN_SNR);
    }
    (cfg.front.local_octaves <= 0.0).then_some(c)
}

pub fn events_to_json(events: &[Event]) -> anyhow::Result<String> {
    Ok(serde_json::to_string_pretty(events)?)
}

pub fn events_from_json(s: &str) -> anyhow::Result<Vec<Event>> {
    Ok(serde_json::from_str(s)?)
}

pub fn fit_to_json(fit: &CvFit) -> anyhow::Result<String> {
    Ok(serde_json::to_string(fit)?)
}

pub use discover::{Dropped, discover_with};

pub fn fit_cv(ridge: &Ridge, c: f64) -> CvFit {
    fit_cv_with(ridge, c, &FitParams::default())
}
