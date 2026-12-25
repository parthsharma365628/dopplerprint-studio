//! Blocking HTTPS (ureq + rustls) behind the `net` feature. Downloads stream to `<name>.part`, resume with a
//! Range request, are checked against the expected size and only then renamed into place.

use std::path::Path;

use anyhow::Result;

/// A file that can be read in parts.
pub struct Found {
    /// Address after redirects.
    pub at: String,
    pub size: u64,
    /// The server's name for this version of it, if it gives one.
    pub etag: String,
}

/// Bytes done and total for one file. An error ends the download; what has arrived is kept for the next try.
pub type Progress<'a> = &'a mut dyn FnMut(u64, u64) -> Result<()>;

/// Shown while a lost connection is waited for.
pub const LOST: &str = "The connection was lost. Trying again for about two minutes; nothing has to be done if it comes back";

/// Shown once it has come back.
pub const BACK: &str = "The connection is back; going on where it stopped";

/// How long to wait before each new try after the connection was lost (s): some two minutes in all, long enough for
/// Wi-Fi to come back or a router to restart.
pub const WAITS_S: [u64; 7] = [1, 2, 5, 10, 20, 30, 45];

/// Sleeps for `wait`, but no longer than `stopped` allows.
pub fn pause(wait: std::time::Duration, stopped: &dyn Fn() -> bool) {
    let until = std::time::Instant::now() + wait;
    while !stopped() {
        let left = until.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            break;
        }
        std::thread::sleep(left.min(std::time::Duration::from_millis(200)));
    }
}

pub fn user_agent() -> String {
    format!("dopplerprint/{} (+https://github.com/Hexay/dopplerprint)", env!("CARGO_PKG_VERSION"))
}

#[cfg(feature = "net")]
mod imp {
    use std::io::{Read, Write};
    use std::path::Path;
    use std::sync::OnceLock;
    use std::time::Duration;

    use anyhow::{Context, Result, bail, ensure};
    use ureq::ResponseExt;

    use super::{Failure, Found, Progress};

    pub enum Fetched {
        Json(serde_json::Value),
        NotFound,
    }

    /// Trusts the certificates the computer trusts, so downloads also work behind antivirus or company proxies that
    /// re-sign HTTPS with a certificate of their own.
    pub fn tls() -> ureq::tls::TlsConfig {
        ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build()
    }

