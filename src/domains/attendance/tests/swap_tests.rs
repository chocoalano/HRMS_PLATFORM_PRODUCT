//! Changing shifts with a colleague.

use laravel::model::update;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use super::common::{HR, MONDAY, Person, SELF, at, employee, joins, link, punched, reports_to};
use super::roster_tests::shift;
use crate::domains::employees::records::Employee;
use crate::testing::fixtures::workforce::{suspends, told_to, waits_at_most};
use crate::testing::fixtures::{create, in_tenant, platform};

const WEEK: &str = "/attendance/roster?week=2026-12-14";
const TUESDAY: &str = "2026-12-15";
const WEDNESDAY: &str = "2026-12-16";

pub(super) struct Floor {
    hr: Person,
    budi: Person,
    citra: Person,
    andi: Person,
    budi_id: u64,
    citra_id: u64,
    dewi_id: u64,
    morning: u64,
    evening: u64,
}

async fn works_in(employee: u64, department: &str) {
    in_tenant("maju-jaya", async || {
        update!(Employee::query().filter(Employee::id.eq(employee)) {
            department: Some(department.to_owned()),
        })
        .await
        .unwrap();
    })
    .await;
}

async fn props(app: &Application, who: &Person, path: &str, name: &str) -> Vec<Value> {
    who.get(app, path)
        .await
        .assert_ok()
        .assert_inertia()
        .prop(name)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_else(|| panic!("no list {name}"))
}

async fn roster(app: &Application, hr: &Person, employee: u64, shift: u64, day: &str) {
    let fill = json!({ "employee_ids": [employee], "from": day, "to": day,
        "weekdays": [1, 2, 3, 4, 5, 6, 7], "shift": shift.to_string() });
    hr.post(app, "/attendance/roster", fill)
        .await
        .assert_redirect_back_without_errors();
}

async fn entry(app: &Application, hr: &Person, employee: u64, day: &str) -> Option<u64> {
    props(app, hr, WEEK, "entries")
        .await
        .iter()
        .find(|one| one["employee_id"] == employee && one["date"] == day)
        .and_then(|one| one["id"].as_u64())
}

/// Budi works Tuesday morning and Citra Wednesday evening, both in the warehouse under Andi. Dewi
/// is in another department.
pub(super) async fn floor(app: &Application, platform: &FakePlatform) -> Floor {
    app.travel_to(at(MONDAY, "07:00"));
    joins(platform, "sub-citra", "Citra Lestari");
    joins(platform, "sub-andi", "Andi Pratama");
    let hr = Person::with(app, platform, "sub-sari", &HR).await;
    let budi = Person::with(app, platform, "sub-budi", &SELF).await;
    let citra = Person::with(app, platform, "sub-citra", &SELF).await;
    let andi = Person::with(app, platform, "sub-andi", &SELF).await;
    let budi_id = employee("E-1", "Budi Santoso").await.id;
    let citra_id = employee("E-2", "Citra Lestari").await.id;
    let andi_id = employee("E-3", "Andi Pratama").await.id;
    let dewi_id = employee("E-4", "Dewi Anggraini").await.id;
    for (id, sub) in [(budi_id, "sub-budi"), (citra_id, "sub-citra"), (andi_id, "sub-andi")] {
        link(id, sub).await;
        works_in(id, "Gudang").await;
    }
    works_in(dewi_id, "Keuangan").await;
    reports_to(budi_id, andi_id, "2026-01-01").await;
    let times = |code: &str, starts: &str, ends: &str| {
        json!({ "code": code, "name": code, "starts": starts, "ends": ends,
            "break_minutes": 60, "tolerance_minutes": 10 })
    };
    let morning = shift(app, &hr, times("PAGI", "08:00", "17:00")).await;
    let evening = shift(app, &hr, times("SORE", "14:00", "22:00")).await;
    roster(app, &hr, budi_id, morning, TUESDAY).await;
    roster(app, &hr, citra_id, evening, WEDNESDAY).await;

    Floor {
        hr,
        budi,
        citra,
        andi,
        budi_id,
        citra_id,
        dewi_id,
        morning,
        evening,
    }
}

fn ask(entry_id: u64, colleague_entry_id: u64) -> Value {
    json!({ "entry_id": entry_id, "colleague_entry_id": colleague_entry_id, "reason": "Urusan keluarga" })
}

