//! One server per folder of recordings. Two would both run what waits there, and the second would take the first one's
//! running search for one that a crash cut short.

use std::fs::{File, TryLockError};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};

/// Another server already looks after these recordings.
#[derive(Debug, thiserror::Error)]
#[error("dopplerprint is already running with these recordings{}", .at.map(|a| format!(", at http://{a}/")).unwrap_or_default())]
pub struct AlreadyRunning {
    /// Where, if it answers.
    pub at: Option<SocketAddr>,
}

/// Held as long as this server runs. Freed by the system even after a crash.
#[derive(Debug)]
pub struct Only {
    _lock: Option<File>,
}

/// How long one that is just being closed is waited for.
const CLOSING: Duration = Duration::from_secs(8);

impl Only {
    pub fn claim(jobs: &Path) -> Result<Only> {
        let path = jobs.join("lock");
        let f = File::options().create(true).read(true).append(true).open(&path).with_context(|| format!("opening {}", path.display()))?;
        let until = Instant::now() + CLOSING;
        loop {
            match f.try_lock() {
                Ok(()) => return Ok(Only { _lock: Some(f) }),
                // Some network drives have no locks. Then nothing can be told, as before.
                Err(TryLockError::Error(_)) => return Ok(Only { _lock: None }),
                Err(TryLockError::WouldBlock) => {}
            }
            let at = std::fs::read_to_string(jobs.join("address")).ok().and_then(|a| a.trim().parse().ok()).filter(answers);
            if at.is_some() || Instant::now() >= until {
                return Err(AlreadyRunning { at }.into());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    /// Leaves word of where this server is, in a file of its own: Windows lets nobody read a locked one.
    pub fn tell(&self, jobs: &Path, at: SocketAddr) {
        let _ = std::fs::write(jobs.join("address"), at.to_string());
    }
}

/// Whether a server like this one answers at `at`.
fn answers(at: &SocketAddr) -> bool {
    let ask = || -> std::io::Result<String> {
        let mut s = TcpStream::connect_timeout(at, Duration::from_secs(1))?;
        s.set_read_timeout(Some(Duration::from_secs(2)))?;
        write!(s, "GET /api/info HTTP/1.0\r\nHost: {at}\r\n\r\n")?;
        let mut all = String::new();
        s.take(4096).read_to_string(&mut all)?;
        Ok(all)
    };
    ask().is_ok_and(|a| a.contains("max_upload_bytes"))
}