    /// One pool of connections for the whole process.
    fn agent() -> &'static ureq::Agent {
        static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
        AGENT.get_or_init(|| {
            ureq::Agent::config_builder()
                .user_agent(super::user_agent())
                .timeout_connect(Some(Duration::from_secs(20)))
                .timeout_per_read(Some(Duration::from_secs(30)))
                .max_idle_connections(2 * super::MAX_PARALLEL)
                .max_idle_connections_per_host(super::MAX_PARALLEL)
                .tls_config(tls())
                .build()
                .into()
        })
    }

    /// Where `url` ends up after redirects; `None` for 404.
    pub fn resolve(url: &str) -> Result<Option<Found>> {
        let mut resp = match agent().get(url).header("Range", "bytes=0-0").call() {
            Ok(r) => r,
            Err(ureq::Error::StatusCode(404)) => return Ok(None),
            Err(e) => return Err(e).with_context(|| format!("GET {url}")),
        };
        let total = resp.headers().get("content-range").and_then(|v| v.to_str().ok()?.rsplit_once('/')?.1.parse().ok());
        let total = total.with_context(|| format!("{url}: the server doesn't serve parts of files"))?;
        let at = resp.get_uri().to_string();
        let etag = resp.headers().get("etag").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        // One byte; reading it lets the connection be used again.
        resp.body_mut().with_config().limit(64).read_to_vec()?;
        Ok(Some(Found { at, size: total, etag }))
    }

    /// Exactly `n` bytes of `url` from `off`.
    pub fn range(url: &str, off: u64, n: usize) -> Result<Vec<u8>> {
        if n == 0 {
            return Ok(Vec::new());
        }
        let last = off + n as u64 - 1;
        let req = agent().get(url).header("Range", format!("bytes={off}-{last}"));
        let mut resp = req.config().http_status_as_error(false).build().call()?;
        let header = |name: &str| resp.headers().get(name).and_then(|v| v.to_str().ok()).unwrap_or("");
        match resp.status().as_u16() {
            206 => ensure!(super::starts_at(header("content-range"), off), "the server sent another part of the file than asked for"),
            200 => bail!("the server ignored a request for part of a file"),
            code => {
                // The caller tries again; this is how long the server wants it to wait.
                std::thread::sleep(super::wait_for(header("retry-after")));
                bail!("the server answered with code {code}");
            }
        }
        let body = resp.body_mut().with_config().limit(n as u64 + 1).read_to_vec()?;
        ensure!(body.len() == n, "got {} of {n} bytes", body.len());
        Ok(body)
    }

    pub fn get_json(url: &str, query: &[(&str, &str)]) -> Result<Fetched> {
        let req = agent().get(url).query_pairs(query.iter().copied());
        match req.call() {
            Ok(mut r) => Ok(Fetched::Json(serde_json::from_str(&r.body_mut().read_to_string()?)?)),
            Err(ureq::Error::StatusCode(404)) => Ok(Fetched::NotFound),
            Err(ureq::Error::StatusCode(code @ (403 | 429))) => Err(super::Refused(code)).with_context(|| format!("GET {url}")),
            Err(e) => Err(e).with_context(|| format!("GET {url}")),
        }
    }

    pub fn failure(e: &anyhow::Error) -> Option<Failure> {
        e.chain().find_map(|c| match c.downcast_ref::<ureq::Error>() {
            Some(ureq::Error::StatusCode(code)) => matches!(code, 408 | 429 | 500..=599).then_some(Failure::Busy(*code)),
            // A certificate that isn't trusted won't be a moment later either.
            Some(ureq::Error::Io(e)) => (e.kind() != std::io::ErrorKind::InvalidData).then_some(Failure::NoConnection),
            Some(ureq::Error::Timeout(_) | ureq::Error::HostNotFound | ureq::Error::ConnectionFailed) => Some(Failure::NoConnection),
            _ => c.is::<super::CutShort>().then_some(Failure::NoConnection),
        })
    }

    pub fn download(url: &str, dest: &Path, size: Option<u64>, waits_s: &[u64], progress: Progress<'_>) -> Result<()> {
        // Left by an app that was closed in the middle of it.
        let _ = std::fs::remove_file(beside(dest, "unsure"));
        let mut waits = waits_s.iter();
        let mut best = 0;
        loop {
            let mut got = 0;
            let tried = attempt(url, dest, size, &mut |done, total| {
                got = done;
                progress(done, total)
            });
            let Err(e) = tried else { return Ok(()) };
            // A connection that keeps breaking but gets further each time is given its full patience again.
            if got > best {
                (best, waits) = (got, waits_s.iter());
            }
            let Some(wait) = waits.next().filter(|_| failure(&e).is_some()) else { return Err(e) };
            let mut halt = None;
            for _ in 0..wait * 5 {
                halt = halt.or(progress(best, size.unwrap_or(0)).err());
                if halt.is_some() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            if let Some(e) = halt {
                return Err(e);
            }
        }
    }

    /// `a.bin.part` for `a.bin`.
    fn beside(dest: &Path, what: &str) -> std::path::PathBuf {
        dest.with_extension(format!("{}.{what}", dest.extension().and_then(|e| e.to_str()).unwrap_or("")))
    }

    /// Removes the file when dropped, if it still has that name.
    struct Unsure<'a>(&'a Path);

    impl Drop for Unsure<'_> {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(self.0);
        }
    }

    fn attempt(url: &str, dest: &Path, size: Option<u64>, progress: Progress<'_>) -> Result<()> {
        if dest.metadata().is_ok_and(|m| size.is_none_or(|s| m.len() == s)) {
            return Ok(());
        }
        let expected = size.unwrap_or(super::MAX_UNSIZED);
        let part = beside(dest, "part");
        let mut have = if size.is_some() { part.metadata().map_or(0, |m| m.len()) } else { 0 };
        if have > expected {
            std::fs::remove_file(&part)?;
            have = 0;
        }
        // All there already, only not renamed: the app was closed at that moment. Asking for the bytes after the last is an error.
        if have > 0 && have == expected {
            return Ok(crate::files::rename(&part, dest)?);
        }
        let mut req = agent().get(url);
        if have > 0 {
            req = req.header("Range", format!("bytes={have}-"));
        }
        let mut resp = req.call().with_context(|| format!("GET {url}"))?;
        let header = |name: &str| resp.headers().get(name).and_then(|v| v.to_str().ok()).unwrap_or("");
        // Whether the answer itself says that it is the file. One that doesn't may be a sign-in page, and what came of it must
        // never be gone on with.
        let mut sure = true;
        if resp.status().as_u16() != 206 {
            have = 0;
            // A hotel or company network can answer with a page of its own, which must not be taken for the file.
            let len: Option<u64> = header("content-length").parse().ok();
            ensure!(size.is_none() || len.is_none_or(|n| n == expected), "{url}: the server sent something else than the file asked for");
            sure = len.is_some();
        } else {
            ensure!(super::starts_at(header("content-range"), have), "the server sent another part of the file than asked for");
        }
        let part = if sure || size.is_none() { part } else { beside(dest, "unsure") };
        let _unsure = (!sure).then(|| Unsure(&part));
        let mut file = std::fs::OpenOptions::new().create(true).append(have > 0).write(true).truncate(have == 0).open(&part)?;
        let mut reader = resp.body_mut().as_reader();
        let mut buf = vec![0u8; 1 << 20];
        let mut done = have;
        loop {
            let n = reader.read(&mut buf).map_err(ureq::Error::from).with_context(|| format!("reading {url}"))?;
            if n == 0 {
                break;
            }
            done += n as u64;
            if done > expected {
                bail!("{url} is larger than the expected {expected} bytes; refusing it");
            }
            file.write_all(&buf[..n])?;
            progress(done, size.unwrap_or(0))?;
        }
        file.sync_all()?;
        if size.is_some_and(|s| done != s) {
            return Err(super::CutShort { done, expected }).with_context(|| format!("reading {url}"));
        }
        // Windows neither renames nor removes a file that is open.
        drop(file);
        crate::files::rename(&part, dest)?;
        Ok(())
    }
}