#[laravel::test(app = create)]
async fn shifts_change_hands_once_the_colleague_and_the_manager_agree(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let floor = floor(&app, &platform).await;
    let mine = entry(&app, &floor.hr, floor.budi_id, TUESDAY).await.unwrap();
    let theirs = entry(&app, &floor.hr, floor.citra_id, WEDNESDAY).await.unwrap();

    let offered = props(&app, &floor.budi, "/attendance/swaps", "theirs").await;
    assert_eq!(offered.len(), 1);
    assert_eq!(
        (&offered[0]["id"], &offered[0]["name"]),
        (&json!(theirs), &json!("Citra Lestari"))
    );
    floor
        .budi
        .post(&app, "/attendance/swaps", ask(mine, theirs))
        .await
        .assert_redirect_back_without_errors();
    assert!(
        props(&app, &floor.andi, "/attendance/approvals", "swaps")
            .await
            .is_empty()
    );

    let asked = props(&app, &floor.citra, "/attendance/swaps", "swaps").await;
    assert_eq!(
        (&asked[0]["status"], &asked[0]["can_answer"]),
        (&json!("asked"), &json!(true))
    );
    let id = asked[0]["id"].as_u64().unwrap();
    let answer = format!("/attendance/swaps/{id}");
    floor
        .budi
        .put(&app, &answer, json!({ "agree": true }))
        .await
        .assert_redirect_back_with_errors(&["swap"]);
    floor
        .citra
        .put(&app, &answer, json!({ "agree": true }))
        .await
        .assert_redirect_back_without_errors();
    // Citra has answered: the invitation no longer waits.
    assert!(told_to("sub-citra").await.iter().all(|(_, dealt)| *dealt));

    let waiting = props(&app, &floor.andi, "/attendance/approvals", "swaps").await;
    assert_eq!(waiting.len(), 1);
    let decide = format!("/attendance/swap-decisions/{id}");
    floor
        .citra
        .put(&app, &decide, json!({ "approved": true }))
        .await
        .assert_redirect_back_with_errors(&["decision"]);
    floor
        .andi
        .put(&app, &decide, json!({ "approved": false }))
        .await
        .assert_redirect_back_with_errors(&["note"]);
    floor
        .andi
        .put(&app, &decide, json!({ "approved": true }))
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(entry(&app, &floor.hr, floor.budi_id, WEDNESDAY).await, Some(theirs));
    assert_eq!(entry(&app, &floor.hr, floor.citra_id, TUESDAY).await, Some(mine));
    assert_eq!(entry(&app, &floor.hr, floor.budi_id, TUESDAY).await, None);
    assert_eq!(
        props(&app, &floor.budi, "/attendance/swaps", "swaps").await[0]["status"],
        "approved"
    );
}

#[laravel::test(app = create)]
async fn a_shift_is_only_changed_while_it_can_still_be_worked_by_someone_who_fits(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let floor = floor(&app, &platform).await;
    let mine = entry(&app, &floor.hr, floor.budi_id, TUESDAY).await.unwrap();
    let theirs = entry(&app, &floor.hr, floor.citra_id, WEDNESDAY).await.unwrap();
    let refused = async |body: Value, field: &str| {
        floor
            .budi
            .post(&app, "/attendance/swaps", body)
            .await
            .assert_redirect_back_with_errors(&[field]);
    };

    // Someone else's shift offered as one's own, and a colleague of another department.
    refused(ask(theirs, mine), "entry_id").await;
    roster(&app, &floor.hr, floor.dewi_id, floor.morning, WEDNESDAY).await;
    let dewi = entry(&app, &floor.hr, floor.dewi_id, WEDNESDAY).await.unwrap();
    refused(ask(mine, dewi), "colleague_entry_id").await;
    // Citra already works that morning, so taking Budi's evening there would be twice at once.
    roster(&app, &floor.hr, floor.citra_id, floor.evening, TUESDAY).await;
    refused(ask(mine, theirs), "colleague_entry_id").await;
    floor
        .hr
        .delete(
            &app,
            &format!(
                "/attendance/roster/{}",
                entry(&app, &floor.hr, floor.citra_id, TUESDAY).await.unwrap()
            ),
        )
        .await
        .assert_redirect_back_without_errors();

    floor
        .budi
        .post(&app, "/attendance/swaps", ask(mine, theirs))
        .await
        .assert_redirect_back_without_errors();
    refused(ask(mine, theirs), "entry_id").await;
    let id = props(&app, &floor.budi, "/attendance/swaps", "swaps").await[0]["id"]
        .as_u64()
        .unwrap();
    floor
        .citra
        .put(&app, &format!("/attendance/swaps/{id}"), json!({ "agree": false }))
        .await
        .assert_redirect_back_without_errors();
    assert!(
        props(&app, &floor.andi, "/attendance/approvals", "swaps")
            .await
            .is_empty()
    );

    punched(floor.citra_id, WEDNESDAY).await;
    refused(ask(mine, theirs), "colleague_entry_id").await;
}

