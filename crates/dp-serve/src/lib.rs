//! `dopplerprint serve`: a local drag-and-drop web app in front of a [`LocateBackend`].

mod assets;
mod backend;
mod fake;
mod http;
mod jobs;
mod only;
mod phone;
mod upload;

pub use backend::*;
pub use fake::FakeBackend;
pub use only::AlreadyRunning;

use anyhow::{Context, Result};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread::JoinHandle;

#[derive(clap::Args, Clone, Debug)]
pub struct ServeArgs {
    /// Address to listen on. Keep the default unless you know you want other devices to reach it.
    #[arg(long, default_value = "127.0.0.1")]
    pub host: String,
    /// Port; if taken, the next free one of the following ten is used. 0 picks any free port.
    #[arg(long, default_value_t = 8737)]
    pub port: u16,
    /// Open the page in the default browser once the server is up.
    #[arg(long)]
    pub open: bool,
    /// Where uploads, progress and results are kept [default: <cache>/dopplerprint/jobs].
    #[arg(long)]
    pub jobs: Option<PathBuf>,
    /// Largest accepted upload, MB; for "Find a plane", its recordings together. Flight logs are never over 50.
    #[arg(long, default_value_t = 1024)]
    pub max_upload_mb: u64,
}

pub struct Handle {
    pub addr: SocketAddr,
    server: Arc<tiny_http::Server>,
    accept: JoinHandle<()>,
    _only: only::Only,
}

impl Handle {
    pub fn url(&self) -> String {
        format!("http://{}/", self.addr)
    }

    pub fn stop(self) {
        self.server.unblock();
        let _ = self.accept.join();
    }

    pub fn wait(self) {
        let _ = self.accept.join();
    }
}

/// `$XDG_CACHE_HOME/dopplerprint`, else `~/.cache/dopplerprint`, else `%LOCALAPPDATA%\dopplerprint`.
pub fn default_cache_dir() -> PathBuf {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    env("XDG_CACHE_HOME")
        .or_else(|| env("HOME").map(|h| h.join(".cache")))
        .or_else(|| env("LOCALAPPDATA"))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("dopplerprint")
}

/// Binds, recovers persisted jobs, starts the worker and the accept loop; returns immediately.
pub fn start(args: &ServeArgs, backend: Box<dyn LocateBackend>) -> Result<Handle> {
    let jobs_dir = args.jobs.clone().unwrap_or_else(|| default_cache_dir().join("jobs"));
    let store = Arc::new(jobs::Store::open(&jobs_dir)?);
    let only = only::Only::claim(&jobs_dir)?;
    store.drop_looks();
    tidy(&store);
    let queue = Arc::new(jobs::Queue::default());
    for id in store.recover() {
        queue.push(id);
    }
    let (server, addr) = bind(&args.host, args.port)?;
    only.tell(&jobs_dir, addr);
    let server = Arc::new(server);
    let backend: Arc<dyn LocateBackend> = Arc::from(backend);
    jobs::spawn_worker(store.clone(), queue.clone(), backend.clone());

    let loopback = addr.ip().is_loopback();
    let hosts = (!addr.ip().is_unspecified()).then(|| {
        let own = host_literal(&addr);
        let mut names = vec![own.as_str()];
        if loopback {
            names.extend(["localhost", "127.0.0.1", "[::1]"]);
        }
        host_headers(&names, addr.port())
    });
    let ctx = Arc::new(http::Ctx { store, queue, backend, max_upload: args.max_upload_mb.saturating_mul(1024 * 1024), hosts, looks: Default::default(), phone: loopback.then(Default::default), key: None });
    let accept = http::accept(server.clone(), ctx)?;
    Ok(Handle { addr, server, accept, _only: only })
}

/// Deletes flight logs that no recording uses once they are old enough, now and every hour for as long as the app runs.
fn tidy(store: &Arc<jobs::Store>) {
    let store = Arc::downgrade(store);
    let _ = std::thread::Builder::new().name("dp-serve-tidy".into()).spawn(move || {
        while let Some(s) = store.upgrade() {
            s.drop_unused_logs(http::LOG_KEPT_S);
            drop(s);
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    });
}

/// `Host` headers of a page opened at one of `names`. A browser leaves the port out when it is the usual one.
fn host_headers(names: &[&str], port: u16) -> Vec<String> {
    let bare = names.iter().filter(|_| port == 80).map(|n| n.to_string());
    names.iter().map(|n| format!("{n}:{port}")).chain(bare).collect()
}

/// Prints a line. `println!` would end the app when that goes to a file and the disk is full.
fn say(line: &str) {
    use std::io::Write;
    let mut out = std::io::stdout();
    let _ = writeln!(out, "{line}").and_then(|()| out.flush());
}

/// Serves until the process is killed.
pub fn run(args: ServeArgs, backend: Box<dyn LocateBackend>) -> Result<()> {
    let started = start(&args, backend);
    // Started twice: the one that runs has the recordings, so show that one.
    if let Err(e) = &started
        && let Some(AlreadyRunning { at: Some(at) }) = e.downcast_ref()
    {
        say(&format!("{e}. Showing that one."));
        if args.open {
            open_browser(&format!("http://{at}/"));
        }
        return Ok(());
    }
    let handle = started?;
    let url = handle.url();
    say(&format!("dopplerprint is running at {url}  (Ctrl+C to stop)"));
    if !handle.addr.ip().is_loopback() {
        say(&format!("Warning: listening beyond this computer; anyone who can reach {url} can upload and see results."));
    }
    if args.open {
        open_browser(&url);
    }
    handle.wait();
    Ok(())
}

fn bind(host: &str, port: u16) -> Result<(tiny_http::Server, SocketAddr)> {
    let tries = if port == 0 { 1 } else { 11 };
    let mut last = None;
    for p in (0..tries).filter_map(|i| port.checked_add(i)) {
        match tiny_http::Server::http((host, p)) {
            Ok(s) => {
                let addr = s.server_addr().to_ip().context("server has no IP address")?;
                return Ok((s, addr));
            }
            Err(e) => last = Some(e),
        }
    }
    Err(anyhow::anyhow!("{}", last.map(|e| e.to_string()).unwrap_or_default()))
        .with_context(|| format!("couldn't listen on {host}:{port} (or the next {} ports)", tries - 1))
}

fn host_literal(addr: &SocketAddr) -> String {
    match addr {
        SocketAddr::V4(a) => a.ip().to_string(),
        SocketAddr::V6(a) => format!("[{}]", a.ip()),
    }
}

fn open_browser(url: &str) {
    let mut cmd = if cfg!(target_os = "windows") {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", ""]);
        c
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else {
        std::process::Command::new("xdg-open")
    };
    if cmd.arg(url).spawn().is_err() {
        say(&format!("Couldn't open a browser; visit {url} yourself."));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_usual_port_is_left_out_by_browsers() {
        assert_eq!(super::host_headers(&["127.0.0.1", "localhost"], 80), ["127.0.0.1:80", "localhost:80", "127.0.0.1", "localhost"]);
        assert_eq!(super::host_headers(&["[::1]"], 8737), ["[::1]:8737"]);
    }
}