#[cfg(not(feature = "net"))]
mod imp {
    use std::path::Path;

    use anyhow::{Result, bail};

    use super::{Failure, Found, Progress};

    pub enum Fetched {
        Json(serde_json::Value),
        NotFound,
    }

    pub fn failure(_: &anyhow::Error) -> Option<Failure> {
        None
    }

    const OFF: &str = "this build of dopplerprint has no network support (dp-core feature `net`)";

    pub fn get_json(_: &str, _: &[(&str, &str)]) -> Result<Fetched> {
        bail!(OFF)
    }

    pub fn resolve(_: &str) -> Result<Option<Found>> {
        bail!(OFF)
    }

    pub fn range(_: &str, _: u64, _: usize) -> Result<Vec<u8>> {
        bail!(OFF)
    }

    pub fn download(_: &str, _: &Path, _: Option<u64>, _: &[u64], _: Progress<'_>) -> Result<()> {
        bail!(OFF)
    }
}

pub use imp::{Fetched, failure, range, resolve};
#[cfg(feature = "net")]
pub(crate) use imp::tls;

/// A failure that another try may get past: nothing on this computer is at fault.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    NoConnection,
    /// The server's code.
    Busy(u16),
}

/// Longest wait a server can ask for before a request is made again.
const MAX_WAIT_S: u64 = 60;

