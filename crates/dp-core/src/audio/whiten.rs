//! Robust per-bin whitening of log power: running low-quantile floor, per-bin MAD z-score, per-frame
//! centring, clipping. See docs/AUDIO.md for why the floor is a low quantile and the scale is global.

use rayon::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct WhitenParams {
    /// Running-floor window (s).
    pub median_s: f64,
    /// Floor quantile within the window: a tone may occupy a bin for up to (1 − q) of the window and survive.
    pub floor_quantile: f64,
    /// Running statistics are evaluated on this time grid and interpolated between.
    pub stride_s: f64,
    pub clip_lo: f32,
    pub clip_hi: f32,
    /// Subtract each frame's median across bins (neutralises AGC and broadband bursts).
    pub frame_center: bool,
    /// Half-width (octaves) of a running median across each frame, subtracted as well; 0 = off. Wind and traffic
    /// raise some pitches more than others, which `frame_center` alone leaves in.
    pub local_octaves: f64,
    /// Mains fundamental (50 or 60 Hz); its harmonics are zeroed within `notch_hz`.
    pub mains_hz: Option<f64>,
    pub notch_hz: f64,
}

impl Default for WhitenParams {
    fn default() -> Self {
        Self {
            median_s: 60.0,
            floor_quantile: 0.25,
            stride_s: 2.0,
            clip_lo: -3.0,
            clip_hi: 8.0,
            frame_center: true,
            local_octaves: 0.0,
            mains_hz: None,
            notch_hz: 0.6,
        }
    }
}

/// Bins between evaluations of the running median across a frame.
const LOCAL_STRIDE: usize = 8;
const MAD_TO_SIGMA: f32 = 1.4826;

/// A frame this far below the mean power (90 dB) holds no sound: the recorder was muted, or a cut was filled with zeros.
/// The quietest real night is nowhere near it.
const SILENT: f64 = 1e-9;

/// Frames that hold sound, or `None` when all do. Statistics are taken over these alone: enough silence would
/// otherwise be the median, and nothing recorded would stand out from it as it should.
pub(crate) fn sounding(power: &[f32], n_f: usize) -> Option<Vec<usize>> {
    let level: Vec<f64> = power.chunks_exact(n_f.max(1)).map(|r| r.iter().map(|&x| f64::from(x)).sum()).collect();
    let least = SILENT * level.iter().sum::<f64>() / level.len().max(1) as f64;
    let on: Vec<usize> = (0..level.len()).filter(|&t| level[t] > least).collect();
    (!on.is_empty() && on.len() < level.len()).then_some(on)
}

/// The frames `on` of `power`, one after the other.
pub(crate) fn only(power: &[f32], n_f: usize, on: &[usize]) -> Vec<f32> {
    on.iter().flat_map(|&t| &power[t * n_f..(t + 1) * n_f]).copied().collect()
}

/// Rows of a whitened image that `whiten` left empty for want of any sound.
pub(crate) fn blank(z: &[f32], n_f: usize) -> Vec<bool> {
    z.chunks_exact(n_f.max(1)).map(|r| r.iter().all(|x| *x == 0.0)).collect()
}

/// `power` is row-major `[frame][bin]`; returns z-scores in the same layout, 0 where there is no sound at all.
pub fn whiten(power: &[f32], n_t: usize, n_f: usize, dt: f64, freqs: &[f64], p: &WhitenParams) -> Vec<f32> {
    assert_eq!(power.len(), n_t * n_f);
    let Some(on) = sounding(power, n_f) else { return whiten_all(power, n_t, n_f, dt, freqs, p) };
    let z = whiten_all(&only(power, n_f, &on), on.len(), n_f, dt, freqs, p);
    let mut out = vec![0f32; power.len()];
    on.iter().zip(z.chunks_exact(n_f)).for_each(|(&t, row)| out[t * n_f..(t + 1) * n_f].copy_from_slice(row));
    out
}

