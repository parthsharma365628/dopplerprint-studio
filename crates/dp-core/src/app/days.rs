//! Searches when the day is not known, or the time of day hardly is: the start time is cut into windows that are searched
//! one by one, and the chance check repeats all of them at other times. docs/research/many_days_2026-12-25.md.

use super::NeedsInput;
use super::decoy;
use super::when::{StartPrior, fmt_utc};
use crate::adsb::manifest::civil_date;

pub const DAY_S: f64 = 86_400.0;
/// Most days one search may cover.
pub const MAX_DAYS: u32 = 31;
/// Longest start window searched at once. In a longer one more flights fit each spot than are scored.
const SLICE_S: f64 = 3600.0;
/// A single day is cut up only when its window is longer than the page's old widest choice (3 hours either way).
const WHOLE_S: f64 = 6.0 * 3600.0;

/// For the report: what was searched when it was more than one window.
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Days {
    /// Days asked for, and the UTC times the first and last window begin and end.
    pub days: u32,
    pub from_utc: String,
    pub to_utc: String,
    /// Searches made, one per stretch of start times.
    pub windows: usize,
    /// Windows without a single logged flight nearby.
    pub empty: usize,
    /// Dates, or parts of one, without flight data, which could not be searched. The recording may be from one of them.
    pub skipped: Vec<String>,
    /// When the part that hasn't happened yet begins; it was not searched.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub future_from_utc: Option<String>,
    /// Whether other times were left to compare with. Without them no answer can be trusted.
    pub checkable: bool,
}

/// The windows to search, in order, and how they are moved for the chance check.
pub struct Plan {
    pub windows: Vec<StartPrior>,
    /// Which day (from 0) each window belongs to.
    pub day: Vec<usize>,
    pub days: u32,
    /// The start window of one day, uncut. When days overlap, all of them together.
    first: StartPrior,
    /// Start of the first window left out because it is still to come.
    future: Option<f64>,
    duration_s: f64,
    margin_s: f64,
}

impl Plan {
    /// `margin_s` is what is loaded on either side of a window. Windows after `now` are left out.
    pub fn new(prior: &StartPrior, days: u32, duration_s: f64, margin_s: f64, now: f64) -> Result<Plan, NeedsInput> {
        if !(1..=MAX_DAYS).contains(&days) {
            return Err(NeedsInput(format!("--days must be between 1 and {MAX_DAYS}.")));
        }
        let mut first = prior.clone();
        // Windows of a day or more run into each other: search from the first to the last without a break.
        let joined = days > 1 && first.hi - first.lo >= DAY_S;
        if joined {
            first.hi += (days - 1) as f64 * DAY_S;
        }
        let width = first.hi - first.lo;
        let n = if days == 1 && width <= WHOLE_S + duration_s { 1 } else { (width / SLICE_S).ceil().max(1.0) as usize };
        let step = width / n as f64;
        let mut p = Plan { windows: Vec::new(), day: Vec::new(), days, first, future: None, duration_s, margin_s };
        for d in 0..if joined { 1 } else { days as usize } {
            for i in 0..n {
                let lo = p.first.lo + d as f64 * DAY_S + i as f64 * step;
                if lo > now && !p.windows.is_empty() {
                    p.future.get_or_insert(lo);
                    break;
                }
                let hi = if n == 1 { p.first.hi + d as f64 * DAY_S } else { lo + step };
                p.windows.push(StartPrior { lo, hi, nominal: p.first.nominal + d as f64 * DAY_S, source: p.first.source.clone() });
                p.day.push(if joined { (i as f64 * step / DAY_S) as usize } else { d });
            }
        }
        Ok(p)
    }

    /// Whether this is more than the ordinary search of one window.
    pub fn many(&self) -> bool {
        self.windows.len() > 1
    }

    /// The times whose flights a search of `prior` needs.
    pub fn load(&self, prior: &StartPrior) -> (f64, f64) {
        (prior.lo - self.margin_s, prior.hi + self.duration_s + self.margin_s)
    }

