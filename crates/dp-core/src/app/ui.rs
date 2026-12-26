//! How the pipeline talks to the person running it: status lines, download progress and yes/no questions.
//! Everything goes to stderr so stdout stays the report (or `--json`).

use std::cell::Cell;
use std::io::{BufRead, IsTerminal, Write};

pub trait Ui {
    fn info(&self, msg: &str);
    /// A pipeline step starting: short `stage` key, rough overall `fraction` done, and a status line.
    fn step(&self, _stage: &str, _fraction: f64, msg: &str) {
        self.info(msg);
    }
    /// The best match of the search, before the chance check has had its say: nothing to rely on yet.
    fn first_match(&self, _lat: f64, _lon: f64, msg: &str) {
        self.info(msg);
    }
    /// Ask a yes/no question; `false` when nobody can answer.
    fn confirm(&self, question: &str) -> bool;
    fn progress(&self, label: &str, done: u64, total: u64);
    /// How far a long step is: its stage, the rough overall `fraction` done, and a status line. Comes about once a second.
    fn working(&self, _stage: &str, _fraction: f64, _msg: &str) {}
    /// Whether the person asked for the search to stop. Asked about once a second or more.
    fn stopped(&self) -> bool {
        false
    }
    /// Whether small extra files, such as ground heights, may be downloaded without asking.
    fn may_download(&self) -> bool {
        true
    }
}

/// "3.52 GB", "61 MB" or "12 kB".
pub fn size_text(bytes: u64) -> String {
    let b = bytes as f64;
    match bytes {
        999_500_000.. => format!("{:.2} GB", b / 1e9),
        999_001.. => format!("{:.0} MB", b / 1e6),
        _ => format!("{:.0} kB", (b / 1e3).ceil()),
    }
}

pub struct ConsoleUi {
    /// Ask on stdin (only honoured when stdin is a terminal).
    pub interactive: bool,
    pub quiet: bool,
    last_pct: Cell<u64>,
    /// Whether an unfinished progress line is on screen.
    open: Cell<bool>,
}

impl ConsoleUi {
    pub fn new(interactive: bool, quiet: bool) -> Self {
        Self { interactive: interactive && std::io::stdin().is_terminal(), quiet, last_pct: Cell::new(u64::MAX), open: Cell::new(false) }
    }

    /// Clears an unfinished progress line, before something else is printed.
    pub fn close(&self) {
        if self.open.replace(false) {
            eprint!("\r{:74}\r", "");
        }
    }
}

impl Ui for ConsoleUi {
    fn info(&self, msg: &str) {
        if !self.quiet {
            self.close();
            eprintln!("{msg}");
        }
    }

    fn working(&self, _: &str, _: f64, msg: &str) {
        if !self.quiet && std::io::stderr().is_terminal() {
            self.open.set(true);
            eprint!("\r  {msg:<70}");
            let _ = std::io::stderr().flush();
        }
    }

    fn confirm(&self, question: &str) -> bool {
        if !self.interactive {
            return false;
        }
        eprint!("{question} [y/N] ");
        let _ = std::io::stderr().flush();
        let mut line = String::new();
        std::io::stdin().lock().read_line(&mut line).is_ok() && matches!(line.trim(), "y" | "Y" | "yes" | "Yes")
    }

    fn progress(&self, label: &str, done: u64, total: u64) {
        if self.quiet || total == 0 {
            return;
        }
        let pct = done * 100 / total;
        if pct == self.last_pct.replace(pct) {
            return;
        }
        let end = if done >= total { "\n" } else { "" };
        eprint!("\r  {label}: {pct:>3}% of {}{end}", size_text(total));
        let _ = std::io::stderr().flush();
    }
}

/// Silent and never agrees; for tests and library callers that pass `yes`.
pub struct QuietUi;

impl Ui for QuietUi {
    fn info(&self, _: &str) {}
    fn confirm(&self, _: &str) -> bool {
        false
    }
    fn progress(&self, _: &str, _: u64, _: u64) {}
}

#[cfg(test)]
mod tests {
    use super::size_text;

    #[test]
    fn small_files_are_not_shown_as_zero_gigabytes() {
        assert_eq!(size_text(3_521_000_000), "3.52 GB");
        assert_eq!(size_text(61_200_000), "61 MB");
        assert_eq!([999_999_999, 999_499_999, 999_999, 999_499, 999_000, 400_000, 1, 0].map(size_text), ["1.00 GB", "999 MB", "1 MB", "1 MB", "999 kB", "400 kB", "1 kB", "0 kB"]);
    }
}