/// Whether `Content-Range: bytes 100-199/5000` starts at `off`.
#[cfg_attr(not(feature = "net"), allow(dead_code))]
fn starts_at(content_range: &str, off: u64) -> bool {
    content_range.strip_prefix("bytes ").and_then(|r| r.split_once('-')?.0.parse().ok()) == Some(off)
}

/// `Retry-After` in seconds. Its other form, a date, counts as not given.
#[cfg_attr(not(feature = "net"), allow(dead_code))]
fn wait_for(retry_after: &str) -> std::time::Duration {
    std::time::Duration::from_secs(retry_after.trim().parse().unwrap_or(0).min(MAX_WAIT_S))
}

/// Most requests made at once.
pub const MAX_PARALLEL: usize = 16;

/// Cap for a download whose size isn't listed in advance.
#[cfg(feature = "net")]
const MAX_UNSIZED: u64 = 100_000_000;

/// The server won't answer now, mostly because it was asked too often.
#[derive(Debug, thiserror::Error)]
#[error("the server refused (HTTP {0}); it may have been asked too often, so try again in an hour")]
pub struct Refused(pub u16);

/// The connection closed before the whole file had come.
#[derive(Debug, thiserror::Error)]
#[error("got {done} of {expected} bytes (rerun to resume)")]
#[cfg_attr(not(feature = "net"), allow(dead_code))]
struct CutShort {
    done: u64,
    expected: u64,
}

/// GET a JSON document; 404 is `Fetched::NotFound`, other failures are errors.
pub fn get_json(url: &str, query: &[(&str, &str)]) -> Result<Fetched> {
    imp::get_json(url, query)
}

