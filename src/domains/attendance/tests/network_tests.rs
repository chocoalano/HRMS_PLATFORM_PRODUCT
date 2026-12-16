//! Which networks a browser or an app may clock in from.

use laravel::http::client::Attachment;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use super::api_tests::{CLOCK_IN, TOKEN, token_of};
use super::clock_tests::{OFFICE, Office, PHOTO, here, morning, office, punches, roster_today, send};
use super::common::{HR, MONDAY, Person, at, entries};
use crate::domains::attendance::Review;
use crate::testing::fixtures::{self as common, create, platform};

const OFFICE_IP: [u8; 4] = [203, 0, 113, 10];
const BRANCH_IP: [u8; 4] = [198, 51, 100, 20];
const HOME_IP: [u8; 4] = [192, 0, 2, 99];

/// The office held to a network as given, with Andi rostered this morning.
async fn held(app: &Application, platform: &FakePlatform, network: Value) -> Office {
    let office = office(app, platform, false).await;
    roster_today(app, &office, morning()).await;
    change_site(app, &office.hr, office.site, network)
        .await
        .assert_redirect_back_without_errors();

    office
}

async fn change_site(app: &Application, hr: &Person, site: u64, network: Value) -> TestResponse {
    let mut body = json!({ "name": "Kantor Pusat", "latitude": OFFICE.0, "longitude": OFFICE.1,
        "radius_m": 100, "zone": "wib" });
    for (name, value) in network.as_object().unwrap() {
        body[name] = value.clone();
    }

    hr.put_json(app, &format!("/attendance/sites/{site}"), body)
        .from("/attendance/setup")
        .await
}

fn clock_in(app: &Application, office: &Office, key: &str, from: [u8; 4]) -> TestRequest {
    send(app, &office.andi, "in", here(OFFICE, key)).with_ip(from)
}

fn with_reason(app: &Application, office: &Office, key: &str, from: [u8; 4]) -> TestRequest {
    let mut body = here(OFFICE, key);
    body["reason"] = json!("Internet kantor mati");

    send(app, &office.andi, "in", body).with_ip(from)
}

/// A clock-in from the phone app, which can say which Wi-Fi it is on.
async fn from_the_app(app: &Application, key: &str, from: [u8; 4], wifi: &[(&str, &str)]) -> TestResponse {
    let mut fields = vec![
        ("latitude".to_owned(), OFFICE.0.to_string()),
        ("longitude".to_owned(), OFFICE.1.to_string()),
    ];
    fields.extend(
        wifi.iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned())),
    );

    app.post(CLOCK_IN)
        .token(TOKEN)
        .header("accept", "application/json")
        .header("idempotency-key", key)
        .attach("selfie", Attachment::from_data(PHOTO.to_vec(), "selfie.jpg"))
        .form(fields)
        .with_ip(from)
        .await
}

async fn errors(app: &Application, who: &Person) -> Value {
    who.get(app, "/attendance")
        .await
        .assert_ok()
        .assert_inertia()
        .prop("errors")
        .cloned()
        .unwrap_or_default()
}

async fn setup(app: &Application, who: &Person, name: &str) -> Value {
    who.get(app, "/attendance/setup")
        .with_ip(OFFICE_IP)
        .await
        .assert_ok()
        .assert_inertia()
        .prop(name)
        .cloned()
        .unwrap_or_default()
}

#[laravel::test(app = create)]
async fn with_no_list_the_address_is_kept_and_nothing_is_judged(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = laravel::storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = held(&app, &platform, json!({})).await;

    clock_in(&app, &office, "k1", HOME_IP)
        .await
        .assert_redirect_back_without_errors();

    let punch = &punches().await[0];
    assert_eq!(punch.ip.as_deref(), Some("192.0.2.99"));
    assert_eq!(punch.on_network, None);
    assert_eq!(punch.review, Review::None);
}

#[laravel::test(app = create)]
async fn off_the_network_a_reason_is_asked_and_the_punch_waits(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = laravel::storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = held(&app, &platform, json!({ "allowed_networks": "203.0.113.0/24" })).await;

    clock_in(&app, &office, "k1", HOME_IP)
        .await
        .assert_redirect_back_with_errors(&["reason"]);
    let message = errors(&app, &office.andi).await["reason"].to_string();
    assert!(message.contains("jaringan"), "{message}");
    assert!(message.contains("Kantor Pusat"), "{message}");
    assert!(punches().await.is_empty());

    with_reason(&app, &office, "k2", HOME_IP)
        .await
        .assert_redirect_back_without_errors();

    let punch = &punches().await[0];
    assert_eq!(punch.on_network, Some(false));
    assert_eq!(punch.review, Review::Pending);
    assert_eq!(punch.ip.as_deref(), Some("192.0.2.99"));
    let meta = entries("attendance.clocked_in").await[0].meta.0.clone();
    assert_eq!(meta["on_network"], false, "{meta}");

    let flagged = office
        .hr
        .get(&app, "/attendance/approvals")
        .await
        .assert_ok()
        .assert_inertia()
        .prop("punches")
        .cloned()
        .unwrap();
    assert_eq!(flagged[0]["off_network"], true);
    assert_eq!(flagged[0]["ip"], "192.0.2.99");
}

