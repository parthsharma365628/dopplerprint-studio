//! The linear spectrogram this engine scores on: 2 s Hann windows, whitened by medians, steady tones removed.

use rayon::prelude::*;
use realfft::RealFftPlanner;

use crate::audio::Audio;
use crate::audio::whiten::{only, sounding};

const WIN_S: f64 = 2.0;
pub const HOP_S: f64 = 0.5;
const F_MIN: f64 = 20.0;
const F_MAX: f64 = 600.0;
/// A tone that holds its pitch this long is an idling engine or hum, not a pass.
const STEADY_S: f64 = 25.0;
/// Limits of the brightness one sample can add, in robust z.
const CLIP: (f32, f32) = (-2.0, 6.0);

/// Brightness by frame, then by frequency bin.
pub struct Spec {
    f0: f64,
    df: f64,
    n_t: usize,
    n_f: usize,
    data: Vec<f32>,
}

impl Spec {
    pub fn new(audio: &Audio) -> Self {
        let sr = audio.sample_rate as f64;
        let win_n = ((WIN_S * sr) as usize).max(2);
        // Zero-padded to twice the window, as the original does; even for the real FFT.
        let nfft = 2 * win_n;
        let df = sr / nfft as f64;
        let lo = (F_MIN / df).ceil() as usize;
        let n_f = ((F_MAX / df).floor() as usize).min(nfft / 2).saturating_sub(lo) + 1;
        let n_t = (audio.duration_s() / HOP_S) as usize + 1;
        let win: Vec<f32> = (0..win_n).map(|i| (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / win_n as f64).cos()) as f32).collect();
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(nfft);
        let mut data = vec![0f32; n_t * n_f];
        data.par_chunks_mut(n_f).enumerate().for_each_init(
            || (fft.make_input_vec(), fft.make_output_vec(), fft.make_scratch_vec()),
            |(inp, out, scratch), (k, row)| {
                let start = (k as f64 * HOP_S * sr).round() as i64 - (win_n / 2) as i64;
                inp.fill(0.0);
                for (i, w) in win.iter().enumerate() {
                    if let Some(s) = usize::try_from(start + i as i64).ok().and_then(|j| audio.samples.get(j)) {
                        inp[i] = s * w;
                    }
                }
                fft.process_with_scratch(inp, out, scratch).expect("fft sizes fixed by plan");
                for (r, c) in row.iter_mut().zip(&out[lo..]) {
                    *r = 10.0 * (c.norm_sqr() + 1e-20).log10();
                }
            },
        );
        let mut s = Spec { f0: lo as f64 * df, df, n_t, n_f, data };
        s.level();
        s.data.par_iter_mut().for_each(|v| *v = v.clamp(CLIP.0, CLIP.1));
        s
    }

    /// Whitens the frames that hold sound and leaves the others at 0, so that silence can't pass for the usual level.
    fn level(&mut self) {
        let linear: Vec<f32> = self.data.iter().map(|d| 10f32.powf(d / 10.0)).collect();
        let Some(on) = sounding(&linear, self.n_f) else {
            self.whiten();
            return self.remove_steady();
        };
        let mut part = Spec { n_t: on.len(), data: only(&self.data, self.n_f, &on), ..*self };
        part.whiten();
        part.remove_steady();
        self.data.fill(0.0);
        on.iter().zip(part.data.chunks_exact(self.n_f)).for_each(|(&t, row)| self.data[t * self.n_f..(t + 1) * self.n_f].copy_from_slice(row));
    }

    fn whiten(&mut self) {
        let (n_t, n_f) = (self.n_t, self.n_f);
        let hum: Vec<f32> = (0..n_f).into_par_iter().map(|j| median((0..n_t).map(|k| self.data[k * n_f + j]).collect())).collect();
        self.data.par_chunks_mut(n_f).for_each(|row| {
            row.iter_mut().zip(&hum).for_each(|(v, h)| *v -= h);
            let burst = median(row.to_vec());
            row.iter_mut().for_each(|v| *v -= burst);
        });
        let spread = median(self.data.iter().map(|v| v.abs()).collect()) * 1.4826 + 1e-9;
        self.data.par_iter_mut().for_each(|v| *v /= spread);
    }

    fn remove_steady(&mut self) {
        let (n_t, n_f) = (self.n_t, self.n_f);
        let half = (STEADY_S / HOP_S) as usize / 2;
        let last = n_t - 1;
        let held: Vec<Vec<f32>> = (0..n_f)
            .into_par_iter()
            .map(|j| {
                let at = |k: usize| self.data[k * n_f + j];
                (0..n_t).map(|k| median((0..=2 * half).map(|i| at((k + i).saturating_sub(half).min(last))).collect())).collect()
            })
            .collect();
        self.data.par_chunks_mut(n_f).enumerate().for_each(|(k, row)| row.iter_mut().zip(&held).for_each(|(v, h)| *v -= h[k]));
    }

    /// Frame nearest to a time in the recording; it may lie outside.
    pub fn frame(&self, t: f64) -> i64 {
        (t / HOP_S).round() as i64
    }

    /// Brightness at frame `k` and `f` Hz; 0 outside the spectrogram.
    pub fn at(&self, k: i64, f: f64) -> f32 {
        self.bin(f).map_or(0.0, |j| self.get(k, j))
    }

    /// Bin nearest to `f` Hz, if the spectrogram has it.
    #[inline]
    pub fn bin(&self, f: f64) -> Option<u32> {
        let j = (f - self.f0) / self.df + 0.5;
        (j >= 0.0 && j < self.n_f as f64).then_some(j as u32)
    }

    #[inline]
    pub fn get(&self, k: i64, bin: u32) -> f32 {
        if k < 0 || k >= self.n_t as i64 { 0.0 } else { self.data[k as usize * self.n_f + bin as usize] }
    }
}

