//! HTTP for DEM tiles: size probe and streamed download to `.part` then rename.
//! TODO: merge with app's download helper (same ureq agent setup).

use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};

/// What the server says about a tile URL.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remote {
    /// Exists; `Content-Length` when the server sent one.
    Available(Option<u64>),
    /// 404: S3 answers this for tiles that do not exist (open ocean, outside coverage).
    Missing,
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .tls_config(crate::app::http::tls())
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(15)))
        // Per read, not for the whole tile: on a slow line 60 MB take longer than any limit that would still be of use.
        .timeout_per_read(Some(Duration::from_secs(60)))
        .user_agent(concat!("dopplerprint/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// `from_s3`: a company's web filter also refuses, and says nothing about the tile. Nor does a 403 of S3: both stores answer 404 for a tile they lack. S3 always names the request.
fn status(url: &str, code: u16, from_s3: bool) -> Result<Option<Remote>> {
    match code {
        200 => Ok(None),
        404 if from_s3 => Ok(Some(Remote::Missing)),
        _ => bail!("{url}: HTTP {code}"),
    }
}

fn from_s3<B>(r: &ureq::http::Response<B>) -> bool {
    r.headers().contains_key("x-amz-request-id")
}

pub fn probe(url: &str) -> Result<Remote> {
    let resp = agent().head(url).call().with_context(|| format!("HEAD {url}"))?;
    if let Some(r) = status(url, resp.status().as_u16(), from_s3(&resp))? {
        return Ok(r);
    }
    let len = resp.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse().ok());
    Ok(Remote::Available(len))
}

/// Streams `url` into `dst` (via `dst.part`), refusing bodies over `max_bytes` and anything that is not a
/// TIFF. `progress(done, total)` is called as bytes arrive.
pub fn download(url: &str, dst: &Path, max_bytes: u64, progress: &mut dyn FnMut(u64, Option<u64>)) -> Result<Remote> {
    let mut resp = agent().get(url).call().with_context(|| format!("GET {url}"))?;
    if let Some(r) = status(url, resp.status().as_u16(), from_s3(&resp))? {
        return Ok(r);
    }
    let total = resp.body().content_length();
    if let Some(t) = total {
        ensure!(t <= max_bytes, "{url}: {t} bytes exceeds the {max_bytes}-byte limit");
    }
    // A name of its own, since two searches may want the same tile at once.
    let part = dst.with_extension(format!("{}.part", std::process::id()));
    let mut out = std::fs::File::create(&part).with_context(|| format!("creating {}", part.display()))?;
    let mut reader = resp.body_mut().with_config().limit(max_bytes).reader();
    let (mut buf, mut done) = (vec![0u8; 1 << 20], 0u64);
    let result: Result<()> = (|| {
        loop {
            let n = reader.read(&mut buf).with_context(|| format!("reading {url}"))?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])?;
            done += n as u64;
            progress(done, total);
        }
        ensure!(total.is_none_or(|t| t == done), "{url}: got {done} of {total:?} bytes");
        out.sync_all()?;
        let mut head = [0u8; 4];
        std::fs::File::open(&part)?.read_exact(&mut head).ok();
        ensure!(is_tiff_magic(&head), "{url}: response is not a TIFF");
        Ok(())
    })();
    if let Err(e) = result {
        std::fs::remove_file(&part).ok();
        return Err(e);
    }
    crate::files::rename(&part, dst).with_context(|| format!("renaming {}", part.display()))?;
    Ok(Remote::Available(Some(done)))
}

/// Classic or BigTIFF header, either byte order.
pub fn is_tiff_magic(b: &[u8]) -> bool {
    matches!(b.get(..4), Some(b"II*\0" | b"MM\0*" | b"II+\0" | b"MM\0+"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_the_store_itself_can_say_that_a_tile_does_not_exist() {
        use super::{Remote, status};
        assert_eq!(status("u", 404, true).unwrap(), Some(Remote::Missing));
        assert_eq!(status("u", 200, false).unwrap(), None);
        assert!(status("u", 404, false).is_err() && status("u", 403, true).is_err() && status("u", 503, true).is_err());
    }

    #[test]
    fn tiff_magic() {
        assert!(super::is_tiff_magic(b"II*\0\x08\0\0\0"));
        assert!(super::is_tiff_magic(b"MM\0*"));
        assert!(!super::is_tiff_magic(b"<?xml"));
        assert!(!super::is_tiff_magic(b"II"));
    }
}
