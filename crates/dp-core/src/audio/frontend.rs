//! The discovery front end: multi-window whitened spectrograms max-combined on one grid, with persistent
//! narrowband lines masked.

use super::hum::{HumParams, analyse_hum};
use super::lines::{MIN_DURATION_S, persistent_lines};
use super::resample::decimate_for;
use super::spectrogram::{LogSpectrogram, SpecParams, combine_max, log_spectrogram_multi, power_on_log_axis};
use super::{Audio, WhitenParams};

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct FrontEnd {
    /// Window lengths (s): short ones resolve steep CPAs, long ones integrate faint asymptotes.
    pub wins_s: Vec<f64>,
    pub hop_s: f64,
    pub f_min: f64,
    pub f_max: f64,
    pub bins_per_octave: u32,
    pub mains_hz: Option<f64>,
    /// When `mains_hz` is unset, run the hum detector and notch its measured (apparent) fundamental.
    pub auto_mains: bool,
    /// Zero bins holding a persistent narrowband line (hum, motor slip, local tones); see docs/AUDIO.md.
    pub mask_lines: bool,
    /// `WhitenParams::local_octaves`.
    pub local_octaves: f64,
}

impl Default for FrontEnd {
    fn default() -> Self {
        let s = SpecParams::default();
        Self {
            wins_s: vec![0.5, 1.0, 2.0],
            hop_s: s.hop_s,
            f_min: s.f_min,
            f_max: s.f_max,
            bins_per_octave: s.bins_per_octave,
            mains_hz: None,
            auto_mains: false,
            mask_lines: true,
            local_octaves: 0.0,
        }
    }
}

impl FrontEnd {
    pub fn spec_params(&self) -> SpecParams {
        SpecParams {
            win_s: self.wins_s.first().copied().unwrap_or(1.0),
            hop_s: self.hop_s,
            f_min: self.f_min,
            f_max: self.f_max,
            bins_per_octave: self.bins_per_octave,
        }
    }

    /// `SpecParams::check` for each window, and a mains frequency that can be one.
    pub fn check(&self) -> anyhow::Result<()> {
        anyhow::ensure!(!self.wins_s.is_empty(), "at least one window length is needed");
        self.wins_s.iter().try_for_each(|&win_s| SpecParams { win_s, ..self.spec_params() }.check())?;
        let mains = self.mains_hz.is_none_or(|m| crate::app::MAINS_HZ.contains(&m));
        anyhow::ensure!(mains, "mains_hz is the frequency of the power grid, 50 or 60, not {}", self.mains_hz.unwrap_or_default());
        anyhow::ensure!(self.local_octaves.is_finite() && self.local_octaves >= 0.0, "local_octaves must be 0 or more");
        Ok(())
    }

    /// `mains_hz`, else (with `auto_mains`) the detected hum fundamental.
    pub fn resolved_mains_hz(&self, audio: &Audio) -> Option<f64> {
        self.mains_hz.or_else(|| {
            let p = HumParams { f_max: self.f_max, ..Default::default() };
            self.auto_mains.then(|| analyse_hum(audio, &p).notch_fundamental()).flatten()
        })
    }

    fn wins(&self) -> Vec<f64> {
        if self.wins_s.is_empty() { vec![1.0] } else { self.wins_s.clone() }
    }

    pub fn spectrogram(&self, audio: &Audio) -> LogSpectrogram {
        let w = WhitenParams {
            mains_hz: self.resolved_mains_hz(audio),
            local_octaves: self.local_octaves,
            ..Default::default()
        };
        let a = decimate_for(audio, self.f_max);
        let specs = log_spectrogram_multi(&a, &self.spec_params(), &w, &self.wins());
        let mut out = combine_max(&specs).expect("at least one window");
        if self.mask_lines && a.duration_s() >= MIN_DURATION_S {
            let mask = self.line_mask(&a);
            for row in out.data.chunks_mut(out.n_f) {
                row.iter_mut().zip(&mask).filter(|(_, m)| **m).for_each(|(z, _)| *z = 0.0);
            }
        }
        out
    }

    /// Lines are found on the longest window (finest resolution) and widened to the shortest window's lobe.
    pub fn line_mask(&self, audio: &Audio) -> Vec<bool> {
        let wins = self.wins();
        let (short, long) = wins.iter().fold((f64::MAX, 0.0f64), |(s, l), &w| (s.min(w), l.max(w)));
        let (grid, power) = power_on_log_axis(audio, &SpecParams { win_s: long, ..self.spec_params() });
        persistent_lines(&power, grid.n_t, &grid.freqs(), 1.0 / short)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_no_image_can_be_made_with_are_refused() {
        let ok = FrontEnd::default();
        assert!(ok.check().is_ok());
        for bad in [
            FrontEnd { wins_s: vec![], ..ok.clone() },
            FrontEnd { wins_s: vec![1.0, 0.0], ..ok.clone() },
            FrontEnd { hop_s: 0.0, ..ok.clone() },
            FrontEnd { f_max: f64::NAN, ..ok.clone() },
            FrontEnd { f_max: 10.0, ..ok.clone() },
            FrontEnd { f_min: -5.0, ..ok.clone() },
            FrontEnd { bins_per_octave: 0, ..ok.clone() },
            FrontEnd { mains_hz: Some(-50.0), ..ok.clone() },
        ] {
            assert!(bad.check().is_err(), "{bad:?}");
        }
        let read = crate::events::DiscoverConfig::from_json;
        assert_eq!(read(r#"{"hop_s": 0.5, "min_snr": 7}"#).unwrap().front.hop_s, 0.5);
        assert!(read(r#"{"hops": 0.5}"#).unwrap_err().to_string().contains("hops"));
    }
}
