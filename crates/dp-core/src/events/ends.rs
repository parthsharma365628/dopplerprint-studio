//! Where a tone really starts and stops. The tracker follows sound above its usual level, so a gust of wind or a voice
//! just after a plane has faded carries the line on, though nothing stands out at the line's own pitch. Each end is cut
//! back to where the tone last stood out from the pitches beside it. Measured: docs/research/line_ends_2026-12-26.md.

use super::DiscoverParams;
use super::candidate::{Cand, contrasts};
use crate::audio::LogSpectrogram;

/// How far (z) a stretch at an end must stand out on average to be kept.
const CLEAR_Z: f64 = 1.0;
/// How much it must fall short of that, in z times frames, before it is cut: a short fade is no end.
const SHORTFALL: f64 = 4.0;

/// Per frame, how far the tone stands out over all its overtones, in z.
fn standing_out(spec: &LogSpectrogram, c: &Cand) -> Vec<f64> {
    let d = contrasts(spec, c.start, &c.base, &c.harmonics);
    let (n, sq) = d.iter().flatten().fold((0usize, 0.0), |(n, s), x| (n + 1, s + x.1 * x.1));
    let sd = (1.5 * sq / (2.0 * n.max(1) as f64)).sqrt().max(1e-3);
    d.iter().map(|f| f.iter().map(|x| x.0).sum::<f64>() / (f.len().max(1) as f64).sqrt() / sd).collect()
}

/// How many of the first values belong to a stretch that doesn't stand out.
fn faint(z: impl Iterator<Item = f64>) -> usize {
    let (mut sum, mut least, mut n) = (0.0, -SHORTFALL, 0);
    for (i, x) in z.enumerate() {
        sum += x - CLEAR_Z;
        if sum < least {
            (least, n) = (sum, i + 1);
        }
    }
    n
}

/// `c` without the ends where the tone is no longer heard. `None` when nothing is to be cut, or too little for a pass
/// would be left.
pub(super) fn without_faint_ends(spec: &LogSpectrogram, c: &Cand, p: &DiscoverParams) -> Option<Cand> {
    let z = standing_out(spec, c);
    let (a, b) = (faint(z.iter().copied()), z.len() - faint(z.iter().rev().copied()));
    let cut = (a > 0 || b < z.len()) && b > a && (b - a) as f64 * spec.dt >= p.min_duration_s;
    cut.then(|| c.part(a..b))
}

#[cfg(test)]
mod tests {
    use super::faint;

    #[test]
    fn only_a_lasting_fade_at_the_end_counts() {
        let n = |z: &[f64]| faint(z.iter().copied());
        assert_eq!(n(&[5.0; 20]), 0);
        assert_eq!(n(&[&[0.0; 8][..], &[5.0; 20]].concat()), 8);
        assert_eq!(n(&[&[0.0; 3][..], &[5.0; 20]].concat()), 0, "a short fade");
        assert_eq!(n(&[&[5.0; 10][..], &[0.0; 8], &[5.0; 20]].concat()), 0, "a fade in the middle");
        assert_eq!(n(&[]), 0);
    }
}
