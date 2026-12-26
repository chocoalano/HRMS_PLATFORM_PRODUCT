//! What may be an accounting address, how a delivery is signed, and when one that failed is tried
//! again.

use std::net::IpAddr;

use ipnet::IpNet;
use url::{Host, Url};

use crate::shared::events::hmac_hex;

/// Tries a delivery gets before it is set aside: the first, and five after it.
pub const MAX_ATTEMPTS: u32 = 6;
/// Minutes to wait after the first failure, the second, and so on. The sixth failure waits for no one.
const WAIT_MINUTES: [i64; 5] = [1, 5, 30, 120, 720];
/// How long an attempt may take before another run may take the delivery up again.
pub const LEASE_MINUTES: i64 = 5;
/// What a delivery waits for the answer, in seconds.
pub const ANSWER_SECONDS: i64 = 10;

pub const SECRET_MIN: usize = 24;
pub const SECRET_MAX: usize = 200;
pub const URL_MAX: usize = 500;

pub const EVENT_HEADER: &str = "x-hrms-event";
pub const TIMESTAMP_HEADER: &str = "x-hrms-timestamp";
pub const SIGNATURE_HEADER: &str = "x-hrms-signature";
pub const KEY_HEADER: &str = "idempotency-key";

/// Whether a secret that signs what is sent has enough characters, and not more than is kept.
pub fn secret_ok(secret: &str) -> bool {
    (SECRET_MIN..=SECRET_MAX).contains(&secret.chars().count())
}

/// Minutes until the next try of a delivery that has been tried `attempts` times and failed, or
/// `None` when it has had its last.
pub fn wait_after(attempts: u32) -> Option<i64> {
    if attempts >= MAX_ATTEMPTS {
        return None;
    }

    WAIT_MINUTES.get(attempts.saturating_sub(1) as usize).copied()
}

/// What goes in the signature header: HMAC-SHA256 of the timestamp, a dot and the body exactly as
/// sent, keyed with the endpoint's secret.
pub fn signature(secret: &str, timestamp: &str, body: &[u8]) -> String {
    let mut message = Vec::with_capacity(timestamp.len() + 1 + body.len());
    message.extend_from_slice(timestamp.as_bytes());
    message.push(b'.');
    message.extend_from_slice(body);

    format!("sha256={}", hmac_hex(secret, &message))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UrlRefusal {
    Malformed,
    /// Not https, and not plain http to this very machine.
    Scheme,
    /// A name and password in the address would end up in logs and screens.
    Credentials,
    /// Where the platform itself lives: this machine, a private network, or a link-local address.
    Internal,
}

/// An address an accounting system may be reached at. Plain `http` is for this machine alone, and
/// only where nothing is `strict`; in production an address inside the platform's own network is
/// refused too, so that a tenant cannot make the server call what only the server can reach.
pub fn check_url(raw: &str, strict: bool) -> Result<Url, UrlRefusal> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > URL_MAX {
        return Err(UrlRefusal::Malformed);
    }
    let url = Url::parse(raw).map_err(|_| UrlRefusal::Malformed)?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(UrlRefusal::Credentials);
    }
    if !matches!(url.scheme(), "http" | "https") {
        return Err(UrlRefusal::Scheme);
    }
    let host = url.host().ok_or(UrlRefusal::Malformed)?;
    let this_machine = is_this_machine(&host);
    if url.scheme() == "http" && !(this_machine && !strict) {
        return Err(UrlRefusal::Scheme);
    }
    if strict && (this_machine || is_internal(&host)) {
        return Err(UrlRefusal::Internal);
    }

    Ok(url)
}

fn is_this_machine(host: &Host<&str>) -> bool {
    match host {
        Host::Domain(name) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            name == "localhost" || name.ends_with(".localhost")
        }
        Host::Ipv4(ip) => ip.is_loopback(),
        Host::Ipv6(ip) => ip.is_loopback(),
    }
}

fn is_internal(host: &Host<&str>) -> bool {
    match host {
        Host::Domain(name) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            // A name with no dot is one of the local network, and these endings are never public.
            !name.contains('.')
                || [".local", ".internal", ".localdomain", ".lan", ".home.arpa", ".intranet"]
                    .iter()
                    .any(|ending| name.ends_with(ending))
        }
        Host::Ipv4(ip) => !is_public(IpAddr::V4(*ip)),
        Host::Ipv6(ip) => !is_public(IpAddr::V6(*ip)),
    }
}

/// Whether the address is one the public internet may hold: not loopback, private, link-local
/// (which includes the cloud metadata address), shared, reserved or documentation space.
pub fn is_public(address: IpAddr) -> bool {
    const NOT_PUBLIC: [&str; 26] = [
        "0.0.0.0/8",
        "10.0.0.0/8",
        "100.64.0.0/10",
        "127.0.0.0/8",
        "169.254.0.0/16",
        "172.16.0.0/12",
        "192.0.0.0/24",
        "192.0.2.0/24",
        "192.88.99.0/24",
        "192.168.0.0/16",
        "198.18.0.0/15",
        "198.51.100.0/24",
        "203.0.113.0/24",
        "224.0.0.0/3",
        "::/96",
        "::ffff:0:0:0/96",
        "64:ff9b::/96",
        "64:ff9b:1::/48",
        "2001::/32",
        "fec0::/10",
        "100::/64",
        "2001:db8::/32",
        "fc00::/7",
        "fe80::/10",
        "ff00::/8",
        "2002::/16",
    ];

    // An IPv4 address written the IPv6 way is the IPv4 address.
    let address = match address {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(address, IpAddr::V4),
        v4 => v4,
    };

    !NOT_PUBLIC
        .iter()
        .filter_map(|net| net.parse::<IpNet>().ok())
        .any(|net| net.contains(&address))
}
