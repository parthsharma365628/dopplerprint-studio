//! Says how far a search is and about how long is left, and lets the person stop it.

use std::time::{Duration, Instant};

use super::ui::Ui;

/// Time between updates, and the least time and share done before a time is estimated.
const EVERY: Duration = Duration::from_secs(1);
const SURE_AFTER: Duration = Duration::from_secs(4);
const SURE_SHARE: f64 = 0.03;
/// A search expected to take longer than this (s) says so once.
const LONG_S: f64 = 300.0;

/// The person asked for the search to stop.
#[derive(Debug, thiserror::Error)]
#[error("stopped before it finished; nothing was saved")]
pub struct Stopped;

/// Progress of the main search, or of the checks against other times that follow it.
pub struct Watch<'a> {
    ui: &'a dyn Ui,
    stage: &'static str,
    label: &'static str,
    /// Overall fraction at the start and the end of this stage.
    span: (f64, f64),
    /// Searches in this stage, and how many are done.
    pub rounds: usize,
    pub round: usize,
    /// Time that may follow this stage, in searches of the same length.
    after: f64,
    /// How to make a long search shorter.
    advice: String,
    begun: Instant,
    told: Option<Instant>,
    warned: bool,
    /// The most shown so far, as a share of the stage; a search made again starts lower.
    shown: f64,
}

impl<'a> Watch<'a> {
    pub fn new(ui: &'a dyn Ui, stage: &'static str, label: &'static str, span: (f64, f64), rounds: usize) -> Self {
        Watch { ui, stage, label, span, rounds: rounds.max(1), round: 0, after: 0.0, advice: String::new(), begun: Instant::now(), told: None, warned: true, shown: 0.0 }
    }

    /// The search starts over with fewer passes. One on its own is timed afresh; among several, time already spent counts.
    pub fn again(&mut self) {
        if self.rounds == 1 {
            self.begun = Instant::now();
            self.label = "Searching again without the faintest pass";
        }
    }

    /// One of the searches of this stage won't be made.
    pub fn skip(&mut self) {
        self.rounds = (self.rounds - 1).max(self.round).max(1);
    }

    /// Warn once when this and `after` more searches of the same length would take long.
    pub fn warn(mut self, after: f64, advice: String) -> Self {
        (self.after, self.advice, self.warned) = (after, advice, false);
        self
    }

    /// Called as cells of one search are done; `false` when it should stop.
    pub fn seen(&mut self, done: usize, expected: usize) -> bool {
        if self.ui.stopped() {
            return false;
        }
        if self.told.is_some_and(|t| t.elapsed() < EVERY) {
            return true;
        }
        self.told = Some(Instant::now());
        let share = ((self.round as f64 + done as f64 / expected.max(1) as f64) / self.rounds as f64).min(0.99);
        let left = (self.begun.elapsed() >= SURE_AFTER && share >= SURE_SHARE).then(|| self.begun.elapsed().as_secs_f64() * (1.0 - share) / share);
        let time = left.map_or_else(String::new, |s| format!(", {} left", about(s)));
        self.shown = self.shown.max(share);
        self.ui.working(self.stage, self.span.0 + self.shown * (self.span.1 - self.span.0), &format!("{}: {:.0}% done{time}", self.label, 100.0 * share));
        if let Some(left) = left.filter(|_| !self.warned) {
            let one = left / (1.0 - share);
            let all = left + self.after * one;
            if all > LONG_S {
                self.warned = true;
                let checks = if self.after == 0.0 { String::new() } else { format!(": {} for the search, the rest to check a match against other times", about(left)) };
                self.ui.step("long", self.span.0 + self.shown * (self.span.1 - self.span.0), &format!("This may take up to {} (an estimate){checks}. {}", about(all), self.advice));
            }
        }
        true
    }
}

/// "about 40 seconds", "about 3 minutes", "about 2.5 hours".
fn about(s: f64) -> String {
    let (m, h) = ((s / 60.0).round(), s / 3600.0);
    match () {
        () if s < 90.0 => format!("about {:.0} seconds", (s / 10.0).ceil().max(1.0) * 10.0),
        () if m < 90.0 => format!("about {m:.0} minutes"),
        () => format!("about {h:.1} hours"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    struct Log {
        said: RefCell<Vec<String>>,
        at: Cell<f64>,
        stop: Cell<bool>,
    }

    impl Ui for Log {
        fn info(&self, msg: &str) {
            self.said.borrow_mut().push(msg.into());
        }
        fn confirm(&self, _: &str) -> bool {
            false
        }
        fn progress(&self, _: &str, _: u64, _: u64) {}
        fn working(&self, _: &str, fraction: f64, msg: &str) {
            self.at.set(fraction);
            self.info(msg);
        }
        fn stopped(&self) -> bool {
            self.stop.get()
        }
    }

    #[test]
    fn a_long_search_says_so_once_with_advice() {
        let ui = Log::default();
        let mut w = Watch::new(&ui, "search", "Searching", (0.5, 0.7), 1).warn(9.0, "Do less.".into());
        w.begun = Instant::now().checked_sub(Duration::from_secs(60)).unwrap();
        for done in [100, 200] {
            w.told = None;
            assert!(w.seen(done, 1000));
        }
        let said = ui.said.borrow();
        assert_eq!(said[0], "Searching: 10% done, about 9 minutes left");
        assert_eq!(said[1], "This may take up to about 1.7 hours (an estimate): about 9 minutes for the search, the rest to check a match against other times. Do less.");
        assert_eq!(said[2], "Searching: 20% done, about 4 minutes left");
        assert_eq!(said.len(), 3);
        assert!((ui.at.get() - 0.54).abs() < 1e-9);
    }

    #[test]
    fn a_search_that_slows_down_still_warns() {
        let ui = Log::default();
        let mut w = Watch::new(&ui, "search", "Searching", (0.5, 0.7), 1).warn(0.0, "Do less.".into());
        for (spent, done) in [(10, 500), (400, 510)] {
            w.begun = Instant::now().checked_sub(Duration::from_secs(spent)).unwrap();
            w.told = None;
            w.seen(done, 1000);
        }
        let said = ui.said.borrow();
        assert_eq!(said.iter().filter(|s| s.contains("may take up to about 6 minutes")).count(), 1, "{said:?}");
    }

    #[test]
    fn a_search_made_again_never_moves_the_bar_back() {
        let ui = Log::default();
        let mut w = Watch::new(&ui, "search", "Searching", (0.5, 0.7), 1);
        w.seen(800, 1000);
        w.again();
        w.told = None;
        w.seen(100, 1000);
        assert!((ui.at.get() - 0.66).abs() < 1e-9);
        assert_eq!(*ui.said.borrow(), ["Searching: 80% done", "Searching again without the faintest pass: 10% done"]);
    }

    #[test]
    fn searches_that_are_skipped_do_not_count() {
        let ui = Log::default();
        let mut w = Watch::new(&ui, "decoys", "Checking other times", (0.0, 1.0), 9);
        w.skip();
        w.round += 1;
        w.seen(0, 10);
        assert_eq!(ui.at.get(), 1.0 / 8.0);
    }

    #[test]
    fn a_short_search_does_not_warn_and_can_be_stopped() {
        let ui = Log::default();
        let mut w = Watch::new(&ui, "search", "Searching", (0.5, 0.7), 1).warn(9.0, "Do less.".into());
        assert!(w.seen(500, 1000) && w.seen(600, 1000), "updates come at most once a second");
        assert_eq!(*ui.said.borrow(), ["Searching: 50% done"]);
        ui.stop.set(true);
        assert!(!w.seen(700, 1000) );
    }
}
