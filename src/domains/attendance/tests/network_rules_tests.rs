//! What counts as being on a site's network, without a server.

use std::net::IpAddr;

use crate::domains::attendance::{
    AccessPoint, Connection, NetworkFault, NetworkRule, SiteNetwork, access_point, on_network, wifi_name,
};

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn from(ip_text: &str, ssid: Option<&str>, bssid: Option<&str>) -> Connection {
    Connection::new(ip(ip_text), ssid, bssid)
}

fn site(addresses: &str, wifi: &[(Option<&str>, Option<&str>)]) -> SiteNetwork {
    SiteNetwork {
        addresses: addresses.to_owned(),
        wifi: wifi
            .iter()
            .map(|(ssid, bssid)| AccessPoint {
                ssid: ssid.map(str::to_owned),
                bssid: bssid.map(str::to_owned),
            })
            .collect(),
        rule: NetworkRule::Review,
    }
}

#[test]
fn an_access_point_is_written_one_way() {
    assert_eq!(access_point("AA:BB:CC:DD:EE:FF").as_deref(), Some("aa:bb:cc:dd:ee:ff"));
    assert_eq!(access_point("aa-bb-cc-dd-ee-ff").as_deref(), Some("aa:bb:cc:dd:ee:ff"));
    assert_eq!(access_point(" a:b:c:d:e:f ").as_deref(), Some("0a:0b:0c:0d:0e:0f"));
}

#[test]
fn what_is_no_access_point_is_not_one() {
    for text in [
        "",
        "aa:bb:cc:dd:ee",
        "aa:bb:cc:dd:ee:ff:00",
        "gg:bb:cc:dd:ee:ff",
        "aaa:bb:cc:dd:ee:ff",
        // What phones answer when the system will not say.
        "02:00:00:00:00:00",
        "00:00:00:00:00:00",
    ] {
        assert_eq!(access_point(text), None, "{text}");
    }
}

#[test]
fn a_wifi_name_loses_the_quotes_android_puts_round_it() {
    assert_eq!(wifi_name("\"Kantor Pusat\"").as_deref(), Some("Kantor Pusat"));
    assert_eq!(wifi_name("  Kantor ").as_deref(), Some("Kantor"));
    assert_eq!(wifi_name("<unknown ssid>"), None);
    assert_eq!(wifi_name("\"\""), None);
}

#[test]
fn nothing_is_asked_when_nothing_is_listed() {
    assert_eq!(on_network("", &site("", &[]), &from("192.0.2.1", None, None)), None);
    assert_eq!(on_network("  ", &site(" ", &[]), &from("192.0.2.1", None, None)), None);
}

#[test]
fn an_address_is_matched_against_the_company_and_the_site() {
    let site = site("198.51.100.0/24", &[]);
    let company = "203.0.113.5, 2001:db8::/32";

    assert_eq!(on_network(company, &site, &from("203.0.113.5", None, None)), Some(true));
    assert_eq!(
        on_network(company, &site, &from("198.51.100.77", None, None)),
        Some(true)
    );
    assert_eq!(on_network(company, &site, &from("2001:db8::1", None, None)), Some(true));
    assert_eq!(
        on_network(company, &site, &from("203.0.113.6", None, None)),
        Some(false)
    );
}

#[test]
fn a_list_that_cannot_be_read_holds_nobody() {
    assert_eq!(
        on_network("", &site("not-an-address", &[]), &from("192.0.2.1", None, None)),
        Some(false)
    );
}

#[test]
fn an_unknown_address_is_off_the_list() {
    let nothing = Connection::default();

    assert_eq!(on_network("203.0.113.0/24", &site("", &[]), &nothing), Some(false));
    // The unspecified address is what a request built by hand has.
    assert_eq!(
        on_network("0.0.0.0/0", &site("", &[]), &from("0.0.0.0", None, None)),
        Some(false)
    );
}

#[test]
fn a_bssid_decides_whatever_the_name_says() {
    let wifi = site("", &[(Some("Kantor"), Some("aa:bb:cc:dd:ee:ff"))]);

    assert_eq!(
        on_network("", &wifi, &from("192.0.2.1", Some("Lain"), Some("AA:BB:CC:DD:EE:FF"))),
        Some(true)
    );
    assert_eq!(
        on_network("", &wifi, &from("192.0.2.1", Some("Kantor"), Some("aa:bb:cc:dd:ee:00"))),
        Some(false)
    );
    assert_eq!(
        on_network("", &wifi, &from("192.0.2.1", Some("Kantor"), None)),
        Some(false)
    );
}

#[test]
fn a_wifi_without_a_bssid_is_matched_by_its_exact_name() {
    let wifi = site("", &[(Some("Kantor"), None)]);

    assert_eq!(
        on_network("", &wifi, &from("192.0.2.1", Some("Kantor"), None)),
        Some(true)
    );
    assert_eq!(
        on_network("", &wifi, &from("192.0.2.1", Some("kantor"), None)),
        Some(false)
    );
    assert_eq!(on_network("", &wifi, &from("192.0.2.1", None, None)), Some(false));
}

#[test]
fn both_kinds_have_to_match_when_both_are_listed() {
    let both = site("203.0.113.0/24", &[(Some("Kantor"), None)]);

    assert_eq!(
        on_network("", &both, &from("203.0.113.9", Some("Kantor"), None)),
        Some(true)
    );
    assert_eq!(
        on_network("", &both, &from("192.0.2.9", Some("Kantor"), None)),
        Some(false)
    );
    assert_eq!(on_network("", &both, &from("203.0.113.9", None, None)), Some(false));
}

#[test]
fn a_site_is_kept_with_its_wifi_tidied() {
    let typed = site(
        " 203.0.113.0/24 ",
        &[
            (Some("\"Kantor\""), Some("AA-BB-CC-D-EE-F")),
            (None, Some("11:22:33:44:55:66")),
        ],
    );

    let kept = typed.tidied().unwrap();

    assert_eq!(kept.addresses, "203.0.113.0/24");
    assert_eq!(kept.wifi[0].ssid.as_deref(), Some("Kantor"));
    assert_eq!(kept.wifi[0].bssid.as_deref(), Some("aa:bb:cc:0d:ee:0f"));
    assert_eq!(kept.wifi[1].ssid, None);
}

#[test]
fn what_cannot_be_kept_says_which_row() {
    let fault = |text: SiteNetwork| text.tidied().unwrap_err();

    assert_eq!(fault(site("10.0.0.0/33", &[])), NetworkFault::Addresses);
    assert_eq!(
        fault(site("", &[(Some("A"), None), (None, Some("nope"))])),
        NetworkFault::Bssid(1)
    );
    assert_eq!(
        fault(site("", &[(None, None), (Some("A"), None)])),
        NetworkFault::EmptyWifi(0)
    );
    // A BSSID the system would never give is no use in a list.
    assert_eq!(
        fault(site("", &[(None, Some("02:00:00:00:00:00"))])),
        NetworkFault::Bssid(0)
    );
}
