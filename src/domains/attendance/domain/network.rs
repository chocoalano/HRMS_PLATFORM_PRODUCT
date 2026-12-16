//! Which networks a clock-in, or a machine's call, may come from.

use std::net::IpAddr;

use ipnet::IpNet;
use laravel::prelude::Enum;
use serde::{Deserialize, Serialize};

/// Addresses and ranges separated by commas, spaces or lines. None when one of them is neither.
pub fn networks(text: &str) -> Option<Vec<IpNet>> {
    text.split([',', ';', ' ', '\n', '\r', '\t'])
        .filter(|one| !one.is_empty())
        .map(|one| one.parse().ok().or_else(|| one.parse::<IpAddr>().ok().map(IpNet::from)))
        .collect()
}

/// Whether a call from `ip` is one of the machine's. A list that cannot be read admits nobody.
pub fn admits(allowed: &str, ip: IpAddr) -> bool {
    networks(allowed).is_some_and(|list| list.is_empty() || list.iter().any(|one| one.contains(&ip)))
}

/// A Wi-Fi's name as phones report it, without the quotes Android puts around it.
pub fn wifi_name(text: &str) -> Option<String> {
    let text = text.trim();
    let name = text
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(text)
        .trim();

    (!name.is_empty() && name != "<unknown ssid>").then(|| name.to_owned())
}

/// The address of an access point, written one way. iOS leaves out leading zeros, and a phone
/// that will not say answers with a made-up one.
pub fn access_point(text: &str) -> Option<String> {
    let parts: Vec<&str> = text.trim().split([':', '-']).collect();
    let hex = |part: &&str| matches!(part.len(), 1 | 2) && part.bytes().all(|byte| byte.is_ascii_hexdigit());
    if parts.len() != 6 || !parts.iter().all(hex) {
        return None;
    }
    let address = parts
        .iter()
        .map(|part| format!("{part:0>2}").to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join(":");

    (address != "00:00:00:00:00:00" && address != "02:00:00:00:00:00").then_some(address)
}

/// What happens to a punch made off a site's networks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum NetworkRule {
    /// A reason is asked, and it waits for review, as outside the radius does.
    #[default]
    Review,
    Block,
}

/// One Wi-Fi of a site: with a BSSID that access point, otherwise any of that name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessPoint {
    pub ssid: Option<String>,
    pub bssid: Option<String>,
}

/// The networks a site holds its people to; to none when both lists are empty.
#[derive(Clone, Debug, Default)]
pub struct SiteNetwork {
    /// Addresses and ranges, as typed.
    pub addresses: String,
    pub wifi: Vec<AccessPoint>,
    pub rule: NetworkRule,
}

/// What keeps a site's networks from being saved. The number is the Wi-Fi's row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworkFault {
    Addresses,
    Bssid(usize),
    EmptyWifi(usize),
}

impl SiteNetwork {
    /// As it is kept: names and access points written the way punches report them.
    pub fn tidied(&self) -> Result<Self, NetworkFault> {
        networks(&self.addresses).ok_or(NetworkFault::Addresses)?;
        let wifi = self
            .wifi
            .iter()
            .enumerate()
            .map(|(row, one)| {
                let typed = one.bssid.as_deref().map(str::trim).filter(|text| !text.is_empty());
                let bssid = typed
                    .map(|text| access_point(text).ok_or(NetworkFault::Bssid(row)))
                    .transpose()?;
                let ssid = one.ssid.as_deref().and_then(wifi_name);
                if ssid.is_none() && bssid.is_none() {
                    return Err(NetworkFault::EmptyWifi(row));
                }

                Ok(AccessPoint { ssid, bssid })
            })
            .collect::<Result<_, _>>()?;

        Ok(Self {
            addresses: self.addresses.trim().to_owned(),
            wifi,
            rule: self.rule,
        })
    }
}

/// Where a punch was sent from: the address the server saw, and the Wi-Fi the client says it is on.
#[derive(Clone, Debug, Default)]
pub struct Connection {
    pub ip: Option<IpAddr>,
    pub ssid: Option<String>,
    pub bssid: Option<String>,
}

impl Connection {
    pub fn new(ip: IpAddr, ssid: Option<&str>, bssid: Option<&str>) -> Self {
        Self {
            ip: Some(ip).filter(|ip| !ip.is_unspecified()),
            ssid: ssid.and_then(wifi_name),
            bssid: bssid.and_then(access_point),
        }
    }
}

/// Whether the connection is one of the company's or the site's. None when neither lists anything.
/// Every kind that is listed has to match.
pub fn on_network(company: &str, site: &SiteNetwork, from: &Connection) -> Option<bool> {
    let listed = |text: &str| !text.trim().is_empty();
    let address = (listed(company) || listed(&site.addresses)).then(|| {
        from.ip.is_some_and(|ip| {
            [company, &site.addresses]
                .into_iter()
                .filter_map(networks)
                .flatten()
                .any(|one| one.contains(&ip))
        })
    });
    let wifi = (!site.wifi.is_empty()).then(|| {
        site.wifi.iter().any(|one| match &one.bssid {
            Some(bssid) => from.bssid.as_ref() == Some(bssid),
            None => one.ssid.is_some() && from.ssid == one.ssid,
        })
    });

    match (address, wifi) {
        (None, None) => None,
        (address, wifi) => Some(address.unwrap_or(true) && wifi.unwrap_or(true)),
    }
}
