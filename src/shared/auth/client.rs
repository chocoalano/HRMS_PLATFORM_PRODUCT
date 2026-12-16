//! Where a request comes from.

use std::net::{IpAddr, SocketAddr};

use ipnet::IpNet;
use laravel::axum::extract::ConnectInfo;
use laravel::config::Section;
use laravel::prelude::Request;

/// The load balancers in front of the application, as addresses or networks separated by commas.
/// Without them every visitor looks like the load balancer, and the addresses it makes are `http`.
#[derive(Clone, Section)]
pub struct Proxies {
    #[env("TRUSTED_PROXIES")]
    pub trusted: Option<String>,
    /// The header such a proxy puts the client's address in, when it is not `X-Forwarded-For`,
    /// such as `CF-Connecting-IP`.
    #[env("CLIENT_IP_HEADER")]
    pub client_ip_header: Option<String>,
}

/// The client's address. A header that names it is believed only from a trusted proxy.
pub fn ip_of(request: &Request) -> IpAddr {
    named(request).unwrap_or_else(|| request.ip())
}

fn named(request: &Request) -> Option<IpAddr> {
    let config = laravel::config();
    let proxies = config.section::<Proxies>();
    let name = proxies.client_ip_header.as_deref()?.trim().to_ascii_lowercase();
    let peer = request.extension::<ConnectInfo<SocketAddr>>()?.0.ip().to_canonical();
    let trusted = proxies.trusted.as_deref()?.split(',').map(str::trim).any(|one| {
        one == "*"
            || one.parse::<IpNet>().is_ok_and(|network| network.contains(&peer))
            || one.parse::<IpAddr>().is_ok_and(|address| address == peer)
    });
    if !trusted || name.is_empty() {
        return None;
    }

    request
        .header(name.as_str())?
        .trim()
        .parse::<IpAddr>()
        .ok()
        .map(|ip| ip.to_canonical())
}