/// Download `url` to `dest`. With a listed `size` the file must match it exactly and a previous `.part` is
/// resumed; without one it is capped at `MAX_UNSIZED`. A lost connection is waited for (`WAITS_S`).
pub fn download(url: &str, dest: &Path, size: Option<u64>, progress: Progress<'_>) -> Result<()> {
    imp::download(url, dest, size, &WAITS_S, progress)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_answers_are_checked() {
        assert!(starts_at("bytes 100-199/5000", 100) && starts_at("bytes 0-0/*", 0));
        assert!(!starts_at("bytes 0-99/5000", 100) && !starts_at("", 0));
        let s = |v| wait_for(v).as_secs();
        assert_eq!((s("7"), s("100000"), s(""), s("Wed, 21 Oct 2026 07:28:00 GMT")), (7, MAX_WAIT_S, 0, 0));
    }

    /// Answers each request in turn from `answers` (head, body) and gives back what was asked for.
    #[cfg(feature = "net")]
    fn server(answers: Vec<(String, Vec<u8>)>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/a", l.local_addr().unwrap());
        let t = std::thread::spawn(move || {
            let answer = |(head, body): (String, Vec<u8>)| {
                let (mut c, _) = l.accept().unwrap();
                let mut asked = [0; 2000];
                let n = c.read(&mut asked).unwrap();
                write!(c, "HTTP/1.1 {head}\r\nConnection: close\r\n\r\n").and_then(|()| c.write_all(&body)).unwrap();
                String::from_utf8_lossy(&asked[..n]).to_lowercase()
            };
            answers.into_iter().map(answer).collect()
        });
        (url, t)
    }

    #[cfg(feature = "net")]
    #[test]
    fn a_download_goes_on_where_the_connection_broke() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("a.bin");
        let of = |head: &str, body: &[u8]| (head.to_string(), body.to_vec());
        let (url, t) = server(vec![
            of("200 OK\r\nContent-Length: 9", b"abc"),
            of("503 Busy\r\nContent-Length: 0", b""),
            of("206 Part\r\nContent-Length: 6\r\nContent-Range: bytes 3-8/9", b"def"),
            of("206 Part\r\nContent-Length: 3\r\nContent-Range: bytes 6-8/9", b"ghi"),
        ]);
        imp::download(&url, &dest, Some(9), &[0, 0], &mut |_, _| Ok(())).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"abcdefghi");
        let asked = t.join().unwrap();
        assert!(!asked[0].contains("range:") && asked[2].contains("range: bytes=3-") && asked[3].contains("range: bytes=6-"), "{asked:?}");
    }

    #[cfg(feature = "net")]
    #[test]
    fn a_finished_part_only_needs_its_name_and_a_sign_in_page_is_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("a.bin");
        std::fs::write(dir.path().join("a.bin.part"), b"abcdefghi").unwrap();
        // Nobody listens there, and nobody is asked.
        imp::download("http://127.0.0.1:9/a", &dest, Some(9), &[], &mut |_, _| Ok(())).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"abcdefghi");
        std::fs::remove_file(&dest).unwrap();
        let (url, t) = server(vec![("200 OK\r\nContent-Length: 4".into(), b"<htm".to_vec())]);
        let e = imp::download(&url, &dest, Some(9), &[0], &mut |_, _| Ok(())).unwrap_err();
        assert!(e.to_string().contains("something else"), "{e:#}");
        assert!(!dest.exists() && !dir.path().join("a.bin.part").exists());
        t.join().unwrap();
    }

    /// Without a length the page looks like the beginning of the file.
    #[cfg(feature = "net")]
    #[test]
    fn a_page_without_a_length_is_not_gone_on_with() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("a.bin");
        let (url, t) = server(vec![("200 OK".into(), b"<htm".to_vec()), ("200 OK\r\nContent-Length: 9".into(), b"abcdefghi".to_vec())]);
        imp::download(&url, &dest, Some(9), &[0], &mut |_, _| Ok(())).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"abcdefghi");
        assert!(!t.join().unwrap()[1].contains("range:"));
        // One that was left when the app was closed goes with the next download.
        std::fs::remove_file(&dest).unwrap();
        std::fs::write(dir.path().join("a.bin.unsure"), "<htm").unwrap();
        std::fs::write(dir.path().join("a.bin.part"), "abcdefghi").unwrap();
        imp::download("http://127.0.0.1:9/a", &dest, Some(9), &[], &mut |_, _| Ok(())).unwrap();
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[cfg(feature = "net")]
    #[test]
    fn a_wait_for_the_connection_can_be_stopped() {
        let dir = tempfile::tempdir().unwrap();
        let begun = std::time::Instant::now();
        let e = imp::download("http://127.0.0.1:9/a", &dir.path().join("a"), Some(9), &[60], &mut |_, _| anyhow::bail!("stop")).unwrap_err();
        assert_eq!(e.to_string(), "stop");
        assert!(begun.elapsed().as_secs() < 20);
        let e = imp::download("http://127.0.0.1:9/a", &dir.path().join("a"), Some(9), &[], &mut |_, _| Ok(())).unwrap_err();
        assert_eq!(failure(&e), Some(Failure::NoConnection), "{e:#}");
    }

    /// A server on this computer that refuses once, then answers with the wrong part, then the right one.
    #[cfg(feature = "net")]
    #[test]
    fn a_wrong_part_is_refused() {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/a", l.local_addr().unwrap());
        let t = std::thread::spawn(move || {
            for head in ["503 Busy\r\nRetry-After: 1", "206 Part\r\nContent-Range: bytes 0-3/9", "206 Part\r\nContent-Range: bytes 4-7/9"] {
                let (mut c, _) = l.accept().unwrap();
                let _ = c.read(&mut [0; 2000]).unwrap();
                write!(c, "HTTP/1.1 {head}\r\nContent-Length: 4\r\nConnection: close\r\n\r\nabcd").unwrap();
            }
        });
        let begun = std::time::Instant::now();
        assert!(range(&url, 4, 4).unwrap_err().to_string().contains("503"));
        assert!(begun.elapsed().as_secs_f64() >= 1.0);
        assert!(range(&url, 4, 4).unwrap_err().to_string().contains("another part"));
        assert_eq!(range(&url, 4, 4).unwrap(), b"abcd");
        assert!(range(&url, 4, 0).unwrap().is_empty());
        t.join().unwrap();
    }
}
