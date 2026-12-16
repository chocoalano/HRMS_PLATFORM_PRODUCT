//! Which day it is for a company: the zone it chose, read at the edges of a day, a month and a
//! year, and by the one door every business date comes through.

use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, date};

use crate::shared::tenancy::zone::{self, TenantSetting, TenantZone};
use crate::shared::tenancy::{self, TenantScope};
use crate::testing::fixtures::{create, in_tenant, platform, tenant_id};

fn at(instant: &str) -> Timestamp {
    instant.parse().expect("an instant")
}

fn zone_named(name: &str) -> TenantZone {
    TenantZone::named(name).unwrap_or_else(|| panic!("{name} is a place"))
}

/// A table of `(zone, UTC instant, the day there, the clock there)`.
#[test]
fn a_day_ends_where_the_company_says_it_does() {
    let table = [
        // Between midnight and seven in the morning at Jakarta it is already the next day.
        ("Asia/Jakarta", "2026-12-16T16:59:59Z", date(2026, 12, 16), "23:59:59"),
        ("Asia/Jakarta", "2026-12-16T17:00:00Z", date(2026, 12, 17), "00:00:00"),
        ("Asia/Jakarta", "2026-12-16T23:30:00Z", date(2026, 12, 17), "06:30:00"),
        ("Asia/Makassar", "2026-12-16T23:30:00Z", date(2026, 12, 17), "07:30:00"),
        ("Asia/Jayapura", "2026-12-16T23:30:00Z", date(2026, 12, 17), "08:30:00"),
        // The three zones part ways at 15:00 to 17:00 UTC.
        ("Asia/Jayapura", "2026-12-16T15:00:00Z", date(2026, 12, 17), "00:00:00"),
        ("Asia/Jayapura", "2026-12-16T14:59:59Z", date(2026, 12, 16), "23:59:59"),
        ("Asia/Makassar", "2026-12-16T16:00:00Z", date(2026, 12, 17), "00:00:00"),
        ("Asia/Makassar", "2026-12-16T15:59:59Z", date(2026, 12, 16), "23:59:59"),
        ("Asia/Jayapura", "2026-12-16T17:30:00Z", date(2026, 12, 17), "02:30:00"),
        ("Asia/Jakarta", "2026-12-16T17:30:00Z", date(2026, 12, 17), "00:30:00"),
        ("Asia/Jakarta", "2026-12-16T16:30:00Z", date(2026, 12, 16), "23:30:00"),
        // Behind UTC, the day ends later.
        (
            "America/Los_Angeles",
            "2026-12-17T07:59:59Z",
            date(2026, 12, 16),
            "23:59:59",
        ),
        (
            "America/Los_Angeles",
            "2026-12-17T08:00:00Z",
            date(2026, 12, 17),
            "00:00:00",
        ),
    ];

    for (name, instant, day, clock) in table {
        let zone = zone_named(name);
        let local = zone.datetime_at(at(instant));

        assert_eq!(zone.date_at(at(instant)), day, "{name} at {instant}");
        assert_eq!(local.strftime("%H:%M:%S").to_string(), clock, "{name} at {instant}");
    }
}

/// The edge of a month and of a year, which is where a payroll period changes.
#[test]
fn a_month_and_a_year_turn_by_the_company_clock() {
    let table = [
        ("Asia/Jakarta", "2026-12-31T16:59:59Z", date(2026, 12, 31)),
        ("Asia/Jakarta", "2026-12-31T17:00:00Z", date(2027, 1, 1)),
        ("Asia/Jakarta", "2026-12-31T23:00:00Z", date(2027, 1, 1)),
        ("Asia/Jayapura", "2026-12-31T15:00:00Z", date(2027, 1, 1)),
        ("Asia/Jakarta", "2026-11-30T17:00:00Z", date(2026, 12, 1)),
        ("Asia/Jakarta", "2026-11-30T16:59:59Z", date(2026, 11, 30)),
        // Behind UTC, the same instant is still the old year.
        ("America/Los_Angeles", "2027-01-01T07:59:59Z", date(2026, 12, 31)),
        ("America/Los_Angeles", "2027-01-01T08:00:00Z", date(2027, 1, 1)),
    ];

    for (name, instant, day) in table {
        assert_eq!(zone_named(name).date_at(at(instant)), day, "{name} at {instant}");
    }
}

