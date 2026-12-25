//! What went wrong, in words a person can act on: a full disk or a lost connection reads as such, whatever step met it.

use std::io::ErrorKind;

/// Whether `e` comes from a disk without room left. Some libraries pass on only the system's words, hence the text.
pub fn disk_full(e: &anyhow::Error) -> bool {
    let full = |k| matches!(k, ErrorKind::StorageFull | ErrorKind::QuotaExceeded);
    e.chain().any(|c| c.downcast_ref::<std::io::Error>().is_some_and(|e| full(e.kind())))
        || ["os error 28)", "os error 112)", "os error 122)"].iter().any(|s| format!("{e:#}").contains(s))
}

/// `e` for a person. What isn't recognised is told as it is.
pub fn explain(e: &anyhow::Error) -> String {
    if disk_full(e) {
        return "The disk is full. Free some space and search again. Flight data that was already downloaded is kept.".into();
    }
    match super::http::failure(e) {
        Some(super::http::Failure::NoConnection) => format!(
            "The internet connection failed. Check it and search again. Flight data that was already downloaded is kept. (Details: {})",
            e.root_cause()
        ),
        Some(super::http::Failure::Busy(code)) => {
            format!("The server the flight data comes from isn't working right now (HTTP {code}). Try again in a few minutes.")
        }
        None => format!("{e:#}"),
    }
}

#[cfg(test)]
mod tests {
    use anyhow::{Context, anyhow};

    use super::*;

    #[test]
    fn a_full_disk_is_named_wherever_it_shows() {
        let io = |k: ErrorKind| anyhow::Error::from(std::io::Error::from(k)).context("writing a.json");
        assert!(explain(&io(ErrorKind::StorageFull)).starts_with("The disk is full."));
        assert!(explain(&anyhow!("Parquet error: No space left on device (os error 28)")).starts_with("The disk is full."));
        assert_eq!(explain(&anyhow!("no such file").context("reading a")), "reading a: no such file");
        assert!(!disk_full(&io(ErrorKind::NotFound)));
    }

    #[cfg(feature = "net")]
    #[test]
    fn a_lost_connection_is_told_from_a_busy_server() {
        let net = |e: ureq::Error| Err::<(), _>(e).context("GET https://example.org/a").unwrap_err();
        let said = explain(&net(ureq::Error::HostNotFound));
        assert!(said.starts_with("The internet connection failed.") && !said.contains("https://"), "{said}");
        assert!(explain(&net(ureq::Error::StatusCode(503))).contains("HTTP 503"));
        assert_eq!(explain(&net(ureq::Error::StatusCode(400))), "GET https://example.org/a: http status: 400");
    }
}
