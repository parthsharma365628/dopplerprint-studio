//! Look-elsewhere (decoy) check: the same recording, area and start window searched against ADS-B from times
//! the recording was not made. If the passes had nothing to do with the flights at the given time, the real
//! search would be just one more shift, so its rank among them is a p-value: beating n decoys by chance happens
//! 1 time in n + 1 (1 in 3 with two decoys). Validation: docs/research/decoy_rank_2026-12-23.md.

use anyhow::Result;

use super::when::StartPrior;

/// Minimum first shift (s); it also clears the whole start window plus the recording.
const MIN_SHIFT_S: f64 = 900.0;
pub(super) const EXTRA_SHIFT_S: f64 = 600.0;
/// Further shifts are this far apart (s), or the start window's width if that is more, so that no two search
/// the same clock hypothesis.
pub(super) const MIN_STEP_S: f64 = 300.0;
/// Decoys compared for a regional answer: the fewest that can reach `MAX_P_CHANCE`, so one better decoy fails it.
pub const REGIONAL: usize = 9;
/// Shifts to try for them, since some may be skipped.
pub const REGIONAL_SHIFTS: usize = 19;
/// Decoys of a nationwide answer: each costs minutes, and it must also clear `AMBIGUITY_MARGIN`.
pub const NATIONWIDE: usize = 2;
/// Time of a quick search (`search::Ears::locate`), as the check makes with the standard engine, as a share of a full one.
pub const QUICK_SHARE: f64 = 0.25;
/// A quick search that comes this close below the answer (z) is made again in full.
pub const CLOSE_CALL: f64 = 10.0;
/// A regional answer is reported only if chance does as well at most this often.
pub const MAX_P_CHANCE: f64 = 0.10;
/// Quieter skies give chance fewer flights to match: a decoy with under this share of the real search's
/// flights is not a fair comparison and is not counted.
pub const MIN_TRAFFIC: f64 = 0.5;

/// One decoy search.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    /// Best score, `None` when no flight matched.
    Searched(Option<f64>),
    /// Too little traffic to compare.
    Skipped,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct DecoyCheck {
    /// Start shift of each decoy compared (s) and its best score (`None`: no flight matched).
    pub shifts_s: Vec<f64>,
    pub scores: Vec<Option<f64>>,
    /// Best real score minus the best decoy score; `None` when no decoy matched anything.
    pub margin: Option<f64>,
    /// Decoys compared, and how many scored at least as well as the answer.
    pub compared: usize,
    pub beaten_by: usize,
    /// (1 + beaten_by) / (1 + compared).
    pub p_chance: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    /// Chance explains the answer too often.
    Chance,
    /// Too few decoys to tell.
    Unchecked,
}

impl DecoyCheck {
    fn new(best: f64, shifts_s: Vec<f64>, scores: Vec<Option<f64>>) -> Self {
        let compared = scores.len();
        let beaten_by = scores.iter().flatten().filter(|s| **s >= best).count();
        let top = scores.iter().flatten().copied().reduce(f64::max);
        DecoyCheck {
            shifts_s,
            scores,
            margin: top.map(|t| best - t),
            compared,
            beaten_by,
            p_chance: (1 + beaten_by) as f64 / (1 + compared) as f64,
        }
    }

    pub fn verdict(&self) -> Verdict {
        if self.p_chance <= MAX_P_CHANCE {
            Verdict::Pass
        } else if self.beaten_by > 0 {
            Verdict::Chance
        } else {
            Verdict::Unchecked
        }
    }

    /// False unless the answer beats every decoy by more than `min` (z).
    pub fn passed_by(&self, min: f64) -> bool {
        self.margin.is_none_or(|m| m > min)
    }
}

/// Whether a quick search that found `quick` leaves open if a full one would match the answer's score `best`.
pub fn close(best: f64, quick: Option<f64>) -> bool {
    quick.is_some_and(|s| s < best && best - s <= CLOSE_CALL)
}