#[test]
fn the_extra_day_of_a_leap_year_is_found_and_not_made_up() {
    let table = [
        ("2028-02-28T16:59:59Z", date(2028, 2, 28)),
        ("2028-02-28T17:00:00Z", date(2028, 2, 29)),
        ("2028-02-29T17:00:00Z", date(2028, 3, 1)),
        ("2027-02-28T16:59:59Z", date(2027, 2, 28)),
        ("2027-02-28T17:00:00Z", date(2027, 3, 1)),
    ];

    for (instant, day) in table {
        assert_eq!(zone_named("Asia/Jakarta").date_at(at(instant)), day, "{instant}");
    }
}

/// Indonesia keeps no summer time, but the setting takes any place, and the function must be right
/// for one that does.
#[test]
fn a_zone_that_moves_with_the_season_is_read_by_the_offset_of_the_moment() {
    let new_york = zone_named("America/New_York");
    let seconds = |instant: &str| new_york.offset_seconds(at(instant));

    // Clocks go forward at 02:00 on 8 March 2026 and back at 02:00 on 1 November.
    assert_eq!(seconds("2026-03-08T06:59:59Z"), -5 * 3600);
    assert_eq!(seconds("2026-03-08T07:00:00Z"), -4 * 3600);
    assert_eq!(seconds("2026-11-01T05:59:59Z"), -4 * 3600);
    assert_eq!(seconds("2026-11-01T06:00:00Z"), -5 * 3600);
    assert_eq!(new_york.date_at(at("2026-12-16T03:00:00Z")), date(2026, 12, 15));
    assert_eq!(new_york.date_at(at("2026-07-16T03:59:59Z")), date(2026, 7, 15));
    assert_eq!(new_york.date_at(at("2026-07-16T04:00:00Z")), date(2026, 7, 16));
    assert_eq!(new_york.label(at("2026-07-01T00:00:00Z")), "America/New_York (UTC-4)");
    assert_eq!(new_york.label(at("2026-12-01T00:00:00Z")), "America/New_York (UTC-5)");
}

#[test]
fn the_clock_there_gives_back_the_instant_it_was_read_from() {
    let jakarta = zone_named("Asia/Jakarta");
    let midnight = jakarta.instant(date(2027, 1, 1).at(0, 0, 0, 0)).unwrap();

    assert_eq!(midnight, at("2026-12-31T17:00:00Z"));
    assert_eq!(jakarta.date_at(midnight), date(2027, 1, 1));
    assert_eq!(
        jakarta.date_at(midnight.checked_sub(laravel::time::ToSpan::seconds(1)).unwrap()),
        date(2026, 12, 31)
    );
}

#[test]
fn only_the_name_of_a_place_is_a_zone() {
    for name in [
        "Asia/Jakarta",
        "Asia/Makassar",
        "Asia/Jayapura",
        "Asia/Kolkata",
        "America/Argentina/Buenos_Aires",
        "Australia/Perth",
        "Pacific/Auckland",
    ] {
        assert!(TenantZone::named(name).is_some(), "{name}");
    }
    for name in [
        "",
        "UTC",
        "WIB",
        "GMT",
        "EST5EDT",
        "Etc/GMT-7",
        "Etc/UTC",
        "asia/jakarta",
        "Asia/Jakarta ",
        " Asia/Jakarta",
        "Asia/Atlantis",
        "Asia/",
        "Asia",
        "../Asia/Jakarta",
        "Asia/Jakarta/../Makassar",
        "+07:00",
        "Asia/Jak arta",
    ] {
        assert!(TenantZone::named(name).is_none(), "`{name}` is not a place");
    }
}

