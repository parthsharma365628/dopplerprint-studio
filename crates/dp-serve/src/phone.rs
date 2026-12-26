//! "Use your phone": a second address on the home network, for the phone's own browser.
//!
//! It is off until someone at this computer turns it on, and ends with the program. Browsers give a page the microphone
//! only over https, so it has a certificate of its own, made on the spot and never saved. No authority vouches for it, so the
//! phone warns once. Someone else on the network could show the phone the same warning, so the page gives the certificate's
//! fingerprint to compare. The address carries a secret, which the phone gets from the code on this computer's screen.

use crate::http::{self, Ctx};
use anyhow::{Context, Result, anyhow, ensure};
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

/// First port tried, then the nine after it, then any free one.
const PORT: u16 = 8747;

/// The phone address, when it is on.
#[derive(Default)]
pub struct Switch(Mutex<Option<On>>);

pub struct On {
    url: String,
    ip: IpAddr,
    server: Arc<tiny_http::Server>,
    opened: Arc<AtomicBool>,
    live: Arc<AtomicBool>,
    fingerprint: String,
}

/// What a request on the phone's address has to know, and whether one did.
pub struct Key {
    pub secret: String,
    pub opened: Arc<AtomicBool>,
    /// Until it is turned off. Requests that arrived before have to stop then too.
    pub live: Arc<AtomicBool>,
}

/// What the page shows for the phone.
pub struct Shown {
    pub url: String,
    pub ip: IpAddr,
    /// SHA-256 of the certificate, as phones show it.
    pub fingerprint: String,
    pub addresses: Vec<Address>,
}

/// An address of this computer that a phone could use.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Address {
    pub ip: IpAddr,
    /// What the system calls the connection, such as "Wi-Fi".
    pub name: String,
    /// Belongs to a VPN or a virtual machine, which a phone on the Wi-Fi can't reach.
    pub unlikely: bool,
}

impl Drop for On {
    fn drop(&mut self) {
        self.live.store(false, Ordering::SeqCst);
        self.server.unblock();
    }
}

impl Switch {
    fn lock(&self) -> MutexGuard<'_, Option<On>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn is_on(&self) -> bool {
        self.lock().is_some()
    }

    pub fn off(&self) {
        *self.lock() = None;
    }

    /// How far a phone got: "waiting", "reached" when something other than this computer connected but didn't get the page yet, or "open".
    /// `None` when off.
    pub fn step(&self) -> Option<&'static str> {
        self.lock().as_ref().map(|o| match () {
            _ if o.opened.load(Ordering::Relaxed) => "open",
            _ if o.server.accepted() > 0 => "reached",
            _ => "waiting",
        })
    }

    /// Turns it on at `ip`, or at the likeliest address of this computer. Already on there: nothing changes, so a phone keeps its access.
    /// When the new address can't be opened, the one before stays on.
    pub fn on(&self, ctx: &Ctx, ip: Option<IpAddr>) -> Result<Shown> {
        let found = if_addrs::get_if_addrs().unwrap_or_default();
        let addresses = addresses(&found);
        // Any address of this computer can be asked for, also one that isn't offered.
        let here = |ip: &IpAddr| ip.is_loopback() || found.iter().any(|i| i.ip() == *ip);
        let mut now = self.lock();
        let stays = now.as_ref().filter(|o| here(&o.ip) && ip.is_none_or(|ip| ip == o.ip));
        if let Some(o) = stays {
            return Ok(Shown { url: o.url.clone(), ip: o.ip, fingerprint: o.fingerprint.clone(), addresses });
        }
        if now.as_ref().is_some_and(|o| !here(&o.ip)) {
            *now = None;
        }
        let ip = ip.or(addresses.first().map(|a| a.ip)).ok_or_else(|| anyhow!("This computer isn't on a network. Connect it to the same Wi-Fi as the phone."))?;
        ensure!(here(&ip), "This computer doesn't have the address {ip} any more. Show the code again.");
        let (server, addr, fingerprint) = listen(ip)?;
        let key = Key { secret: secret()?, opened: Default::default(), live: Arc::new(true.into()) };
        let (url, opened, live) = (format!("https://{addr}/open/{}", key.secret), key.opened.clone(), key.live.clone());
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
        *now = Some(On { url: url.clone(), ip, server, opened, live, fingerprint: fingerprint.clone() });
        Ok(Shown { url, ip, fingerprint, addresses })
    }
}

/// This computer's addresses on its networks, the likeliest for a phone first.
fn addresses(found: &[if_addrs::Interface]) -> Vec<Address> {
    ranked(found.iter().filter(|i| i.is_oper_up()).map(|i| (i.name.clone(), i.ip(), i.is_p2p())).collect(), way_out())
}

/// Words in the names of connections that lead into a VPN or a virtual machine.
const ELSEWHERE: &[&str] = &["vpn", "proton", "nord", "mullvad", "wireguard", "tailscale", "zerotier", "hamachi", "openvpn", "tap-", "warp", "virtual", "vmware", "vmnet", "vethernet", "hyper-v", "wsl", "docker", "bluetooth"];
/// The same for the short names of Linux and macOS.
const PREFIXES: &[&str] = &["tun", "tap", "utun", "wg", "br-", "veth", "virbr", "ppp"];

