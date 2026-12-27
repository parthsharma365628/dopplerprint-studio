//! Was the recording's clock right? The same search over a looser start window shows which start times fit. When only one
//! outside what was given does, the clock was off and that start is used instead. One plane flying straight past fits any
//! start equally well, with the spot moved along its path, so often nothing can be said but how much rests on the time.
//! docs/research/clock_error_2026-12-26.md.

use super::when::{StartPrior, fmt_duration};
use crate::eval::distance_m;
use crate::search::pipeline::Candidate;

/// Start times looked at on either side of the one given (s).
pub const REACH_S: f64 = 120.0;
/// Below this width the search scores a shorter stretch of sound (`ScoreParams::window_pad_s`), so scores from a tighter
/// window can't be compared with those of the looser one.
pub const COMPARABLE_S: f64 = 20.0;
/// A start counts as fitting while it scores within this of the best (z units).
const FITS: f64 = 5.0;
/// Starts this near the best one (s) are the same answer.
const SAME_S: f64 = 15.0;
/// The error the reader is told the effect of (s).
pub const SLIP_S: f64 = 30.0;

/// A clock that seems to be off by more than this is worth a warning (s).
pub const WARN_S: f64 = 30.0;

#[derive(Clone, Debug, serde::Serialize)]
pub struct ClockCheck {
    /// The recording started outside the times given; the answer is for the start that fits.
    pub corrected: bool,
    /// Only starts near the one found fit.
    pub pinned: bool,
    /// Range of starts that fit about as well, in seconds after the time given.
    pub earliest_s: f64,
    pub latest_s: f64,
    /// Start of the answer (s after the time given), so how far the clock seems to be off, and half the range of starts that
    /// fit about as well, or more where the answer isn't in the middle of it: `uncertain_s` to either side holds them all.
    pub offset_s: f64,
    pub uncertain_s: f64,
    /// `offset_s` is more than `WARN_S`: the clock may be wrong.
    pub far_off: bool,
    /// What was given, and how far to either side was looked (s).
    pub given_tolerance_s: f64,
    pub searched_s: f64,
    /// The sound fits best at this start (s after the time given), which is outside what was given, and no start within it fits as
    /// well. Too near to be searched for as a wrong clock (`COMPARABLE_S`), so the answer stays the best within what was given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub better_s: Option<f64>,
    /// How far the spot moves if the start is `SLIP_S` out; `None` when that is not known.
    pub moves_m: Option<f64>,
}

impl ClockCheck {
    /// The estimate in a few words, and a warning when it is far off.
    pub fn estimate(&self) -> String {
        let warn = if self.far_off { "; check that clock, it may be wrong" } else { "" };
        format!("the clock seems off by {:+.0} s, give or take {:.0} s{warn}", self.offset_s, self.uncertain_s)
    }

    /// One plain sentence or two for the text output.
    pub fn sentence(&self) -> String {
        let shift = |s: f64| if s.abs() < 1.0 { "the time given".into() } else { format!("{} {}", fmt_duration(s), if s < 0.0 { "earlier" } else { "later" }) };
        let (first, last) = (shift(self.earliest_s), shift(self.latest_s));
        if let Some(s) = self.better_s {
            let near = if s.abs() <= self.given_tolerance_s + COMPARABLE_S { "just " } else { "" };
            return format!("the sound fits better if the recording started {}, {near}outside the ±{} given; allow more give or take to search there", shift(s), fmt_duration(self.given_tolerance_s));
        }
        match (self.corrected, self.pinned) {
            (true, _) => format!("that is outside the ±{} given, but the sound fits no start within it, so the clock was probably off", fmt_duration(self.given_tolerance_s)),
            (false, true) => format!("the sound itself fits only this start ({first} to {last})"),
            (false, false) => {
                let moves = self.moves_m.map_or_else(String::new, |m| format!("; if the clock was {} off, the spot is about {:.1} km from here", fmt_duration(SLIP_S), m / 1000.0));
                format!("the sound can't confirm it: other starts fit about as well, the earliest {first} and the latest {last}{moves}")
            }
        }
    }
}

/// The looser window to compare with, or `None` when the given one is as loose already.
pub fn looser(given: &StartPrior) -> Option<StartPrior> {
    (given.hi - given.lo < 2.0 * REACH_S).then(|| around(given, REACH_S))
}

/// `given` with another tolerance.
pub fn around(given: &StartPrior, tolerance_s: f64) -> StartPrior {
    StartPrior { lo: given.nominal - tolerance_s, hi: given.nominal + tolerance_s, ..given.clone() }
}

/// Whether the best of the looser search is at a start outside `given`, and no start far from it fits.
pub fn suspect(ranked: &[Candidate], given: &StartPrior) -> bool {
    let tolerance = (0.5 * (given.hi - given.lo)).max(COMPARABLE_S);
    ranked.first().is_some_and(|b| (b.clock - given.nominal).abs() > tolerance) && pinned(ranked)
}