#[test]
fn people_read_the_zone_the_way_they_name_it() {
    let now = at("2026-12-16T00:00:00Z");
    let label = |name: &str| zone_named(name).label(now);

    assert_eq!(label("Asia/Jakarta"), "WIB - Asia/Jakarta (UTC+7)");
    assert_eq!(label("Asia/Pontianak"), "WIB - Asia/Pontianak (UTC+7)");
    assert_eq!(label("Asia/Makassar"), "WITA - Asia/Makassar (UTC+8)");
    assert_eq!(label("Asia/Jayapura"), "WIT - Asia/Jayapura (UTC+9)");
    assert_eq!(label("Asia/Singapore"), "Asia/Singapore (UTC+8)");
    assert_eq!(label("Asia/Kolkata"), "Asia/Kolkata (UTC+5:30)");
    assert_eq!(label("Asia/Kathmandu"), "Asia/Kathmandu (UTC+5:45)");
    assert_eq!(zone_named("Asia/Jakarta").short(now), "WIB");
    assert_eq!(zone_named("Asia/Singapore").short(now), "UTC+8");
}

#[test]
fn the_list_to_choose_from_starts_with_indonesia_and_holds_only_places() {
    let choices = zone::choices(at("2026-12-16T00:00:00Z"));
    let names: Vec<&str> = choices.iter().map(|one| one.name.as_str()).collect();

    assert_eq!(&names[..3], ["Asia/Jakarta", "Asia/Makassar", "Asia/Jayapura"]);
    assert_eq!(choices[0].label, "WIB - Asia/Jakarta (UTC+7)");
    assert!(names.contains(&"Asia/Singapore") && names.contains(&"America/New_York"));
    assert!(names.iter().all(|name| TenantZone::named(name).is_some()));
    assert!(!names.iter().any(|name| name.starts_with("Etc/")));
    assert!(names.len() > 300, "{} zones", names.len());
    let mut once = names.clone();
    once.sort_unstable();
    once.dedup();
    assert_eq!(once.len(), names.len(), "no zone twice");
}

#[test]
fn a_document_is_stamped_with_the_zone_it_is_read_in() {
    let jakarta = zone_named("Asia/Jakarta");
    let stamped = format!(
        "{} {}",
        jakarta
            .datetime_at(at("2026-12-16T23:30:00Z"))
            .strftime("%d-%m-%Y %H:%M"),
        jakarta.short(at("2026-12-16T23:30:00Z"))
    );

    assert_eq!(stamped, "17-12-2026 06:30 WIB");
}

/// A day with nobody to ask: outside a tenant it is the product's.
#[laravel::test(app = create)]
async fn outside_a_tenant_the_day_is_the_products(app: Application) {
    app.travel_to(at("2026-12-31T23:30:00Z"));

    assert_eq!(tenancy::today(), date(2027, 1, 1));
    assert_eq!(tenancy::date_of(at("2026-12-16T16:59:59Z")), date(2026, 12, 16));
    assert_eq!(tenancy::stamp(at("2026-12-16T23:30:00Z")), "17-12-2026 06:30 WIB");
}

/// The test clock moves, and the same instant is a different day under a different zone.
#[laravel::test(app = create)]
async fn today_is_the_day_on_the_company_clock_not_on_utcs(app: Application) {
    app.travel_to(at("2026-12-31T23:30:00Z"));

    // Never chosen: Asia/Jakarta, where the year has already turned.
    let utc_day: Date = laravel::now().date();
    assert_eq!(utc_day, date(2026, 12, 31));
    let kept = in_tenant("maju-jaya", async || tenancy::today()).await;
    assert_eq!(kept, date(2027, 1, 1));

    for (name, expected) in [
        ("Asia/Jakarta", date(2027, 1, 1)),
        ("Asia/Jayapura", date(2027, 1, 1)),
        ("America/Los_Angeles", date(2026, 12, 31)),
        ("Pacific/Auckland", date(2027, 1, 1)),
    ] {
        let found = zone::within(zone_named(name), async { tenancy::today() }).await;
        assert_eq!(found, expected, "{name}");
    }
}