    /// The days searched: for each, the times its windows need together.
    pub fn blocks(&self) -> Vec<(usize, (f64, f64))> {
        let mut out: Vec<(usize, (f64, f64))> = Vec::new();
        for (w, &d) in self.windows.iter().zip(&self.day) {
            let l = self.load(w);
            match out.last_mut().filter(|b| b.0 == d) {
                Some(b) => b.1.1 = l.1,
                None => out.push((d, l)),
            }
        }
        out
    }

    /// Up to `n` shifts for the chance check. Every window is moved by the same one, so each round is a search as wide as
    /// the real one. `covered` says whether flights are at hand for a time.
    pub fn shifts(&self, covered: &dyn Fn((f64, f64)) -> bool, n: usize) -> Vec<f64> {
        if !self.many() {
            let w = self.load(&self.windows[0]);
            return decoy::shifts(&self.windows[0], self.duration_s, w, covered, n);
        }
        let apart = |a: f64, b: f64| {
            let r = (a - b).rem_euclid(DAY_S);
            r.min(DAY_S - r)
        };
        // Moved by a day, a window lands on another one that is searched, so only the time of day counts.
        let away = (self.first.hi - self.first.lo) + self.duration_s + decoy::EXTRA_SHIFT_S;
        let step = (self.first.hi - self.first.lo).max(decoy::MIN_STEP_S);
        let mut out: Vec<f64> = Vec::new();
        for d in decoy::shifts(&self.first, self.duration_s, (0.0, 0.0), &|_| true, 2 * decoy::REGIONAL_SHIFTS) {
            if d.abs() <= DAY_S / 2.0
                && apart(d, 0.0) >= away - 1e-6
                && out.iter().all(|o| apart(d, *o) >= step - 1e-6)
                && (0..self.windows.len()).all(|i| covered(self.load(&self.moved(i, d))))
            {
                out.push(d);
                if out.len() == n {
                    break;
                }
            }
        }
        out
    }

    /// Window `i` moved by `d`, at most half a day. Its date stays one of those searched: past the last day it goes on
    /// from the first, so that no other day is needed.
    pub fn moved(&self, i: usize, d: f64) -> StartPrior {
        let w = &self.windows[i];
        let mut by = d;
        if self.many() {
            let date = |t: f64| (t / DAY_S).floor();
            let mid = 0.5 * (w.lo + w.hi);
            let over = date(mid + d) - date(mid);
            let mut days = self.day.clone();
            days.dedup();
            let at = days.iter().position(|k| *k == self.day[i]).unwrap_or(0);
            let to = days[(at as i64 + over as i64).rem_euclid(days.len() as i64) as usize];
            by += (to as f64 - self.day[i] as f64 - over) * DAY_S;
        }
        StartPrior { lo: w.lo + by, hi: w.hi + by, nominal: w.nominal + by, source: w.source.clone() }
    }

    /// How many days have a window.
    pub fn searched_days(&self) -> usize {
        let mut d = self.day.clone();
        d.dedup();
        d.len()
    }

    /// Keeps only the windows there are flights for. Returns what was left out, in UTC: dates, or parts of one or two.
    pub fn keep(&mut self, covered: &dyn Fn((f64, f64)) -> bool) -> Vec<String> {
        let keep: Vec<bool> = self.windows.iter().map(|w| covered(self.load(w))).collect();
        let mut gone: Vec<String> = Vec::new();
        let mut from = 0;
        while from < keep.len() {
            let to = (from..keep.len()).take_while(|&k| self.day[k] == self.day[from] && keep[k] == keep[from]).count() + from;
            if !keep[from] {
                let (w, last) = (&self.windows[from], &self.windows[to - 1]);
                let whole = self.day.iter().filter(|d| **d == self.day[from]).count() == to - from;
                let date = civil_date(w.lo);
                // Nor is a date whole when its later hours are still to come.
                let whole = whole && self.future.is_none_or(|t| civil_date(t) != date);
                // Midnight at the end belongs to the day before.
                gone.push(if whole && date == civil_date(last.hi - 1e-3) { format!("{date} UTC") } else { format!("{} to {}", fmt_utc(w.lo), fmt_utc(last.hi)) });
            }
            from = to;
        }
        let mut k = keep.iter();
        self.windows.retain(|_| *k.next().unwrap());
        let mut k = keep.iter();
        self.day.retain(|_| *k.next().unwrap());
        gone
    }