fn median(mut v: Vec<f32>) -> f32 {
    let mid = v.len() / 2;
    *v.select_nth_unstable_by(mid, f32::total_cmp).1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_gliding_tone_and_drops_a_steady_one() {
        let sr = 4000;
        let (mut phase, mut samples) = (0.0f64, Vec::new());
        for i in 0..sr * 60 {
            let t = i as f64 / sr as f64;
            phase += std::f64::consts::TAU * (100.0 + t) / sr as f64;
            let noise = ((i as f64 * 12.9898).sin() * 43758.5453).fract();
            samples.push((0.3 * phase.sin() + 0.3 * (std::f64::consts::TAU * 300.0 * t).sin() + 0.05 * noise) as f32);
        }
        let s = Spec::new(&Audio { sample_rate: sr as u32, samples });
        assert!(s.at(s.frame(30.0), 130.0) > 4.0);
        assert!(s.at(s.frame(30.0), 300.0) < 1.0);
        assert_eq!((s.at(-1, 130.0), s.at(9999, 130.0), s.at(5, 5000.0)), (0.0, 0.0, 0.0));
    }

    #[test]
    fn silence_does_not_change_how_the_sound_looks() {
        let sr = 2000;
        let sound: Vec<f32> = (0..sr * 60).map(|i| {
            let t = i as f64 / sr as f64;
            let noise = ((i as f64 * 12.9898).sin() * 43758.5453).fract();
            (0.3 * (std::f64::consts::TAU * (100.0 * t + 0.5 * t * t)).sin() + 0.1 * noise) as f32
        }).collect();
        let quiet = vec![0f32; 100 * sr];
        let spec = |samples: Vec<f32>| Spec::new(&Audio { sample_rate: sr as u32, samples });
        let (alone, padded) = (spec(sound.clone()), spec([quiet.clone(), sound, quiet].concat()));
        for t in [15.0, 30.0, 45.0] {
            let (k, f) = (alone.frame(t), 100.0 + t);
            assert!(alone.at(k, f) > 4.0 && (alone.at(k, f) - padded.at(k + 200, f)).abs() < 0.5, "{t}: {} {}", alone.at(k, f), padded.at(k + 200, f));
        }
        assert_eq!(padded.at(20, 130.0), 0.0);
    }
}