/// Whether the looser search beats the best score `within` the times given by enough to say that they are wrong.
pub fn wrong(looser: &[Candidate], within: Option<f64>) -> bool {
    looser.first().is_some_and(|b| within.is_none_or(|w| b.score - w >= FITS))
}

/// What the looser search `ranked` says about the start of `answer`.
pub fn describe(ranked: &[Candidate], answer: &Candidate, given: &StartPrior, corrected: bool) -> Option<ClockCheck> {
    let (lo, hi) = fitting(ranked).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), c| (lo.min(c.clock), hi.max(c.clock)));
    let any = lo <= hi;
    // A start that another plane or another spot explains says nothing about this answer.
    let pinned = pinned(ranked) && fitting(ranked).all(|c| (c.clock - answer.clock).abs() <= SAME_S);
    let better_s = ranked.first().filter(|_| !corrected && fitting(ranked).all(|c| c.clock < given.lo || c.clock > given.hi)).map(|b| b.clock - given.nominal);
    let (lo, hi, offset_s) = (lo.min(answer.clock) - given.nominal, hi.max(answer.clock) - given.nominal, answer.clock - given.nominal);
    any.then(|| ClockCheck {
        corrected,
        pinned,
        earliest_s: lo,
        latest_s: hi,
        offset_s,
        uncertain_s: (hi - offset_s).max(offset_s - lo),
        far_off: offset_s.abs() > WARN_S,
        given_tolerance_s: 0.5 * (given.hi - given.lo),
        searched_s: REACH_S.max(0.5 * (given.hi - given.lo)),
        better_s,
        moves_m: if pinned { None } else { moves(ranked, answer) },
    })
}

fn fitting(ranked: &[Candidate]) -> impl Iterator<Item = &Candidate> {
    let best = ranked.first().map_or(0.0, |b| b.score);
    ranked.iter().take_while(move |c| best - c.score < FITS)
}

fn pinned(ranked: &[Candidate]) -> bool {
    ranked.first().is_some_and(|b| fitting(ranked).all(|c| (c.clock - b.clock).abs() <= SAME_S))
}

/// How far the spots of the same flights move for `SLIP_S`, the larger of an earlier and a later start. The nearest spot
/// that fits is taken, so that the mirror image across the path doesn't count. Starts further off are only asked, for
/// their share, when none near `SLIP_S` fits.
fn moves(ranked: &[Candidate], answer: &Candidate) -> Option<f64> {
    moves_at(ranked, answer, 0.5 * SLIP_S..=1.5 * SLIP_S).or_else(|| moves_at(ranked, answer, 1.5 * SLIP_S..=2.0 * REACH_S))
}