/// Up to `n` shifts, nearest first and alternating sides, for whose shifted window `covered` holds: decoys never
/// trigger a download of another day.
pub fn shifts(prior: &StartPrior, duration_s: f64, window: (f64, f64), covered: &dyn Fn((f64, f64)) -> bool, n: usize) -> Vec<f64> {
    let width = prior.hi - prior.lo;
    let first = (width + duration_s + EXTRA_SHIFT_S).max(MIN_SHIFT_S);
    let step = width.max(MIN_STEP_S);
    (0..2 * n)
        .flat_map(|k| [-1.0, 1.0].map(|sign| sign * (first + k as f64 * step)))
        .filter(|&d| covered((window.0 + d, window.1 + d)))
        .take(n)
        .collect()
}

/// Runs `search(shift)` until `n` decoys are compared with `best` or the shifts run out. With `stop_early` it also
/// ends once so many decoys have matched the answer that it can no longer pass. `None` when nothing could be compared.
pub fn check(best: f64, shifts: &[f64], n: usize, stop_early: bool, search: &mut dyn FnMut(f64) -> Result<Outcome>) -> Result<Option<DecoyCheck>> {
    let (mut used, mut scores) = (Vec::new(), Vec::new());
    let mut beaten = 0;
    for &d in shifts {
        if used.len() == n {
            break;
        }
        let Outcome::Searched(s) = search(d)? else { continue };
        used.push(d);
        scores.push(s);
        beaten += usize::from(s.is_some_and(|s| s >= best));
        if stop_early && beaten > 0 && (1 + beaten) as f64 / (1 + n) as f64 > MAX_P_CHANCE {
            break;
        }
    }
    Ok((!used.is_empty()).then(|| DecoyCheck::new(best, used, scores)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(best: f64, scores: &[Outcome], stop: bool) -> Option<DecoyCheck> {
        run_n(best, scores, REGIONAL, stop)
    }

    fn run_n(best: f64, scores: &[Outcome], n: usize, stop: bool) -> Option<DecoyCheck> {
        let shifts: Vec<f64> = (0..scores.len()).map(|i| i as f64).collect();
        check(best, &shifts, n, stop, &mut |d| Ok(scores[d as usize])).unwrap()
    }

    fn s(x: f64) -> Outcome {
        Outcome::Searched(Some(x))
    }

    #[test]
    fn margin_is_best_minus_top_decoy() {
        let c = run(50.0, &[s(40.0), Outcome::Searched(None)], false).unwrap();
        assert_eq!((c.margin, c.compared, c.beaten_by), (Some(10.0), 2, 0));
        assert!(c.passed_by(3.0) && !c.passed_by(10.0));
    }

    #[test]
    fn two_decoys_cannot_rule_out_chance() {
        let c = run(50.0, &[s(10.0), s(10.0)], true).unwrap();
        assert!((c.p_chance - 1.0 / 3.0).abs() < 1e-12);
        assert_eq!(c.verdict(), Verdict::Unchecked);
    }

    #[test]
    fn one_better_decoy_in_nine_fails() {
        let mut v = vec![s(10.0); 19];
        let c = run(50.0, &v, true).unwrap();
        assert_eq!((c.verdict(), c.compared), (Verdict::Pass, 9), "stops once enough are compared");
        v[4] = s(50.0); // a tie counts against the answer
        let c = run(50.0, &v, true).unwrap();
        assert_eq!((c.verdict(), c.compared), (Verdict::Chance, 5), "stops at the first");
        assert_eq!(run(50.0, &v, false).unwrap().compared, 9);
        assert_eq!(run_n(50.0, &v, 19, true).unwrap().verdict(), Verdict::Pass, "1 of 19 is within the limit");
    }

    #[test]
    fn only_close_calls_are_searched_again() {
        assert!(close(50.0, Some(45.0)) && !close(50.0, Some(30.0)));
        assert!(!close(50.0, Some(50.0)), "beaten already");
        assert!(!close(50.0, None));
    }

    #[test]
    fn quiet_skies_are_not_evidence() {
        assert!(run(50.0, &[Outcome::Skipped; 19], true).is_none());
        let mut v = vec![Outcome::Skipped; 19];
        v[..8].fill(Outcome::Searched(None));
        assert_eq!(run(50.0, &v, true).unwrap().verdict(), Verdict::Unchecked);
        v[8] = Outcome::Searched(None);
        assert_eq!(run(50.0, &v, true).unwrap().verdict(), Verdict::Pass);
    }
}
