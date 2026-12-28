/// `println!`, except that a reader that has seen enough (`| head`) is no error.
macro_rules! say {
    ($($t:tt)*) => {
        $crate::cmd::print(&format!("{}\n", format_args!($($t)*)))?
    };
}

pub mod calibrate;
pub mod compare;
pub mod discover;
pub mod eval;
pub mod flights;
pub mod hum;
pub mod ingest;
pub mod locate;
pub mod serve;
pub mod serve_backend;
pub mod sim;
pub mod tracks;

/// Writes `text` to the standard output.
pub fn print(text: &str) -> std::io::Result<()> {
    unless_closed(std::io::stdout().lock(), text)
}

fn unless_closed(mut out: impl std::io::Write, text: &str) -> std::io::Result<()> {
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        r => r,
    }
}

/// A number of GB, for clap: `nan` and `inf` are numbers to Rust, and would close or lift a limit.
pub fn gb(s: &str) -> Result<f64, String> {
    s.parse().ok().filter(|v: &f64| v.is_finite() && *v >= 0.0).ok_or_else(|| "give a number of GB, 0 or more".into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_a_closed_pipe_is_no_error() {
        struct Fails(std::io::ErrorKind);
        impl std::io::Write for Fails {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(self.0.into())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        assert!(super::unless_closed(Fails(std::io::ErrorKind::BrokenPipe), "x").is_ok());
        assert!(super::unless_closed(Fails(std::io::ErrorKind::StorageFull), "x").is_err());
    }

    #[test]
    fn a_limit_is_a_real_number() {
        assert_eq!((super::gb("20"), super::gb("0")), (Ok(20.0), Ok(0.0)));
        for bad in ["nan", "inf", "-1", "x"] {
            assert!(super::gb(bad).is_err(), "{bad}");
        }
    }
}