fn whiten_all(power: &[f32], n_t: usize, n_f: usize, dt: f64, freqs: &[f64], p: &WhitenParams) -> Vec<f32> {
    let mean = power.iter().map(|&x| x as f64).sum::<f64>() / power.len().max(1) as f64;
    // Relative floor keeps whitening exactly gain-invariant and digital silence finite.
    let floor = (1e-10 * mean).max(1e-30) as f32;
    let half_w = ((0.5 * p.median_s / dt).round() as usize).max(1);
    let stride = ((p.stride_s / dt).round() as usize).max(1);
    let cols: Vec<Vec<f32>> = (0..n_f)
        .into_par_iter()
        .map(|b| {
            let l: Vec<f32> = (0..n_t).map(|t| (power[t * n_f + b] + floor).ln()).collect();
            let base = running_quantile(&l, half_w, stride, p.floor_quantile);
            let mut r: Vec<f32> = l.iter().zip(&base).map(|(a, m)| a - m).collect();
            let mut scratch = Vec::new();
            let centre = median(&r, &mut scratch);
            let dev: Vec<f32> = r.iter().map(|x| (x - centre).abs()).collect();
            let sigma = (MAD_TO_SIGMA * median(&dev, &mut scratch)).max(1e-6);
            r.iter_mut().for_each(|x| *x = (*x - centre) / sigma);
            r
        })
        .collect();
    let notch: Vec<bool> = freqs
        .iter()
        .map(|&f| p.mains_hz.is_some_and(|m| near_harmonic(f, m, p.notch_hz)))
        .collect();
    let bins_per_octave = if n_f > 1 { 1.0 / (freqs[1] / freqs[0]).log2() } else { 1.0 };
    let half_f = (p.local_octaves * bins_per_octave).round() as usize;
    let mut out = vec![0f32; n_t * n_f];
    out.par_chunks_mut(n_f)
        .enumerate()
        .for_each_init(Vec::new, |scratch, (t, row)| {
            for (b, z) in row.iter_mut().enumerate() {
                *z = cols[b][t];
            }
            if half_f > 0 {
                let local = running_quantile(row, half_f, LOCAL_STRIDE, 0.5);
                row.iter_mut().zip(&local).for_each(|(z, l)| *z -= l);
            }
            let c = if p.frame_center { median(row, scratch) } else { 0.0 };
            for (z, &n) in row.iter_mut().zip(&notch) {
                *z = if n { 0.0 } else { (*z - c).clamp(p.clip_lo, p.clip_hi) };
            }
        });
    out
}

fn near_harmonic(f: f64, mains: f64, tol: f64) -> bool {
    let k = (f / mains).round();
    k >= 1.0 && (f - k * mains).abs() <= tol
}

pub(crate) fn median(x: &[f32], scratch: &mut Vec<f32>) -> f32 {
    if x.is_empty() {
        return 0.0;
    }
    scratch.clear();
    scratch.extend_from_slice(x);
    let mid = scratch.len() / 2;
    *scratch.select_nth_unstable_by(mid, f32::total_cmp).1
}

fn quantile(x: &[f32], q: f64, scratch: &mut Vec<f32>) -> f32 {
    scratch.clear();
    scratch.extend_from_slice(x);
    let k = ((scratch.len() - 1) as f64 * q).round() as usize;
    *scratch.select_nth_unstable_by(k, f32::total_cmp).1
}

/// q-quantile over `[t - half_w, t + half_w]`, evaluated every `stride` samples and linearly interpolated.
pub(crate) fn running_quantile(x: &[f32], half_w: usize, stride: usize, q: f64) -> Vec<f32> {
    let n = x.len();
    if n == 0 {
        return Vec::new();
    }
    let mut knots: Vec<usize> = (0..n).step_by(stride).collect();
    if *knots.last().expect("n > 0") != n - 1 {
        knots.push(n - 1);
    }
    let mut scratch = Vec::with_capacity(2 * half_w + 1);
    let vals: Vec<f32> = knots
        .iter()
        .map(|&c| quantile(&x[c.saturating_sub(half_w)..(c + half_w + 1).min(n)], q, &mut scratch))
        .collect();
    let mut out = vec![0f32; n];
    for (k, w) in knots.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        for (i, o) in out[a..=b].iter_mut().enumerate() {
            let f = i as f32 / (b - a) as f32;
            *o = vals[k] * (1.0 - f) + vals[k + 1] * f;
        }
    }
    if knots.len() == 1 {
        out[0] = vals[0];
    }
    out
}