#[laravel::test(app = create)]
async fn on_a_listed_address_nothing_is_asked(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = laravel::storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = held(&app, &platform, json!({ "allowed_networks": "203.0.113.0/24" })).await;

    clock_in(&app, &office, "k1", OFFICE_IP)
        .await
        .assert_redirect_back_without_errors();

    let punch = &punches().await[0];
    assert_eq!(punch.on_network, Some(true));
    assert_eq!(punch.review, Review::None);
}

#[laravel::test(app = create)]
async fn a_blocking_site_takes_nothing_from_elsewhere(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = laravel::storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = held(
        &app,
        &platform,
        json!({ "allowed_networks": "203.0.113.10", "network_rule": "block" }),
    )
    .await;

    with_reason(&app, &office, "k1", HOME_IP)
        .await
        .assert_redirect_back_with_errors(&["punch"]);

    assert!(punches().await.is_empty());
    clock_in(&app, &office, "k2", OFFICE_IP)
        .await
        .assert_redirect_back_without_errors();
}

#[laravel::test(app = create)]
async fn the_company_list_holds_alongside_the_sites(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = laravel::storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = held(&app, &platform, json!({ "allowed_networks": "203.0.113.0/24" })).await;
    office
        .hr
        .put(
            &app,
            "/attendance/setup/networks",
            json!({ "allowed_networks": "198.51.100.20" }),
        )
        .from("/attendance/setup")
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(setup(&app, &office.hr, "company_networks").await, "198.51.100.20");
    assert_eq!(setup(&app, &office.hr, "your_ip").await, "203.0.113.10");
    assert_eq!(entries("attendance.networks_saved").await.len(), 1);
    clock_in(&app, &office, "k1", HOME_IP)
        .await
        .assert_redirect_back_with_errors(&["reason"]);
    clock_in(&app, &office, "k2", BRANCH_IP)
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(punches().await[0].on_network, Some(true));
}

#[laravel::test(app = create)]
async fn a_listed_wifi_is_known_by_its_access_point(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = laravel::storage::fake("local").unwrap();
    let platform = platform();
    let web = platform.serve();
    let office = held(
        &app,
        &platform,
        json!({ "wifi": [{ "ssid": "Kantor", "bssid": "AA-BB-CC-0D-EE-0F" }] }),
    )
    .await;

    let sites = setup(&app, &office.hr, "sites").await;
    assert_eq!(sites[0]["wifi"][0]["bssid"], "aa:bb:cc:0d:ee:0f");
    assert_eq!(sites[0]["network_rule"], "review");

    // A browser cannot say which Wi-Fi it is on, and is not taken at its word if it tries.
    let mut body = here(OFFICE, "k1");
    body["wifi_bssid"] = json!("aa:bb:cc:0d:ee:0f");
    send(&app, &office.andi, "in", body)
        .await
        .assert_redirect_back_with_errors(&["reason"]);
    drop(web);
    let _api = token_of("sub-budi");

    from_the_app(
        &app,
        "key-other-wifi-01",
        OFFICE_IP,
        &[("wifi_bssid", "aa:bb:cc:0d:ee:10")],
    )
    .await
    .assert_status(422);
    // iOS writes the parts without their leading zero.
    let wifi = [("wifi_ssid", "\"Lain\""), ("wifi_bssid", "aa:bb:cc:d:ee:f")];
    from_the_app(&app, "key-right-wifi-01", OFFICE_IP, &wifi)
        .await
        .assert_status(201);

    let punch = &punches().await[0];
    assert_eq!(punch.on_network, Some(true));
    assert_eq!(punch.wifi_bssid.as_deref(), Some("aa:bb:cc:0d:ee:0f"));
    assert_eq!(punch.wifi_ssid.as_deref(), Some("Lain"));
}

#[laravel::test(app = create)]
async fn a_wifi_listed_by_name_is_matched_by_name(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = laravel::storage::fake("local").unwrap();
    let platform = platform();
    let web = platform.serve();
    let _office = held(&app, &platform, json!({ "wifi": [{ "ssid": "Kantor", "bssid": "" }] })).await;
    drop(web);
    let _api = token_of("sub-budi");

    let wifi = [("wifi_ssid", "\"Kantor\""), ("wifi_bssid", "02:00:00:00:00:00")];
    let answer = from_the_app(&app, "key-named-wifi-1", HOME_IP, &wifi).await;
    answer.assert_status(201);
    assert!(answer.text().contains("\"on_network\":true"), "{}", answer.text());

    // What Android answers when it will not say.
    assert_eq!(punches().await[0].wifi_bssid, None);
}