    pub fn report(&self) -> Days {
        let (a, b) = (self.windows.first(), self.windows.last());
        Days {
            days: self.days,
            from_utc: a.map(|w| fmt_utc(w.lo)).unwrap_or_default(),
            to_utc: b.map(|w| fmt_utc(w.hi)).unwrap_or_default(),
            windows: self.windows.len(),
            future_from_utc: self.future.map(fmt_utc),
            checkable: self.shifts(&|_| true, decoy::REGIONAL).len() >= decoy::REGIONAL,
            ..Days::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: f64 = 1_788_873_600.0; // 2026-09-08T13:20:00Z
    const H: f64 = 3600.0;

    fn plan(tol: f64, days: u32) -> Plan {
        let prior = StartPrior { lo: T - tol, hi: T + tol, nominal: T, source: String::new() };
        Plan::new(&prior, days, 120.0, 900.0, f64::INFINITY).unwrap()
    }

    #[test]
    fn an_ordinary_search_is_left_as_it_was() {
        for tol in [10.0, 120.0, 3.0 * H] {
            let p = plan(tol, 1);
            assert_eq!((p.windows.len(), p.windows[0].lo, p.windows[0].hi), (1, T - tol, T + tol));
            assert_eq!(p.moved(0, -1e6).lo, T - tol - 1e6);
            let w = p.load(&p.windows[0]);
            assert_eq!(p.shifts(&|_| true, 19), decoy::shifts(&p.windows[0], 120.0, w, &|_| true, 19));
        }
    }

    #[test]
    fn windows_cover_every_start_once() {
        for (tol, days, n) in [(600.0, 7, 7), (H, 7, 14), (12.0 * H, 31, 744), (12.0 * H, 1, 24), (40.0 * H, 3, 128)] {
            let p = plan(tol, days);
            assert_eq!(p.windows.len(), n);
            assert_eq!(p.blocks().len(), if tol > 12.0 * H { 6 } else { days as usize });
            assert!(p.windows.iter().all(|w| w.hi - w.lo <= SLICE_S + 1e-3));
            let span: f64 = p.windows.iter().map(|w| w.hi - w.lo).sum();
            assert!((span - if tol > 12.0 * H { 2.0 * tol + 2.0 * DAY_S } else { 2.0 * tol * f64::from(days) }).abs() < 1.0);
            assert!(p.windows.windows(2).all(|w| w[1].lo >= w[0].hi - 1e-3));
        }
        assert!(Plan::new(&plan(60.0, 1).windows[0], 32, 1.0, 1.0, T).is_err() && Plan::new(&plan(60.0, 1).windows[0], 0, 1.0, 1.0, T).is_err());
    }

    #[test]
    fn days_to_come_are_left_out() {
        let prior = StartPrior { lo: T - H, hi: T + H, nominal: T, source: String::new() };
        let p = Plan::new(&prior, 7, 120.0, 900.0, T + 2.5 * DAY_S).unwrap();
        assert_eq!((p.windows.len(), p.day.last()), (6, Some(&2)));
    }

    /// The chance check must never look at a start time that was searched for real, nor at one twice.
    #[test]
    fn moved_windows_meet_no_real_one_and_no_other() {
        for (tol, days) in [(120.0, 3), (900.0, 7), (H, 31), (3.0 * H, 7)] {
            let p = plan(tol, days);
            let shifts = p.shifts(&|_| true, 19);
            assert!(!shifts.is_empty(), "{tol}");
            let dates: Vec<f64> = p.windows.iter().map(|w| (0.5 * (w.lo + w.hi) / DAY_S).floor()).collect();
            let meet = |a: &StartPrior, b: &StartPrior| a.lo < b.hi - 1e-3 && b.lo < a.hi - 1e-3;
            let moved: Vec<StartPrior> = shifts.iter().flat_map(|d| (0..p.windows.len()).map(|i| p.moved(i, *d))).collect();
            for (i, m) in moved.iter().enumerate() {
                assert!(dates.contains(&(0.5 * (m.lo + m.hi) / DAY_S).floor()));
                assert!(p.windows.iter().all(|w| !meet(m, w)));
                assert!(moved[..i].iter().all(|o| !meet(m, o)), "{tol} {days}");
            }
        }
    }

    #[test]
    fn a_day_without_flights_is_jumped_over() {
        let mut p = plan(120.0, 4);
        let second = T + DAY_S;
        assert_eq!(p.keep(&|w| w.1 < second - 2000.0 || w.0 > second + 2000.0), ["2026-09-09 UTC"]);
        assert_eq!(p.day, [0, 2, 3]);
        for d in p.shifts(&|_| true, 19) {
            let mut days: Vec<i64> = (0..3).map(|i| (p.moved(i, d).nominal / DAY_S).floor() as i64 - (T / DAY_S).floor() as i64).collect();
            days.sort();
            assert_eq!(days, [0, 2, 3], "{d}");
        }
    }

    #[test]
    fn hours_that_run_into_a_missing_date_are_left_out_alone() {
        let mut p = plan(12.0 * H, 1);
        let gone = p.keep(&|w| w.1 <= T + 10.0 * H);
        assert_eq!((p.windows.len(), gone.len()), (21, 1));
        assert!(gone[0].contains(" to "), "{gone:?}");
    }

    #[test]
    fn days_still_to_come_are_named() {
        let prior = StartPrior { lo: T - 600.0, hi: T + 600.0, nominal: T, source: String::new() };
        let p = Plan::new(&prior, 7, 120.0, 900.0, T + DAY_S).unwrap();
        assert_eq!((p.windows.len(), p.searched_days()), (2, 2));
        assert_eq!(p.report().future_from_utc.as_deref(), Some("2026-09-10 13:10:00 UTC"));
        assert_eq!(plan(600.0, 7).report().future_from_utc, None);
    }

    #[test]
    fn a_missing_day_that_isnt_over_is_named_by_its_times() {
        let noon = T - H - 1200.0;
        let prior = StartPrior { lo: noon - 12.0 * H, hi: noon + 12.0 * H, nominal: noon, source: String::new() };
        let mut p = Plan::new(&prior, 1, 120.0, 900.0, noon + 1.5 * H).unwrap();
        assert_eq!(p.keep(&|_| false), ["2026-09-08 00:00:00 UTC to 2026-09-08 14:00:00 UTC"]);
        let mut over = Plan::new(&prior, 1, 120.0, 900.0, f64::INFINITY).unwrap();
        assert_eq!(over.keep(&|_| false), ["2026-09-08 UTC"]);
    }

    #[test]
    fn a_missing_day_across_midnight_is_named_by_its_times() {
        let midnight = T - 13.0 * H - 1200.0;
        let prior = StartPrior { lo: midnight - 1200.0, hi: midnight + 1200.0, nominal: midnight + 60.0, source: String::new() };
        let mut p = Plan::new(&prior, 2, 120.0, 900.0, f64::INFINITY).unwrap();
        assert_eq!(p.keep(&|w| w.0 > T), ["2026-09-07 23:40:00 UTC to 2026-09-08 00:20:00 UTC"]);
    }

    #[test]
    fn days_that_overlap_are_searched_without_a_break_to_the_very_end() {
        let p = plan(20.0 * H, 7);
        assert_eq!((p.windows.len(), p.windows[0].lo, p.searched_days()), (184, T - 20.0 * H, 8));
        assert!((p.windows[183].hi - (T + 164.0 * H)).abs() < 1e-3);
        assert!(p.windows.windows(2).all(|w| (w[0].hi - w[1].lo).abs() < 1e-3));
    }

    #[test]
    fn a_whole_day_leaves_no_time_to_compare_with() {
        assert!(plan(12.0 * H, 7).shifts(&|_| true, 19).is_empty());
        assert!(!plan(12.0 * H, 7).report().checkable && !plan(3.0 * H, 7).report().checkable);
        assert!(plan(900.0, 7).report().checkable && plan(H, 7).report().checkable);
    }

    #[test]
    fn a_shift_needs_flights_for_every_window() {
        let p = plan(120.0, 3);
        let hole = T + DAY_S - 1000.0;
        let ok = |w: (f64, f64)| !(w.0..w.1).contains(&hole);
        let shifts = p.shifts(&ok, 19);
        assert!(!shifts.is_empty() && shifts.iter().all(|d| (0..p.windows.len()).all(|i| ok(p.load(&p.moved(i, *d))))));
    }
}
