//! "Use your phone": a second address on the home network, for the phone's own browser.
//!
//! It is off until someone at this computer turns it on, and ends with the program. Browsers give a page the microphone
//! only over https, so it has a certificate of its own, made on the spot and never saved. No authority vouches for it, so the
//! phone warns once. The address carries a secret, which the phone gets from the code on this computer's screen.

use crate::http::{self, Ctx};
use anyhow::{Context, Result, anyhow};
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

/// First port tried, then the nine after it, then any free one.
const PORT: u16 = 8747;

/// The phone address, when it is on.
#[derive(Default)]
pub struct Switch(Mutex<Option<On>>);

pub struct On {
    pub url: String,
    server: Arc<tiny_http::Server>,
}

impl Drop for On {
    fn drop(&mut self) {
        self.server.unblock();
    }
}

impl Switch {
    fn lock(&self) -> MutexGuard<'_, Option<On>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn url(&self) -> Option<String> {
        self.lock().as_ref().map(|o| o.url.clone())
    }

    pub fn off(&self) {
        *self.lock() = None;
    }

    /// Turns it on at `ip`, or at this computer's address on its network. Already on there: nothing changes, so a phone keeps its access.
    pub fn on(&self, ctx: &Ctx, ip: Option<IpAddr>) -> Result<String> {
        let ip = ip.or_else(lan_ip).ok_or_else(|| anyhow!("This computer isn't on a network. Connect it to the same Wi-Fi as the phone."))?;
        let mut now = self.lock();
        if let Some(o) = now.as_ref()
            && o.server.server_addr().to_ip().is_some_and(|a| a.ip() == ip)
        {
            return Ok(o.url.clone());
        }
        *now = None;
        let (server, addr) = listen(ip)?;
        let key = secret()?;
        let url = format!("https://{addr}/open/{key}");
        let server = Arc::new(server);
        let ctx = Arc::new(Ctx {
            store: ctx.store.clone(),
            queue: ctx.queue.clone(),
            backend: ctx.backend.clone(),
            max_upload: ctx.max_upload,
            hosts: Some(vec![addr.to_string()]),
            looks: Default::default(),
            phone: None,
            key: Some(key),
        });
        http::accept(server.clone(), ctx)?;
        *now = Some(On { url: url.clone(), server });
        Ok(url)
    }
}

/// This computer's address on its network. Nothing is sent: a UDP socket only picks the way out.
fn lan_ip() -> Option<IpAddr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

fn listen(ip: IpAddr) -> Result<(tiny_http::Server, SocketAddr)> {
    let ssl = certificate(ip)?;
    let mut last = None;
    for port in (PORT..PORT + 10).chain([0]) {
        match tiny_http::Server::https((ip, port), ssl.clone()) {
            Ok(s) => {
                let addr = s.server_addr().to_ip().context("server has no IP address")?;
                return Ok((s, addr));
            }
            Err(e) => last = Some(e),
        }
    }
    Err(anyhow!("Couldn't open an address for the phone: {}", last.map_or_else(String::new, |e| e.to_string())))
}

fn certificate(ip: IpAddr) -> Result<tiny_http::SslConfig> {
    let year = 1970 + (SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() / 31_556_952) as i32;
    let mut p = rcgen::CertificateParams::new(vec![ip.to_string()])?;
    // iPhones turn down certificates that are valid for longer than 825 days.
    (p.not_before, p.not_after) = (rcgen::date_time_ymd(year - 1, 12, 1), rcgen::date_time_ymd(year + 1, 2, 1));
    p.distinguished_name.push(rcgen::DnType::CommonName, "Dopplerprint on this network");
    p.extended_key_usages.push(rcgen::ExtendedKeyUsagePurpose::ServerAuth);
    let key = rcgen::KeyPair::generate()?;
    Ok(tiny_http::SslConfig { certificate: p.self_signed(&key)?.pem().into_bytes(), private_key: key.serialize_pem().into_bytes() })
}

fn secret() -> Result<String> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).map_err(|e| anyhow!("no random numbers: {e}"))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// Compares without telling by its duration how much was right.
pub fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

/// The square code of an address: a row of 0 and 1 for each line.
pub fn code(url: &str) -> Result<Vec<String>> {
    let q = qrcode::QrCode::new(url)?;
    let w = q.width();
    Ok(q.to_colors().chunks(w).map(|r| r.iter().map(|c| c.select('1', '0')).collect()).collect())
}
