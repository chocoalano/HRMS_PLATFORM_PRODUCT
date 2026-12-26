//! The rules that need no database: what an accounting address may be, how a delivery is signed,
//! and when a failed one is tried again.

use crate::domains::integrations::domain::policies::{UrlRefusal, check_url, is_public, signature, wait_after};

/// The worked example of the contract (`README` of Task 007): what a receiver recomputes.
const SECRET: &str = "rahasia-penandatangan-akuntansi-01";
const TIMESTAMP: &str = "1765800000";
const BODY: &str = r#"{"event_id":"0d8d7c1e-6a0f-4f6e-9a7b-2f6a1b8c9d10","name":"hrms.payroll.cutoff_exported.v1","payload":{"period":"2026-12","total":16250000},"subject":"payroll:2026-12","tenant_id":"6f1c2a52-8d0e-4c1b-9a57-3e0d1b7a4c11"}"#;
const SIGNATURE: &str = "sha256=3358246fed9fd61ea79b8b68859f46130f7c7621185f6c2d6956f2651e85fd1d";

#[test]
fn the_documented_example_gives_the_documented_signature() {
    assert_eq!(signature(SECRET, TIMESTAMP, BODY.as_bytes()), SIGNATURE);
}

#[test]
fn a_changed_body_time_or_secret_does_not_verify() {
    let changed = BODY.replace("16250000", "16250001");

    assert_ne!(signature(SECRET, TIMESTAMP, changed.as_bytes()), SIGNATURE);
    assert_ne!(signature(SECRET, "1765800001", BODY.as_bytes()), SIGNATURE);
    assert_ne!(
        signature("rahasia-yang-lain-sama-sekali-02", TIMESTAMP, BODY.as_bytes()),
        SIGNATURE
    );
}

#[test]
fn a_delivery_waits_longer_after_each_failure_and_stops_after_the_sixth() {
    let waits: Vec<Option<i64>> = (1..=7).map(wait_after).collect();

    assert_eq!(waits, [Some(1), Some(5), Some(30), Some(120), Some(720), None, None]);
}

#[test]
fn https_is_taken_and_plain_http_only_to_this_machine() {
    assert!(check_url("https://akuntansi.example.com/hooks/hrms", true).is_ok());
    assert!(check_url("http://localhost:9000/hook", false).is_ok());
    assert!(check_url("http://127.0.0.1:9000/hook", false).is_ok());
    assert!(check_url("http://[::1]:9000/hook", false).is_ok());
    for refused in [
        "http://akuntansi.example.com/hook",
        "http://localhost.evil.example.com/hook",
        "http://127.0.0.1.evil.example.com/hook",
        "ftp://akuntansi.example.com/hook",
        "javascript:alert(1)",
    ] {
        assert_eq!(check_url(refused, false), Err(UrlRefusal::Scheme), "{refused}");
    }
    assert_eq!(check_url("not a url", false), Err(UrlRefusal::Malformed));
    assert_eq!(check_url("", false), Err(UrlRefusal::Malformed));
    assert_eq!(
        check_url("https://admin:rahasia@akuntansi.example.com/", false),
        Err(UrlRefusal::Credentials)
    );
}

#[test]
fn in_production_the_platforms_own_network_is_out_of_reach() {
    for refused in [
        "https://localhost/hook",
        "https://127.0.0.1/hook",
        "https://10.0.0.5/hook",
        "https://192.168.1.10/hook",
        "https://172.20.0.1/hook",
        "https://169.254.169.254/latest/meta-data",
        "https://[::1]/hook",
        "https://[fd00::1]/hook",
        "https://[fe80::1]/hook",
        "https://[::ffff:10.0.0.1]/hook",
        "https://metadata.internal/hook",
        "https://printer/hook",
        "https://nas.local/hook",
    ] {
        assert_eq!(check_url(refused, true), Err(UrlRefusal::Internal), "{refused}");
    }
    // Plain http is never taken in production, even to this machine.
    assert_eq!(check_url("http://127.0.0.1/hook", true), Err(UrlRefusal::Scheme));
    assert!(check_url("https://8.8.8.8/hook", true).is_ok());
}

#[test]
fn only_public_addresses_are_public() {
    for public in ["8.8.8.8", "1.1.1.1", "93.184.216.34", "2606:4700:4700::1111"] {
        assert!(is_public(public.parse().unwrap()), "{public}");
    }
    for private in [
        "127.0.0.1",
        "10.1.2.3",
        "100.64.0.1",
        "169.254.169.254",
        "0.0.0.0",
        "::",
        "::1",
        "fc00::1",
    ] {
        assert!(!is_public(private.parse().unwrap()), "{private}");
    }
}

/// Ranges that are set aside, or that carry an IPv4 address inside: an address of them leads where the
/// IPv4 address inside it leads, so none is a public one.
#[test]
fn set_aside_and_embedding_ranges_are_not_public() {
    for private in [
        // IPv4-compatible: 127.0.0.1 and 10.0.0.1 written the old IPv6 way.
        "::7f00:1",
        "::a00:1",
        // Translated (SIIT) and local-use NAT64 forms of the same.
        "::ffff:0:7f00:1",
        "64:ff9b:1::7f00:1",
        // Teredo, the 6to4 relay anycast, and the deprecated site-local range.
        "2001:0:4136:e378:8000:63bf:3fff:fdd2",
        "192.88.99.1",
        "fec0::1",
    ] {
        assert!(!is_public(private.parse().unwrap()), "{private}");
    }
    // What lies beside them is still the internet's.
    for public in ["2606:4700:4700::1111", "2001:4860:4860::8888", "192.88.100.1"] {
        assert!(is_public(public.parse().unwrap()), "{public}");
    }
}