#[laravel::test(app = create)]
async fn a_swap_with_someone_who_may_no_longer_work_it_is_closed(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let floor = floor(&app, &platform).await;
    let mine = entry(&app, &floor.hr, floor.budi_id, TUESDAY).await.unwrap();
    let theirs = entry(&app, &floor.hr, floor.citra_id, WEDNESDAY).await.unwrap();
    floor
        .budi
        .post(&app, "/attendance/swaps", ask(mine, theirs))
        .await
        .assert_redirect_back_without_errors();
    let id = props(&app, &floor.budi, "/attendance/swaps", "swaps").await[0]["id"]
        .as_u64()
        .unwrap();
    floor
        .citra
        .put(&app, &format!("/attendance/swaps/{id}"), json!({ "agree": true }))
        .await
        .assert_redirect_back_without_errors();
    suspends("sub-citra").await;
    floor
        .andi
        .put(
            &app,
            &format!("/attendance/swap-decisions/{id}"),
            json!({ "approved": true }),
        )
        .await
        .assert_redirect_back_with_errors(&["decision"]);

    app.command("attendance:close-departed").await.assert_successful();

    assert_eq!(
        props(&app, &floor.budi, "/attendance/swaps", "swaps").await[0]["status"],
        "cancelled"
    );
}

#[laravel::test(app = create)]
async fn an_agreed_swap_left_too_long_is_brought_up_again(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let mut floor = floor(&app, &platform).await;
    waits_at_most("swap", 2).await;
    let mine = entry(&app, &floor.hr, floor.budi_id, TUESDAY).await.unwrap();
    let theirs = entry(&app, &floor.hr, floor.citra_id, WEDNESDAY).await.unwrap();
    floor
        .budi
        .post(&app, "/attendance/swaps", ask(mine, theirs))
        .await
        .assert_redirect_back_without_errors();
    let id = props(&app, &floor.budi, "/attendance/swaps", "swaps").await[0]["id"]
        .as_u64()
        .unwrap();
    floor
        .citra
        .put(&app, &format!("/attendance/swaps/{id}"), json!({ "agree": true }))
        .await
        .assert_redirect_back_without_errors();

    app.travel_to(at(MONDAY, "10:00"));
    app.command("attendance:chase").await.assert_successful();
    let late = |told: Vec<(String, bool)>| {
        told.into_iter()
            .filter(|(title, _)| title.starts_with("Lewat batas waktu:"))
            .collect::<Vec<_>>()
    };
    assert_eq!(late(told_to("sub-andi").await).len(), 1);

    floor.andi.again(&app, &platform).await;
    floor
        .andi
        .put(
            &app,
            &format!("/attendance/swap-decisions/{id}"),
            json!({ "approved": true }),
        )
        .await
        .assert_redirect_back_without_errors();
    assert!(told_to("sub-andi").await.iter().all(|(_, dealt)| *dealt));
}

#[laravel::test(app = create)]
async fn whoever_else_was_in_a_swap_hears_that_it_is_off(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let floor = floor(&app, &platform).await;
    let mine = entry(&app, &floor.hr, floor.budi_id, TUESDAY).await.unwrap();
    let theirs = entry(&app, &floor.hr, floor.citra_id, WEDNESDAY).await.unwrap();
    let off = async |sub: &str| {
        told_to(sub)
            .await
            .iter()
            .filter(|(title, _)| title.contains("dibatalkan"))
            .count()
    };
    let asked = async || {
        floor
            .budi
            .post(&app, "/attendance/swaps", ask(mine, theirs))
            .await
            .assert_redirect_back_without_errors();

        props(&app, &floor.budi, "/attendance/swaps", "swaps").await[0]["id"]
            .as_u64()
            .unwrap()
    };

    let id = asked().await;
    floor
        .budi
        .delete(&app, &format!("/attendance/swaps/{id}"))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(off("sub-citra").await, 1);
    assert_eq!(off("sub-budi").await, 0, "who took it back is not told so");

    let id = asked().await;
    floor
        .citra
        .put(&app, &format!("/attendance/swaps/{id}"), json!({ "agree": true }))
        .await
        .assert_redirect_back_without_errors();
    suspends("sub-citra").await;
    app.command("attendance:close-departed").await.assert_successful();

    assert_eq!(off("sub-budi").await, 1);
    assert_eq!(off("sub-citra").await, 1, "nobody writes to the one who is gone");
}