#[laravel::test(app = create)]
async fn every_kind_that_is_listed_has_to_match(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = laravel::storage::fake("local").unwrap();
    let platform = platform();
    let web = platform.serve();
    let _office = held(
        &app,
        &platform,
        json!({ "allowed_networks": "203.0.113.0/24", "wifi": [{ "ssid": "Kantor" }] }),
    )
    .await;
    drop(web);
    let _api = token_of("sub-budi");
    let wifi = [("wifi_ssid", "Kantor")];

    from_the_app(&app, "key-every-kind-1", HOME_IP, &wifi)
        .await
        .assert_status(422);
    from_the_app(&app, "key-every-kind-2", OFFICE_IP, &[])
        .await
        .assert_status(422);
    from_the_app(&app, "key-every-kind-3", OFFICE_IP, &wifi)
        .await
        .assert_status(201);
}

#[laravel::test(app = create)]
async fn a_flexible_assignment_is_not_held_to_a_network(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = laravel::storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, true).await;
    roster_today(&app, &office, morning()).await;
    change_site(
        &app,
        &office.hr,
        office.site,
        json!({ "allowed_networks": "203.0.113.0/24", "network_rule": "block" }),
    )
    .await
    .assert_redirect_back_without_errors();

    clock_in(&app, &office, "k1", HOME_IP)
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(punches().await[0].on_network, None);
}

#[laravel::test(app = create)]
async fn a_punch_kept_offline_is_not_judged_by_where_it_was_sent_from(app: Application) {
    app.travel_to(at(MONDAY, "12:00"));
    let _disk = laravel::storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = held(
        &app,
        &platform,
        json!({ "allowed_networks": "203.0.113.0/24", "network_rule": "block" }),
    )
    .await;
    let mut body = here(OFFICE, "k1");
    body["offline"] = json!(true);
    body["device_at"] = json!(at(MONDAY, "07:55").to_string());

    send(&app, &office.andi, "in", body)
        .with_ip(HOME_IP)
        .await
        .assert_redirect_back_without_errors();

    let punch = &punches().await[0];
    assert_eq!(punch.on_network, None);
    assert_eq!(punch.review, Review::Pending);
}

#[laravel::test(app = create)]
async fn a_forwarded_address_from_a_stranger_is_not_believed(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = laravel::storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = held(&app, &platform, json!({ "allowed_networks": "203.0.113.0/24" })).await;

    clock_in(&app, &office, "k1", HOME_IP)
        .header("x-forwarded-for", "203.0.113.10")
        .header("cf-connecting-ip", "203.0.113.10")
        .await
        .assert_redirect_back_with_errors(&["reason"]);
}

const PROXY: [u8; 4] = [10, 0, 0, 1];

fn behind_a_proxy() -> Application {
    common::configure(&FakePlatform::new())
        .with_env("TRUSTED_PROXIES", "10.0.0.0/8")
        .with_env("CLIENT_IP_HEADER", "CF-Connecting-IP")
        .create()
}

#[laravel::test(app = behind_a_proxy)]
async fn the_address_a_trusted_proxy_reports_is_the_clients(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let _disk = laravel::storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let office = held(&app, &platform, json!({ "allowed_networks": "203.0.113.0/24" })).await;

    clock_in(&app, &office, "k1", PROXY)
        .header("x-forwarded-for", "192.0.2.99")
        .await
        .assert_redirect_back_with_errors(&["reason"]);
    // The header the company names comes before the usual one.
    clock_in(&app, &office, "k2", PROXY)
        .header("x-forwarded-for", "192.0.2.99")
        .header("cf-connecting-ip", "203.0.113.10")
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(punches().await[0].ip.as_deref(), Some("203.0.113.10"));
}

#[laravel::test(app = create)]
async fn a_list_that_cannot_be_read_is_not_saved(app: Application) {
    app.travel_to(at(MONDAY, "07:55"));
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform, false).await;

    let cases = [
        (json!({ "allowed_networks": "kantor" }), "allowed_networks"),
        (
            json!({ "wifi": [{ "ssid": "A" }, { "bssid": "zz:11" }] }),
            "wifi.1.bssid",
        ),
        (json!({ "wifi": [{ "ssid": "", "bssid": "" }] }), "wifi.0.ssid"),
        (json!({ "network_rule": "maybe" }), "network_rule"),
    ];
    for (network, field) in cases {
        let answer = change_site(&app, &office.hr, office.site, network).await;
        answer.assert_status(422);
        assert!(answer.text().contains(field), "{field}: {}", answer.text());
    }
    office
        .hr
        .put(
            &app,
            "/attendance/setup/networks",
            json!({ "allowed_networks": "10.0.0.0/99" }),
        )
        .from("/attendance/setup")
        .await
        .assert_redirect_back_with_errors(&["allowed_networks"]);

    assert_eq!(setup(&app, &office.hr, "company_networks").await, "");
}

#[laravel::test(app = create)]
async fn only_whoever_keeps_attendance_company_wide_sets_the_company_list(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-sari", &HR).await;
    let andi = Person::with(&app, &platform, "sub-budi", &super::common::SELF).await;
    let body = json!({ "allowed_networks": "203.0.113.0/24" });

    andi.put(&app, "/attendance/setup/networks", body.clone())
        .await
        .assert_status(403);
    hr.put(&app, "/attendance/setup/networks", body).await.assert_redirect();
}
