//! The time zone a company's days are read by: who may choose it, what a bad choice is told, and what
//! a good one leaves behind.

use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::date;

use super::common::{HR, Person, entries, events};
use crate::shared::auth::access::permission;
use crate::shared::tenancy;
use crate::testing::fixtures::{self as common, create, platform};

const ADMIN: [&str; 2] = [permission::PERMISSIONS_MANAGE, permission::EMPLOYEES_VIEW];

async fn zone_prop(app: &Application, who: &Person) -> String {
    let page = who.get(app, "/organization/time-zone").await;
    page.assert_ok().assert_inertia().component("organization/TimeZone");

    page.assert_inertia().prop("time_zone").unwrap()["name"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[laravel::test(app = create)]
async fn only_those_who_manage_access_may_see_or_change_the_zone(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let hr = Person::with(&app, &platform, "sub-budi", &HR).await;

    hr.get(&app, "/organization/time-zone").await.assert_status(403);
    hr.put(&app, "/organization/time-zone", &[("time_zone", "Asia/Makassar")])
        .await
        .assert_status(403);

    assert!(entries("organization.time_zone_changed").await.is_empty());
}

#[laravel::test(app = create)]
async fn a_company_that_never_chose_has_the_products_zone_and_the_list_starts_with_indonesia(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let admin = Person::with(&app, &platform, "sub-budi", &ADMIN).await;

    let page = admin.get(&app, "/organization/time-zone").await;
    page.assert_ok()
        .assert_inertia()
        .component("organization/TimeZone")
        .equals("time_zone.name", "Asia/Jakarta")
        .equals("time_zone.label", "WIB - Asia/Jakarta (UTC+7)")
        .equals("choices.0.name", "Asia/Jakarta")
        .equals("choices.1.name", "Asia/Makassar")
        .equals("choices.2.name", "Asia/Jayapura")
        .equals("fixed_periods", 0);
}

#[laravel::test(app = create)]
async fn the_chosen_zone_is_kept_audited_published_and_shared_with_every_page(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let admin = Person::with(&app, &platform, "sub-budi", &ADMIN).await;

    admin
        .put(&app, "/organization/time-zone", &[("time_zone", "Asia/Jayapura")])
        .await
        .assert_redirect_to("/organization/time-zone");

    assert_eq!(zone_prop(&app, &admin).await, "Asia/Jayapura");
    let trail = entries("organization.time_zone_changed").await;
    assert_eq!(trail.len(), 1);
    assert_eq!(trail[0].subject.as_deref(), Some("time_zone"));
    assert_eq!(trail[0].meta.0["from"], "Asia/Jakarta");
    assert_eq!(trail[0].meta.0["to"], "Asia/Jayapura");
    assert_eq!(trail[0].meta.0["fixed_periods"], 0);
    assert!(trail[0].actor_sub.as_deref() == Some("sub-budi"));
    let published = events("hrms.organization.time_zone_changed.v1").await;
    assert_eq!(published.len(), 1);
    assert_eq!(published[0].payload.0["to"], "Asia/Jayapura");

    // Every page gets it, whoever looks.
    let other = Person::with(&app, &platform, "sub-sari", &[permission::SELF_VIEW]).await;
    other
        .get(&app, "/dashboard")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("auth.time_zone.name", "Asia/Jayapura")
        .equals("auth.time_zone.label", "WIT - Asia/Jayapura (UTC+9)");

    // And the days follow it from the next request on.
    app.travel_to("2026-12-16T16:30:00Z".parse::<Timestamp>().unwrap());
    let day = common::in_tenant("maju-jaya", async || tenancy::today()).await;
    assert_eq!(day, date(2026, 12, 17));
}

#[laravel::test(app = create)]
async fn choosing_the_same_zone_again_writes_nothing_down(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let admin = Person::with(&app, &platform, "sub-budi", &ADMIN).await;

    admin
        .put(&app, "/organization/time-zone", &[("time_zone", "Asia/Jakarta")])
        .await
        .assert_redirect_to("/organization/time-zone");

    assert!(entries("organization.time_zone_changed").await.is_empty());
    assert!(events("hrms.organization.time_zone_changed.v1").await.is_empty());
}

#[laravel::test(app = create)]
async fn a_name_that_is_not_a_place_is_refused_in_words_and_changes_nothing(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let admin = Person::with(&app, &platform, "sub-budi", &ADMIN).await;

    for name in [
        "",
        "WIB",
        "Etc/GMT-7",
        "Asia/Atlantis",
        "asia/jakarta",
        "UTC+7",
        "../../etc/passwd",
    ] {
        admin
            .put(&app, "/organization/time-zone", &[("time_zone", name)])
            .await
            .assert_redirect_back_with_errors(&["time_zone"]);
    }

    assert_eq!(zone_prop(&app, &admin).await, "Asia/Jakarta");
    assert!(entries("organization.time_zone_changed").await.is_empty());
}