fn moves_at(ranked: &[Candidate], answer: &Candidate, apart: std::ops::RangeInclusive<f64>) -> Option<f64> {
    [-1.0, 1.0]
        .into_iter()
        .filter_map(|side| {
            fitting(ranked)
                .filter(|c| c.track_ids == answer.track_ids)
                .filter_map(|c| {
                    let dt = side * (c.clock - answer.clock);
                    let d = distance_m(answer.lat_deg, answer.lon_deg, c.lat_deg, c.lon_deg);
                    apart.contains(&dt).then_some(d * SLIP_S / dt)
                })
                .reduce(f64::min)
        })
        .reduce(f64::max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::albers::Cell;

    fn at(clock: f64, score: f64, north_m: f64, id: &str) -> Candidate {
        let cell = Cell { ix: 0, iy: 0, step_m: 25 };
        Candidate { cell, lat_deg: 40.0 + north_m / 111_035.0, lon_deg: -83.0, score, raw: score, clock, track_ids: vec![id.into()], events: vec![], unexplained: 0, capped: false }
    }

    fn given(tolerance: f64) -> StartPrior {
        StartPrior { lo: 1000.0 - tolerance, hi: 1000.0 + tolerance, nominal: 1000.0, source: String::new() }
    }

    #[test]
    fn a_straight_pass_only_says_how_much_rests_on_the_time() {
        // 60 m along the path for each second.
        let ranked = [at(1005.0, 40.0, 0.0, "a"), at(1035.0, 39.0, 1800.0, "a"), at(975.0, 38.0, -1800.0, "a"), at(975.0, 38.0, 300.0, "b"), at(1100.0, 34.0, 5700.0, "a")];
        assert!(!suspect(&ranked, &given(10.0)));
        let c = describe(&ranked, &ranked[0], &given(10.0), false).unwrap();
        assert_eq!((c.pinned, c.corrected, c.earliest_s, c.latest_s), (false, false, -25.0, 35.0));
        assert!((c.moves_m.unwrap() - 1800.0).abs() < 15.0, "{c:?}");
    }

    #[test]
    fn a_start_is_corrected_only_when_no_other_fits() {
        let off = [at(926.0, 130.0, 0.0, "a"), at(920.0, 129.0, 100.0, "a"), at(940.0, 124.0, 900.0, "a")];
        assert!(suspect(&off, &given(10.0)) && !suspect(&off, &given(90.0)));
        assert!(wrong(&off, None) && wrong(&off, Some(100.0)) && !wrong(&off, Some(126.0)));
        let c = describe(&off, &off[0], &given(10.0), true).unwrap();
        assert_eq!((c.pinned, c.earliest_s, c.latest_s, c.moves_m), (true, -80.0, -74.0, None));
        // Another start that fits nearly as well settles nothing.
        assert!(!suspect(&[off[0].clone(), at(1002.0, 126.0, 0.0, "b")], &given(10.0)));
        // Within what was given, or what can't be compared, nothing is wrong.
        assert!(!suspect(&[at(1018.0, 50.0, 0.0, "a")], &given(10.0)));
        assert!(!suspect(&[], &given(10.0)) && !wrong(&[], None) && describe(&[], &off[0], &given(10.0), false).is_none());
    }

    #[test]
    fn the_clock_error_is_estimated_and_a_large_one_warned_of() {
        let ranked = [at(1045.0, 40.0, 0.0, "a"), at(1065.0, 38.0, 1200.0, "a"), at(1025.0, 37.0, -1200.0, "a")];
        let c = describe(&ranked, &ranked[0], &given(120.0), false).unwrap();
        assert_eq!((c.offset_s, c.uncertain_s, c.far_off), (45.0, 20.0, true));
        assert_eq!(c.estimate(), "the clock seems off by +45 s, give or take 20 s; check that clock, it may be wrong");
        // Its range reaches further to one side of this one: 5 s earlier, but 55 s later.
        let c = describe(&ranked, &at(1010.0, 36.0, 0.0, "a"), &given(120.0), false).unwrap();
        assert_eq!((c.earliest_s, c.latest_s, c.uncertain_s), (10.0, 65.0, 55.0));
        // Exactly 30 s, and less, is within what phones and people get wrong.
        let c = describe(&ranked, &at(970.0, 36.0, 0.0, "a"), &given(120.0), false).unwrap();
        assert!(!c.far_off && !c.estimate().contains("wrong"), "{c:?}");
    }

    #[test]
    fn a_better_start_just_outside_what_was_given_is_said() {
        // BUG-20261226-24: too near for a correction, but no start within what was given fits.
        let near = [at(1018.0, 130.0, 0.0, "a")];
        assert!(!suspect(&near, &given(10.0)));
        let c = describe(&near, &at(995.0, 60.0, 4000.0, "b"), &given(10.0), false).unwrap();
        assert_eq!((c.better_s, c.pinned), (Some(18.0), false));
        assert!(c.sentence().contains("fits better") && !c.sentence().contains("as well"), "{}", c.sentence());
        assert!(c.sentence().contains("just outside"));
        // BUG-20261228-44: starts far to both sides fit, so none is ruled wrong, and the best is no near miss.
        let far = [at(1095.0, 130.0, 0.0, "a"), at(910.0, 128.0, 0.0, "a")];
        let c = describe(&far, &at(995.0, 60.0, 4000.0, "b"), &given(10.0), false).unwrap();
        assert_eq!((c.better_s, c.uncertain_s), (Some(95.0), 100.0));
        assert!(!c.sentence().contains("just"), "{}", c.sentence());
        // One within it that fits about as well, or a corrected start, leaves nothing to say.
        assert_eq!(describe(&[near[0].clone(), at(1002.0, 127.0, 0.0, "a")], &near[0], &given(10.0), false).unwrap().better_s, None);
        assert_eq!(describe(&near, &near[0], &given(10.0), true).unwrap().better_s, None);
    }

    #[test]
    fn a_start_is_pinned_around_the_answer_itself() {
        // BUG-20261226-25: each is near the best one, but not near the answer.
        let ranked = [at(1015.0, 40.0, 900.0, "a"), at(1030.0, 38.0, 1800.0, "a"), at(1000.0, 36.0, 0.0, "a")];
        let c = describe(&ranked, &ranked[2], &given(60.0), false).unwrap();
        assert!(!c.pinned && (c.moves_m.unwrap() - 1800.0).abs() < 15.0, "{c:?}");
    }

    #[test]
    fn a_far_start_tells_how_much_rests_on_the_time_when_no_nearer_one_fits() {
        // BUG-20261226-27.
        let ranked = [at(1000.0, 40.0, 0.0, "a"), at(1060.0, 39.0, 3600.0, "a")];
        assert!((describe(&ranked, &ranked[0], &given(10.0), false).unwrap().moves_m.unwrap() - 1800.0).abs() < 15.0);
        let other = [at(1000.0, 40.0, 0.0, "a"), at(1060.0, 39.0, 3600.0, "b")];
        assert_eq!(describe(&other, &other[0], &given(10.0), false).unwrap().moves_m, None, "another flight's spot says nothing about this one's");
    }

    #[test]
    fn a_loose_start_needs_no_second_search() {
        assert!(looser(&given(120.0)).is_none());
        let w = looser(&given(10.0)).unwrap();
        assert_eq!((w.lo, w.hi, w.nominal), (880.0, 1120.0, 1000.0));
    }
}