/// Each tenant has its own zone, and a tenant that has not chosen one has the product's.
#[laravel::test(app = create)]
async fn each_tenant_has_a_zone_of_its_own(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    app.travel_to(at("2026-12-31T20:00:00Z"));
    meet(&app, &platform, &["maju-jaya", "sentosa"]).await;
    let (maju, sentosa) = (local_scope("maju-jaya").await, local_scope("sentosa").await);

    in_tenant("maju-jaya", async || {
        zone::save(maju, &zone_named("America/Los_Angeles")).await.unwrap();
    })
    .await;

    // Each one reads its own, from its own database.
    assert_eq!(
        in_tenant("maju-jaya", async || zone::zone().name().to_owned()).await,
        "America/Los_Angeles"
    );
    assert_eq!(
        in_tenant("sentosa", async || zone::zone().name().to_owned()).await,
        DEFAULT
    );
    assert_eq!(
        in_tenant("maju-jaya", async || tenancy::today()).await,
        date(2026, 12, 31)
    );
    assert_eq!(in_tenant("sentosa", async || tenancy::today()).await, date(2027, 1, 1));

    // Choosing again rewrites the one row.
    in_tenant("maju-jaya", async || {
        zone::save(maju, &zone_named("Asia/Makassar")).await.unwrap();
        assert_eq!(TenantSetting::query().get().await.unwrap().len(), 1);
        assert_eq!(zone::current(maju).await.unwrap().name(), "Asia/Makassar");
        assert!(
            TenantSetting::query()
                .get()
                .await
                .unwrap()
                .iter()
                .all(|row| row.tenant_id == maju.id())
        );
    })
    .await;
    in_tenant("sentosa", async || {
        assert_eq!(zone::current(sentosa).await.unwrap().name(), DEFAULT)
    })
    .await;
}

/// A row nobody can read is never what stops a company from working.
#[laravel::test(app = create)]
async fn a_name_that_is_no_longer_a_place_is_the_products_zone(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    meet(&app, &platform, &["maju-jaya"]).await;
    let scope = local_scope("maju-jaya").await;

    in_tenant("maju-jaya", async || {
        zone::save(scope, &zone_named("Asia/Makassar")).await.unwrap();
        laravel::db::query!("UPDATE tenant_settings SET time_zone = 'Mars/Olympus'")
            .statement()
            .await
            .unwrap();

        assert_eq!(zone::current(scope).await.unwrap().name(), DEFAULT);
    })
    .await;
    assert_eq!(tenant_id("maju-jaya").len(), 36);
}

/// Sari works in each tenant once, so that the platform's rows for them are known here.
async fn meet(app: &Application, platform: &sso_sas::testing::FakePlatform, slugs: &[&str]) {
    let cookies = crate::testing::fixtures::sign_in(app, platform, "sub-sari").await;
    for slug in slugs {
        app.post("/workspace")
            .with_cookies_from(&cookies)
            .form([("tenant", tenant_id(slug))])
            .await
            .assert_redirect();
        app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();
    }
}

const DEFAULT: &str = zone::DEFAULT_ZONE;

async fn local_scope(slug: &str) -> TenantScope {
    let tenant =
        crate::shared::tenancy::Tenant::first_where(crate::shared::tenancy::Tenant::sso_tenant_id.eq(tenant_id(slug)))
            .await
            .unwrap()
            .expect("the tenant is known once someone has signed in");

    TenantScope::of(&tenant)
}