/// `(name, address, leads to one other computer only)` of each connection, and the address the system itself would go out by.
fn ranked(found: Vec<(String, IpAddr, bool)>, out: Option<IpAddr>) -> Vec<Address> {
    let mut all: Vec<(u32, Address)> = found
        .into_iter()
        .filter_map(|(name, ip, p2p)| {
            let IpAddr::V4(v4) = ip else { return None };
            if v4.is_loopback() || v4.is_link_local() || v4.is_unspecified() {
                return None;
            }
            let low = name.to_lowercase();
            // VirtualBox gives its own network these addresses, under a name like "Ethernet 2".
            let unlikely = p2p || v4.octets()[..3] == [192, 168, 56] || ELSEWHERE.iter().any(|w| low.contains(w)) || PREFIXES.iter().any(|w| low.starts_with(w));
            let wifi = ["wi-fi", "wifi", "wlan", "wireless", "wlp"].iter().any(|w| low.contains(w));
            // A VPN takes over the way out, so that only decides between connections that aren't one.
            // Some colleges give out public addresses, so those are only put later.
            let rank = 8 * u32::from(unlikely) + 4 * u32::from(!v4.is_private()) + 2 * u32::from(out != Some(ip)) + u32::from(!wifi);
            Some((rank, Address { ip, name, unlikely }))
        })
        .collect();
    all.sort_by_key(|(rank, _)| *rank);
    all.into_iter().map(|(_, a)| a).collect()
}

/// The address the system goes out by. Nothing is sent: a UDP socket only picks the way.
fn way_out() -> Option<IpAddr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    Some(s.local_addr().ok()?.ip())
}

/// The server, its address and the fingerprint of its certificate.
fn listen(ip: IpAddr) -> Result<(tiny_http::Server, SocketAddr, String)> {
    let (ssl, fingerprint) = certificate(ip)?;
    let mut last = None;
    for port in (PORT..PORT + 10).chain([0]) {
        match tiny_http::Server::https((ip, port), ssl.clone()) {
            Ok(s) => {
                let addr = s.server_addr().to_ip().context("server has no IP address")?;
                return Ok((s, addr, fingerprint));
            }
            Err(e) => last = Some(e),
        }
    }
    Err(anyhow!("Couldn't open an address for the phone: {}", last.map_or_else(String::new, |e| e.to_string())))
}

fn certificate(ip: IpAddr) -> Result<(tiny_http::SslConfig, String)> {
    let year = 1970 + (SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() / 31_556_952) as i32;
    let mut p = rcgen::CertificateParams::new(vec![ip.to_string()])?;
    // iPhones turn down certificates that are valid for longer than 825 days.
    (p.not_before, p.not_after) = (rcgen::date_time_ymd(year - 1, 12, 1), rcgen::date_time_ymd(year + 1, 2, 1));
    p.distinguished_name.push(rcgen::DnType::CommonName, "DopplerPin on this network");
    p.extended_key_usages.push(rcgen::ExtendedKeyUsagePurpose::ServerAuth);
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)?;
    let cert = p.self_signed(&key)?;
    let print = ring::digest::digest(&ring::digest::SHA256, cert.der());
    let print = print.as_ref().iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":");
    Ok((tiny_http::SslConfig { certificate: cert.pem().into_bytes(), private_key: key.serialize_pem().into_bytes() }, print))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn order(found: &[(&str, &str, bool)], out: &str) -> Vec<(String, bool)> {
        let found = found.iter().map(|(n, ip, p)| (n.to_string(), ip.parse().unwrap(), *p)).collect();
        ranked(found, out.parse().ok()).into_iter().map(|a| (a.name, a.unlikely)).collect()
    }

    #[test]
    fn the_wifi_comes_before_a_vpn_that_took_over_the_way_out() {
        let got = order(
            &[
                ("Loopback Pseudo-Interface 1", "127.0.0.1", false),
                ("ProtonVPN", "10.2.0.2", false),
                ("vEthernet (WSL)", "172.28.0.1", false),
                ("Ethernet 2", "192.168.56.1", false),
                ("Local Area Connection", "169.254.3.4", false),
                ("Wi-Fi", "192.168.1.5", false),
            ],
            "10.2.0.2",
        );
        assert_eq!(got[0], ("Wi-Fi".into(), false));
        assert_eq!(got.len(), 4, "{got:?}");
        assert!(got[1..].iter().all(|(_, unlikely)| *unlikely), "{got:?}");
    }

    #[test]
    fn the_way_out_decides_between_real_networks() {
        assert_eq!(order(&[("Wi-Fi", "192.168.1.5", false), ("Ethernet", "192.168.7.5", false)], "192.168.7.5")[0].0, "Ethernet");
        assert_eq!(order(&[("eth0", "10.0.0.4", false), ("tun0", "10.8.0.2", true), ("wlan0", "192.168.1.5", false)], "10.8.0.2")[0].0, "wlan0");
        // An iPhone's hotspot, and a VPN alone: still offered, since there is nothing else.
        assert_eq!(order(&[("Wi-Fi", "172.20.10.4", false)], ""), [("Wi-Fi".to_string(), false)]);
        assert_eq!(order(&[("Tailscale", "100.70.1.2", false), ("Wi-Fi", "203.0.113.7", false)], ""), [("Wi-Fi".to_string(), false), ("Tailscale".to_string(), true)]);
        assert_eq!(order(&[("ProtonVPN", "10.2.0.2", false)], "10.2.0.2"), [("ProtonVPN".to_string(), true)]);
    }
}
