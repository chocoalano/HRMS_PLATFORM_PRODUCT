//! Reconciling what was published and sent with what the subscribers received: the table that
//! compares two lists of event ids, the lists that are refused, a run that makes the deliveries that
//! were never made, a run against what a subscriber says it holds, and sending what it lacks again.

use std::collections::BTreeSet;

use laravel::db::Json;
use laravel::http::client::{self, HttpFake};
use laravel::model::{create as insert, update};
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

use super::subscription_tests::{URL_A, URL_B, audits, office, person, register, switch, variables};
use super::webhook_delivery_tests::publish as publish_event;
use crate::domains::integrations::application::ports::ReconciliationPorts;
use crate::domains::integrations::domain::repositories::ReconciliationRepository;
use crate::domains::integrations::infrastructure::records::{ReconciliationRunRow, WebhookDeliveryRow};
use crate::domains::integrations::{
    BadRow, Kind, ListRefusal, ListRow, MAX_IDS, PAYROLL_RECONCILIATION_PATH, Problem, ReconciliationRefusal, Resent,
    Run, Window, compare, deliver_webhooks, normalize, parse_ids, reconcile_events, reconciliation_ports,
    webhook_ports_with,
};
use crate::shared::events::{self, Envelope, OutboxEvent};
use crate::shared::files::spreadsheet;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::tenant;
use crate::testing::fixtures::{create, in_tenant, tenant_id};

const A: &str = "11111111-1111-4111-8111-111111111111";
const B: &str = "22222222-2222-4222-8222-222222222222";
const C: &str = "33333333-3333-4333-8333-333333333333";
/// With letters, so that letter case is something a test can tell.
const L: &str = "abcdef01-2345-4678-89ab-cdef01234567";
const UNKNOWN: &str = "99999999-9999-4999-8999-999999999999";

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|id| (*id).to_owned()).collect()
}

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

/// The hour around the moment the office opens.
fn around() -> (Timestamp, Timestamp) {
    (at("2026-12-14T01:00:00Z"), at("2026-12-14T03:00:00Z"))
}

// What is compared.

#[test]
fn compare_table() {
    let upper = L.to_uppercase();
    let padded = format!("  {upper}\t");
    // (published, received, both, missing, unknown, duplicates)
    #[allow(clippy::type_complexity)]
    let table: Vec<(
        Vec<String>,
        Vec<String>,
        Vec<String>,
        Vec<String>,
        Vec<String>,
        Vec<String>,
    )> = vec![
        // Both have them all.
        (ids(&[A, B]), ids(&[A, B]), ids(&[A, B]), vec![], vec![], vec![]),
        // The receiver lacks one.
        (ids(&[A, B]), ids(&[A]), ids(&[A]), ids(&[B]), vec![], vec![]),
        // The receiver lacks everything.
        (ids(&[A, B]), vec![], vec![], ids(&[A, B]), vec![], vec![]),
        // HRMS has no such event.
        (ids(&[A]), ids(&[A, C]), ids(&[A]), vec![], ids(&[C]), vec![]),
        (vec![], ids(&[C]), vec![], vec![], ids(&[C]), vec![]),
        // The list names one twice: it is one id, and it is a duplicate.
        (ids(&[A]), ids(&[A, A]), ids(&[A]), vec![], vec![], ids(&[A])),
        (ids(&[A]), ids(&[A, A, A]), ids(&[A]), vec![], vec![], ids(&[A])),
        // A duplicate of something HRMS has no event for is unknown once, and a duplicate.
        (vec![], ids(&[C, C]), vec![], vec![], ids(&[C]), ids(&[C])),
        // Letter case and spaces make no difference.
        (ids(&[L]), vec![upper.clone()], ids(&[L]), vec![], vec![], vec![]),
        (ids(&[L]), vec![padded.clone()], ids(&[L]), vec![], vec![], vec![]),
        (
            ids(&[L]),
            vec![L.to_owned(), upper.clone()],
            ids(&[L]),
            vec![],
            vec![],
            ids(&[L]),
        ),
        (vec![upper.clone()], ids(&[L]), ids(&[L]), vec![], vec![], vec![]),
        // An event published twice is one event.
        (ids(&[A, A]), ids(&[A]), ids(&[A]), vec![], vec![], vec![]),
        (ids(&[A, A]), vec![], vec![], ids(&[A]), vec![], vec![]),
        // The answer is sorted whatever the order of the lists.
        (ids(&[B, A]), ids(&[B, A]), ids(&[A, B]), vec![], vec![], vec![]),
        (ids(&[C, B, A]), ids(&[A]), ids(&[A]), ids(&[B, C]), vec![], vec![]),
        // Nothing on either side.
        (vec![], vec![], vec![], vec![], vec![], vec![]),
    ];

    for (number, (published, received, both, missing, unknown, duplicates)) in table.into_iter().enumerate() {
        let outcome = compare(&published, &received);
        assert_eq!(outcome.both, both, "case {number}: both");
        assert_eq!(outcome.missing, missing, "case {number}: missing");
        assert_eq!(outcome.unknown, unknown, "case {number}: unknown");
        assert_eq!(outcome.duplicates, duplicates, "case {number}: duplicates");
    }
}

#[test]
fn an_id_is_compared_without_spaces_and_in_lower_case() {
    assert_eq!(normalize(&format!(" \t{}\n", L.to_uppercase())), L);
    assert_eq!(normalize(L), L);
    assert_eq!(normalize(""), "");
}

fn row(number: usize, cell: &str) -> ListRow {
    ListRow {
        number,
        cells: vec![cell.to_owned()],
    }
}

fn rows(cells: &[&str]) -> Vec<ListRow> {
    cells.iter().enumerate().map(|(at, cell)| row(at + 1, cell)).collect()
}

#[test]
fn the_ids_of_a_list_are_read_with_or_without_a_header() {
    let upper = format!(" {} ", B.to_uppercase());

    // A first row that is no id is the header, whatever it says.
    assert_eq!(parse_ids(&rows(&["event_id", A, &upper])), Ok(ids(&[A, B])));
    assert_eq!(parse_ids(&rows(&["apa saja", A])), Ok(ids(&[A])));
    // A first row that is an id is an id.
    assert_eq!(parse_ids(&rows(&[A, B])), Ok(ids(&[A, B])));
    // The order of the file is kept, and so are the repeats.
    assert_eq!(parse_ids(&rows(&["event_id", B, A, B])), Ok(ids(&[B, A, B])));
}

#[test]
fn a_list_with_nothing_in_it_is_refused() {
    assert_eq!(parse_ids(&[]), Err(ListRefusal::Empty));
    assert_eq!(parse_ids(&rows(&["event_id"])), Err(ListRefusal::Empty));
}

#[test]
fn a_list_with_one_bad_row_is_refused_with_a_report_of_every_bad_row() {
    let found = parse_ids(&rows(&["event_id", A, "bukan-uuid", B, "1234", C]));

    assert_eq!(
        found,
        Err(ListRefusal::Rows {
            total: 2,
            shown: vec![
                BadRow {
                    row: 3,
                    problem: Problem::NotUuid
                },
                BadRow {
                    row: 5,
                    problem: Problem::NotUuid
                },
            ],
        })
    );

    // The numbers are the file's, not the position among the rows that were left.
    let skipping = vec![row(1, "event_id"), row(4, A), row(9, "x")];
    assert_eq!(
        parse_ids(&skipping),
        Err(ListRefusal::Rows {
            total: 1,
            shown: vec![BadRow {
                row: 9,
                problem: Problem::NotUuid
            }],
        })
    );
}

#[test]
fn only_the_plain_form_of_a_uuid_is_an_id() {
    let compact = A.replace('-', "");
    let braced = format!("{{{A}}}");
    let urn = format!("urn:uuid:{A}");
    let short = &A[..35];
    let long = format!("{A}0");
    let not_hex = A.replacen('1', "g", 1);
    let moved = A.replacen('-', "", 1) + "1";
    let swapped = A.replacen('-', "x", 1);
    for wrong in [
        "",
        " ",
        compact.as_str(),
        braced.as_str(),
        urn.as_str(),
        short,
        long.as_str(),
        not_hex.as_str(),
        moved.as_str(),
        swapped.as_str(),
    ] {
        let found = parse_ids(&rows(&["event_id", wrong]));
        assert!(
            matches!(found, Err(ListRefusal::Rows { total: 1, .. })),
            "{wrong:?}: {found:?}"
        );
    }
}

#[test]
fn a_row_with_more_than_the_one_column_is_reported() {
    let two = ListRow {
        number: 3,
        cells: vec![B.to_owned(), "catatan".to_owned()],
    };
    // An empty cell beside the id is nothing.
    let padded = ListRow {
        number: 4,
        cells: vec![C.to_owned(), String::new()],
    };
    let mut list = rows(&["event_id", A]);
    list.push(two);
    list.push(padded);

    assert_eq!(
        parse_ids(&list),
        Err(ListRefusal::Rows {
            total: 1,
            shown: vec![BadRow {
                row: 3,
                problem: Problem::ExtraColumns
            }],
        })
    );
}

#[test]
fn a_report_names_the_first_hundred_bad_rows_and_counts_them_all() {
    let mut list = vec![row(1, "event_id")];
    list.extend((2..152).map(|number| row(number, "salah")));

    let Err(ListRefusal::Rows { total, shown }) = parse_ids(&list) else {
        panic!("refused");
    };

    assert_eq!(total, 150);
    assert_eq!(shown.len(), 100);
    assert_eq!(shown[0].row, 2);
    assert_eq!(shown[99].row, 101);
}

fn uuid(number: usize) -> String {
    format!("{number:08x}-0000-4000-8000-000000000000")
}

#[test]
fn a_list_holds_fifty_thousand_ids_and_no_more() {
    assert_eq!(MAX_IDS, 50_000);
    let mut list = vec![row(1, "event_id")];
    list.extend((0..MAX_IDS).map(|number| row(number + 2, &uuid(number))));
    assert_eq!(parse_ids(&list).unwrap().len(), 50_000);

    list.push(row(50_002, &uuid(50_000)));
    assert_eq!(parse_ids(&list), Err(ListRefusal::TooMany));

    // Without a header the same number of rows is one id more than allowed.
    let mut bare: Vec<ListRow> = (0..=MAX_IDS).map(|number| row(number + 1, &uuid(number))).collect();
    assert_eq!(parse_ids(&bare), Err(ListRefusal::TooMany));
    bare.pop();
    assert_eq!(parse_ids(&bare).unwrap().len(), 50_000);

    // Too many is said before the bad rows are, however many there are.
    let many_wrong: Vec<ListRow> = (0..MAX_IDS + 10).map(|number| row(number + 1, "salah")).collect();
    assert_eq!(parse_ids(&many_wrong), Err(ListRefusal::TooMany));
}

#[test]
fn a_window_ends_after_it_starts() {
    let (from, to) = around();

    assert_eq!(Window::new(from, to), Some(Window { from, to }));
    assert_eq!(Window::new(from, from), None);
    assert_eq!(Window::new(to, from), None);
}

#[test]
fn the_payroll_reconciliation_is_linked_not_duplicated() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    assert_eq!(PAYROLL_RECONCILIATION_PATH, "/payroll/reconciliation");

    // The page is the one payroll serves.
    let routes = std::fs::read_to_string(root.join("src/routes/web.rs")).unwrap();
    assert!(
        routes.contains(&format!(
            "route.get(\"{PAYROLL_RECONCILIATION_PATH}\", payroll_reconciliations::index)"
        )),
        "the page the link points at is not routed"
    );
    // The accounting hand-over of payroll is reconciled there and nowhere in the integrations.
    let _ = std::mem::size_of::<crate::domains::payroll::reconcile_accounting::Reconciliation>();
    for file in [
        "src/domains/integrations/domain/reconciliation.rs",
        "src/domains/integrations/application/services/reconcile_events.rs",
        "src/domains/integrations/infrastructure/postgres_reconciliation_repository.rs",
    ] {
        let code = std::fs::read_to_string(root.join(file)).unwrap();
        for banned in [
            "reconcile_accounting",
            "payroll::",
            "accounting_deliveries",
            "AccountingDelivery",
        ] {
            assert!(!code.contains(banned), "{file} mentions {banned}");
        }
    }
}

// What a tenant's database holds.

async fn here<T>(work: impl AsyncFnOnce(Tenant) -> T) -> T {
    in_tenant("maju-jaya", async || work(tenant().await).await).await
}

/// Publishes an event stamped with the application's clock: the database would stamp it with its own.
async fn publish(subject: &str) {
    publish_event(subject).await;
    here(async |tenant| {
        let newest = events::latest_id(TenantScope::of(&tenant)).await.unwrap();
        update!(OutboxEvent::query().filter(OutboxEvent::id.eq(newest)) {
            occurred_at: laravel::now().timestamp(),
        })
        .await
        .unwrap();
    })
    .await
}

async fn pass_on() {
    events::relay().await.unwrap();
}

/// The event ids of the outbox, the oldest first.
async fn outbox_ids() -> Vec<String> {
    here(async |_| {
        OutboxEvent::query()
            .order_by(OutboxEvent::id.asc())
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|event| event.event_id)
            .collect()
    })
    .await
}

async fn held(subscription: u64) -> Vec<WebhookDeliveryRow> {
    here(async |_| {
        WebhookDeliveryRow::query()
            .filter(WebhookDeliveryRow::subscription_id.eq(subscription))
            .order_by(WebhookDeliveryRow::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

async fn delivery_of(subscription: u64, event_id: &str) -> Option<WebhookDeliveryRow> {
    held(subscription)
        .await
        .into_iter()
        .find(|row| row.event_id == event_id)
}

async fn lose(subscription: u64, event_id: &str) {
    here(async |_| {
        laravel::db::query!(
            "DELETE FROM webhook_deliveries WHERE subscription_id = {subscription} AND event_id = {event_id}"
        )
        .statement()
        .await
        .unwrap();
    })
    .await
}

async fn set_status(subscription: u64, event_id: &str, status: &str) {
    let status = status.to_owned();
    here(async |_| {
        update!(WebhookDeliveryRow::query().filter(
            WebhookDeliveryRow::subscription_id.eq(subscription) & WebhookDeliveryRow::event_id.eq(event_id.to_owned())
        ) {
            status: status,
        })
        .await
        .unwrap();
    })
    .await
}

fn receiver() -> HttpFake {
    client::fake().with(
        "penerima-a.example.test/*",
        client::sequence().when_empty(client::response().status(200).json(json!({ "received": true }))),
    )
}

/// The job that sends what is due.
async fn deliver() {
    here(async |tenant| {
        deliver_webhooks::deliver_due(&webhook_ports_with(false, variables()), &tenant)
            .await
            .unwrap();
    })
    .await
}

fn list_of(event_ids: &[&str]) -> Vec<u8> {
    let mut text = String::from("event_id\n");
    for id in event_ids {
        text.push_str(id);
        text.push('\n');
    }

    text.into_bytes()
}

async fn internal_as(sub: &str, from: Timestamp, to: Timestamp) -> Result<Run, ReconciliationRefusal> {
    in_tenant("maju-jaya", async || {
        let (tenant, actor) = (tenant().await, person(sub).await);
        reconcile_events::internal(&reconciliation_ports(), &tenant, &actor, from, to)
            .await
            .unwrap()
    })
    .await
}

async fn internal(from: Timestamp, to: Timestamp) -> Run {
    internal_as("sub-sari", from, to).await.expect("run")
}

async fn against_as(
    sub: &str,
    subscription: u64,
    window: (Timestamp, Timestamp),
    file: &[u8],
) -> Result<Run, ReconciliationRefusal> {
    in_tenant("maju-jaya", async || {
        let (tenant, actor) = (tenant().await, person(sub).await);
        reconcile_events::against_list(
            &reconciliation_ports(),
            &tenant,
            &actor,
            subscription,
            window.0,
            window.1,
            file,
        )
        .await
        .unwrap()
    })
    .await
}

async fn against(subscription: u64, file: &[u8]) -> Run {
    against_as("sub-sari", subscription, around(), file).await.expect("run")
}

async fn redeliver_as(sub: &str, run: u64) -> Result<Resent, ReconciliationRefusal> {
    in_tenant("maju-jaya", async || {
        let (tenant, actor) = (tenant().await, person(sub).await);
        reconcile_events::redeliver_missing(&reconciliation_ports(), &tenant, &actor, run)
            .await
            .unwrap()
    })
    .await
}

async fn redeliver(run: u64) -> Resent {
    redeliver_as("sub-sari", run).await.expect("sent again")
}

async fn runs_as(sub: &str) -> Result<Vec<Run>, ReconciliationRefusal> {
    in_tenant("maju-jaya", async || {
        let (tenant, actor) = (tenant().await, person(sub).await);
        reconcile_events::runs(&reconciliation_ports(), &tenant, &actor)
            .await
            .unwrap()
    })
    .await
}

async fn run_as(sub: &str, id: u64) -> Result<Run, ReconciliationRefusal> {
    in_tenant("maju-jaya", async || {
        let (tenant, actor) = (tenant().await, person(sub).await);
        reconcile_events::run(&reconciliation_ports(), &tenant, &actor, id)
            .await
            .unwrap()
    })
    .await
}

async fn stored_runs() -> Vec<Run> {
    here(async |tenant| {
        reconciliation_ports()
            .runs()
            .recent(TenantScope::of(&tenant), 100)
            .await
            .unwrap()
    })
    .await
}

/// Three events, each sent to the subscriber of `hrms.employee.*`; their ids.
async fn three_events() -> (u64, Vec<String>) {
    let subscription = register(URL_A, &["hrms.employee.*"]).await.id;
    for subject in ["E-001", "E-002", "E-003"] {
        publish(subject).await;
    }
    pass_on().await;

    (subscription, outbox_ids().await)
}

// The run that looks only at HRMS.

#[laravel::test(app = create)]
async fn internal_run_finds_orphans_and_recreates_them_idempotently(app: Application) {
    office(&app).await;
    let first = register(URL_A, &["hrms.employee.*"]).await;
    // Asks for nothing that is published here.
    let other = register(URL_B, &["hrms.payroll.*"]).await;
    // Switched off: nothing is owed to it.
    let off = register(URL_B, &["hrms.employee.created.v1"]).await;
    publish("E-001").await;
    publish("E-002").await;
    pass_on().await;
    switch(off.id, false).await.unwrap();
    // Not passed on yet: the relay has not come to it, so nothing is missing.
    publish("E-003").await;
    let ids = outbox_ids().await;
    lose(first.id, &ids[0]).await;
    lose(off.id, &ids[1]).await;
    assert_eq!(held(first.id).await.len(), 1);
    let (from, to) = around();

    let found = internal(from, to).await;

    assert_eq!(found.kind, Kind::Internal);
    assert_eq!(found.subscription_id, None);
    assert_eq!(found.received, None);
    // Two events owed to one subscription that is on.
    assert_eq!(found.published, 2);
    assert_eq!(found.orphans, 1);
    assert_eq!(found.recreated, 1);
    assert_eq!(found.missing_ids, vec![ids[0].clone()]);
    assert!(found.unknown_ids.is_empty());
    // The one that was lost is back, as it would have been made, and nothing else was made.
    let made = held(first.id).await;
    assert_eq!(made.len(), 2);
    let back = delivery_of(first.id, &ids[0]).await.expect("made again");
    let event = here(async |_| {
        OutboxEvent::query()
            .filter(OutboxEvent::event_id.eq(ids[0].clone()))
            .first()
            .await
            .unwrap()
            .unwrap()
    })
    .await;
    assert_eq!(back.status, "pending");
    assert_eq!(back.event_name, event.name);
    assert_eq!(back.body, Envelope::of(&event).to_json().to_string());
    assert!(held(other.id).await.is_empty());
    assert!(delivery_of(off.id, &ids[1]).await.is_none());
    assert!(delivery_of(first.id, &ids[2]).await.is_none());

    // Again: nothing is missing, and nothing is made twice.
    let again = internal(from, to).await;
    assert_eq!((again.published, again.orphans, again.recreated), (2, 0, 0));
    assert!(again.missing_ids.is_empty());
    assert_eq!(held(first.id).await.len(), 2);
    assert_eq!(stored_runs().await.len(), 2);
}

#[laravel::test(app = create)]
async fn internal_run_looks_only_at_the_window(app: Application) {
    office(&app).await;
    let subscription = register(URL_A, &["hrms.employee.*"]).await.id;
    publish("E-001").await;
    app.travel(2.hours());
    publish("E-002").await;
    pass_on().await;
    let ids = outbox_ids().await;
    lose(subscription, &ids[0]).await;
    lose(subscription, &ids[1]).await;

    // Two o'clock: the first only, and the edge that ends the window is not in it.
    let morning = internal(at("2026-12-14T01:00:00Z"), at("2026-12-14T03:00:00Z")).await;
    assert_eq!((morning.published, morning.orphans), (1, 1));
    assert_eq!(morning.missing_ids, vec![ids[0].clone()]);
    assert!(delivery_of(subscription, &ids[1]).await.is_none());

    // Four o'clock: the second, and the edge that starts the window is in it.
    let evening = internal(at("2026-12-14T04:00:00Z"), at("2026-12-14T05:00:00Z")).await;
    assert_eq!((evening.published, evening.orphans), (1, 1));
    assert_eq!(evening.missing_ids, vec![ids[1].clone()]);
    assert_eq!(held(subscription).await.len(), 2);

    let nothing = internal(at("2026-12-14T02:00:01Z"), at("2026-12-14T03:59:59Z")).await;
    assert_eq!((nothing.published, nothing.orphans), (0, 0));
    // An event at the very end of a window belongs to the next one.
    let ending = internal(at("2026-12-14T01:00:00Z"), at("2026-12-14T02:00:00Z")).await;
    assert_eq!((ending.published, ending.orphans), (0, 0));
}

#[laravel::test(app = create)]
async fn events_from_before_the_subscription_are_not_owed_to_it(app: Application) {
    office(&app).await;
    publish("E-000").await;
    pass_on().await;
    let subscription = register(URL_A, &["hrms.employee.*"]).await.id;
    publish("E-001").await;
    pass_on().await;
    let ids = outbox_ids().await;
    assert!(held(subscription).await.iter().all(|row| row.event_id == ids[1]));

    let (from, to) = around();
    let internal = internal(from, to).await;
    assert_eq!((internal.published, internal.orphans), (1, 0));
    let listed = against(subscription, &list_of(&[&ids[1]])).await;
    assert_eq!(
        (listed.published, listed.matched, listed.missing, listed.unknown),
        (1, 1, 0, 0)
    );
    // The older event is not something HRMS owes it, so listing it is listing something unknown.
    let older = against(subscription, &list_of(&[&ids[0], &ids[1]])).await;
    assert_eq!((older.published, older.matched, older.unknown), (1, 1, 1));
}

// The run against what a subscriber holds.

#[laravel::test(app = create)]
async fn a_run_against_a_list_tells_what_both_have_what_is_missing_and_what_is_unknown(app: Application) {
    office(&app).await;
    let (subscription, ids) = three_events().await;
    // The first in capitals with spaces, the second twice, one HRMS never published, the third absent.
    let first = format!("  {}  ", ids[0].to_uppercase());
    let file = list_of(&[&first, &ids[1], &ids[1], UNKNOWN]);

    let found = against(subscription, &file).await;

    assert_eq!(found.kind, Kind::List);
    assert_eq!(found.subscription_id, Some(subscription));
    assert_eq!(found.published, 3);
    assert_eq!(found.received, Some(4));
    assert_eq!(found.matched, 2);
    assert_eq!(found.missing, 1);
    assert_eq!(found.unknown, 1);
    assert_eq!(found.duplicates, 1);
    assert_eq!(found.missing_ids, vec![ids[2].clone()]);
    assert_eq!(found.unknown_ids, vec![UNKNOWN.to_owned()]);
    assert_eq!((found.orphans, found.recreated, found.redelivered), (0, 0, 0));
    assert_eq!(found.redelivered_at, None);
    // Looking changes nothing.
    assert_eq!(held(subscription).await.len(), 3);
    assert_eq!(
        held(subscription)
            .await
            .iter()
            .map(|row| row.resends)
            .collect::<Vec<_>>(),
        vec![0, 0, 0]
    );
}

#[laravel::test(app = create)]
async fn a_list_in_a_workbook_is_read_like_one_in_a_csv(app: Application) {
    office(&app).await;
    let (subscription, ids) = three_events().await;
    let cells: Vec<Vec<String>> = ["event_id", ids[0].as_str(), ids[1].as_str()]
        .into_iter()
        .map(|cell| vec![cell.to_owned()])
        .collect();
    let book = spreadsheet::xlsx_bytes(&cells).unwrap();

    let found = against(subscription, &book).await;

    assert_eq!((found.published, found.received, found.matched), (3, Some(2), 2));
    assert_eq!(found.missing_ids, vec![ids[2].clone()]);
    assert!(found.unknown_ids.is_empty());
}

#[laravel::test(app = create)]
async fn a_list_that_names_all_of_them_leaves_nothing_missing(app: Application) {
    office(&app).await;
    let (subscription, ids) = three_events().await;
    let names: Vec<&str> = ids.iter().map(String::as_str).collect();

    let found = against(subscription, &list_of(&names)).await;

    assert_eq!(
        (
            found.published,
            found.matched,
            found.missing,
            found.unknown,
            found.duplicates
        ),
        (3, 3, 0, 0, 0)
    );
    assert!(found.missing_ids.is_empty() && found.unknown_ids.is_empty());
    // Nothing to send again; asking for it does not fail and does nothing.
    assert_eq!(redeliver(found.id).await, Resent::default());
}

#[laravel::test(app = create)]
async fn a_run_against_a_list_looks_at_the_events_of_that_subscription_in_the_window(app: Application) {
    office(&app).await;
    let employees = register(URL_A, &["hrms.employee.*"]).await.id;
    let payroll = register(URL_B, &["hrms.payroll.*"]).await.id;
    publish("E-001").await;
    app.travel(5.hours());
    publish("E-002").await;
    pass_on().await;
    let ids = outbox_ids().await;

    // The second happened after the window.
    let early = against(employees, &list_of(&[&ids[0]])).await;
    assert_eq!(
        (early.published, early.matched, early.missing, early.unknown),
        (1, 1, 0, 0)
    );
    // The subscriber of payroll was owed neither: what it lists is not something HRMS owes it.
    let wrong = against(payroll, &list_of(&[&ids[0]])).await;
    assert_eq!(
        (wrong.published, wrong.matched, wrong.missing, wrong.unknown),
        (0, 0, 0, 1)
    );
}

#[laravel::test(app = create)]
async fn a_run_against_a_list_refuses_a_list_that_is_wrong_and_writes_nothing(app: Application) {
    office(&app).await;
    let (subscription, ids) = three_events().await;
    let window = around();

    let bad = format!("event_id\n{}\nbukan-uuid\n{}\n12345\n", ids[0], ids[1]);
    let refused = against_as("sub-sari", subscription, window, bad.as_bytes()).await;
    assert_eq!(
        refused.unwrap_err(),
        ReconciliationRefusal::BadList(ListRefusal::Rows {
            total: 2,
            shown: vec![
                BadRow {
                    row: 3,
                    problem: Problem::NotUuid
                },
                BadRow {
                    row: 5,
                    problem: Problem::NotUuid
                },
            ],
        })
    );

    let mut long = String::from("event_id\n");
    for number in 0..=MAX_IDS {
        long.push_str(&uuid(number));
        long.push('\n');
    }
    let too_many = against_as("sub-sari", subscription, window, long.as_bytes()).await;
    assert_eq!(
        too_many.unwrap_err(),
        ReconciliationRefusal::BadList(ListRefusal::TooMany)
    );

    let empty = against_as("sub-sari", subscription, window, b"event_id\n").await;
    assert_eq!(empty.unwrap_err(), ReconciliationRefusal::BadList(ListRefusal::Empty));
    let nothing = against_as("sub-sari", subscription, window, b"").await;
    assert_eq!(nothing.unwrap_err(), ReconciliationRefusal::BadList(ListRefusal::Empty));

    let huge = vec![b'a'; 5 * 1024 * 1024 + 1];
    let too_large = against_as("sub-sari", subscription, window, &huge).await;
    assert_eq!(
        too_large.unwrap_err(),
        ReconciliationRefusal::BadList(ListRefusal::TooLarge)
    );

    let broken = against_as(
        "sub-sari",
        subscription,
        window,
        b"PK\x03\x04 isi yang bukan buku kerja",
    )
    .await;
    assert!(matches!(
        broken.unwrap_err(),
        ReconciliationRefusal::BadList(ListRefusal::Unreadable(_))
    ));

    assert!(stored_runs().await.is_empty());
    assert!(audits("integrations.reconciliation").await.is_empty());
}

#[laravel::test(app = create)]
async fn a_list_of_fifty_thousand_ids_is_taken(app: Application) {
    office(&app).await;
    let (subscription, ids) = three_events().await;
    let mut text = String::from("event_id\n");
    text.push_str(&ids[0]);
    text.push('\n');
    for number in 1..MAX_IDS {
        text.push_str(&uuid(number));
        text.push('\n');
    }

    let found = against(subscription, text.as_bytes()).await;

    assert_eq!(found.received, Some(50_000));
    assert_eq!((found.matched, found.missing, found.unknown), (1, 2, 49_999));
}

// Sending what is missing again.

#[laravel::test(app = create)]
async fn redelivery_by_event_id_creates_one_delivery_and_receiver_dedupes_by_event_id(app: Application) {
    office(&app).await;
    let fake = receiver();
    let (subscription, ids) = three_events().await;
    deliver().await;
    assert_eq!(fake.sent().len(), 3);
    // The receiver holds the first two.
    let found = against(subscription, &list_of(&[&ids[0], &ids[1]])).await;
    assert_eq!(found.missing_ids, vec![ids[2].clone()]);

    let sent = redeliver(found.id).await;

    assert_eq!(
        sent,
        Resent {
            created: 0,
            requeued: 1,
            waiting: 0,
            skipped: 0
        }
    );
    // One delivery for the subscription, due again with the same event id and its tries counted anew.
    let all = held(subscription).await;
    assert_eq!(all.len(), 3);
    let again = delivery_of(subscription, &ids[2]).await.unwrap();
    assert_eq!(
        (again.status.as_str(), again.attempts, again.resends),
        ("pending", 0, 1)
    );
    deliver().await;
    assert_eq!(fake.sent().len(), 4);
    assert_eq!(held(subscription).await.len(), 3);
    assert_eq!(delivery_of(subscription, &ids[2]).await.unwrap().status, "accepted");

    // What the receiver sees: the same event id twice, which it takes once.
    let keys: Vec<String> = fake
        .sent()
        .iter()
        .map(|request| request.header("idempotency-key").unwrap().to_owned())
        .collect();
    assert_eq!(keys.iter().filter(|key| **key == ids[2]).count(), 2);
    assert_eq!(keys.iter().collect::<BTreeSet<_>>().len(), 3);
    let bodies: Vec<Value> = fake
        .sent()
        .iter()
        .filter(|request| request.header("idempotency-key") == Some(ids[2].as_str()))
        .map(|request| serde_json::from_slice(request.body()).unwrap())
        .collect();
    assert_eq!(bodies[0], bodies[1]);
    assert_eq!(bodies[0]["event_id"], ids[2]);

    // The run lets it be sent again once: nothing more is made, nothing more is sent.
    assert_eq!(
        redeliver_as("sub-sari", found.id).await,
        Err(ReconciliationRefusal::AlreadyRedelivered)
    );
    deliver().await;
    assert_eq!(fake.sent().len(), 4);
    assert_eq!(delivery_of(subscription, &ids[2]).await.unwrap().resends, 1);
    let after = run_as("sub-sari", found.id).await.unwrap();
    assert_eq!(after.redelivered, 1);
    assert_eq!(after.redelivered_by.as_deref(), Some("sub-sari"));
    assert!(after.redelivered_at.is_some());
}

#[laravel::test(app = create)]
async fn redelivery_counts_what_became_of_each_event(app: Application) {
    office(&app).await;
    let fake = receiver();
    let subscription = register(URL_A, &["hrms.employee.*"]).await.id;
    for subject in ["E-001", "E-002", "E-003", "E-004", "E-005"] {
        publish(subject).await;
    }
    pass_on().await;
    deliver().await;
    assert_eq!(fake.sent().len(), 5);
    let ids = outbox_ids().await;
    // 0 was taken, 1 lost its delivery, 2 waits, 3 was set aside by a person, 4 failed.
    lose(subscription, &ids[1]).await;
    set_status(subscription, &ids[2], "pending").await;
    set_status(subscription, &ids[3], "discarded").await;
    set_status(subscription, &ids[4], "failed").await;
    let found = against(subscription, &list_of(&[UNKNOWN])).await;
    assert_eq!(found.missing, 5);

    let sent = redeliver(found.id).await;

    assert_eq!(
        sent,
        Resent {
            created: 1,
            requeued: 2,
            waiting: 1,
            skipped: 1
        }
    );
    let status = |id: &str| {
        let id = id.to_owned();
        async move {
            delivery_of(subscription, &id)
                .await
                .map(|row| (row.status, row.resends))
        }
    };
    assert_eq!(status(&ids[0]).await, Some(("pending".to_owned(), 1)));
    assert_eq!(status(&ids[1]).await, Some(("pending".to_owned(), 0)));
    assert_eq!(status(&ids[2]).await, Some(("pending".to_owned(), 0)));
    assert_eq!(status(&ids[3]).await, Some(("discarded".to_owned(), 0)));
    assert_eq!(status(&ids[4]).await, Some(("pending".to_owned(), 1)));
    assert_eq!(held(subscription).await.len(), 5);
    assert_eq!(run_as("sub-sari", found.id).await.unwrap().redelivered, 3);
    // What was made is what the outbox said then.
    let made = delivery_of(subscription, &ids[1]).await.unwrap();
    assert_eq!(serde_json::from_str::<Value>(&made.body).unwrap()["event_id"], ids[1]);
}

#[laravel::test(app = create)]
async fn redelivery_is_refused_for_an_internal_run_a_stranger_and_a_subscription_that_is_off(app: Application) {
    office(&app).await;
    let (subscription, ids) = three_events().await;
    let (from, to) = around();
    let internal = internal(from, to).await;
    assert_eq!(
        redeliver_as("sub-sari", internal.id).await,
        Err(ReconciliationRefusal::NotAListRun)
    );
    assert_eq!(
        redeliver_as("sub-sari", internal.id + 1000).await,
        Err(ReconciliationRefusal::UnknownRun)
    );

    let found = against(subscription, &list_of(&[&ids[0]])).await;
    switch(subscription, false).await.unwrap();
    assert_eq!(
        redeliver_as("sub-sari", found.id).await,
        Err(ReconciliationRefusal::Inactive)
    );
    // It was not used up by the refusal.
    assert_eq!(run_as("sub-sari", found.id).await.unwrap().redelivered_at, None);
    switch(subscription, true).await.unwrap();
    // Switching on moved what it receives to what happens from now: what it holds is still there.
    let sent = redeliver(found.id).await;
    assert_eq!(
        sent,
        Resent {
            created: 0,
            requeued: 0,
            waiting: 2,
            skipped: 0
        }
    );
}

// What is written down.

#[laravel::test(app = create)]
async fn run_records_counts_operator_window_and_subscription(app: Application) {
    office(&app).await;
    let (subscription, ids) = three_events().await;
    let (from, to) = around();
    let file = list_of(&[&ids[0], &ids[1], &ids[1], UNKNOWN]);

    let found = against(subscription, &file).await;

    let read = run_as("sub-sari", found.id).await.unwrap();
    assert_eq!(read, found);
    assert_eq!(read.operator_sub, "sub-sari");
    assert_eq!(read.window, Window { from, to });
    assert_eq!(read.subscription_id, Some(subscription));
    assert!(read.created_at >= at("2026-12-14T02:00:00Z") && read.created_at < to);
    let second = internal(from, to).await;
    let listed = runs_as("sub-sari").await.unwrap();
    assert_eq!(
        listed.iter().map(|run| run.id).collect::<Vec<_>>(),
        vec![second.id, found.id]
    );

    // Audited without a single id of an event and without anything of the file.
    let written = audits("integrations.reconciliation").await;
    assert_eq!(written.len(), 2);
    let entry = &written[0];
    assert_eq!(entry.action, "integrations.reconciliation_run");
    assert_eq!(entry.subject, Some(format!("reconciliation_run:{}", found.id)));
    assert_eq!(entry.actor_sub.as_deref(), Some("sub-sari"));
    let meta = entry.meta.0.clone();
    assert_eq!(
        meta.as_object().unwrap().keys().cloned().collect::<BTreeSet<_>>(),
        [
            "duplicates",
            "from",
            "kind",
            "matched",
            "missing",
            "published",
            "received",
            "subscription",
            "to",
            "unknown",
        ]
        .map(str::to_owned)
        .into()
    );
    assert_eq!(meta["kind"], "list");
    assert_eq!(meta["subscription"], subscription);
    assert_eq!(meta["published"], 3);
    assert_eq!(meta["received"], 4);
    assert_eq!(meta["matched"], 2);
    assert_eq!(meta["missing"], 1);
    assert_eq!(meta["unknown"], 1);
    assert_eq!(meta["duplicates"], 1);
    let text = meta.to_string();
    for id in ids.iter().map(String::as_str).chain([UNKNOWN]) {
        assert!(!text.contains(id), "{id} is in the trail");
    }
    assert_eq!(written[1].meta.0["kind"], "internal");
    assert_eq!(written[1].meta.0["orphans"], 0);
}

#[laravel::test(app = create)]
async fn sending_again_is_audited_with_counts_only(app: Application) {
    office(&app).await;
    let _fake = receiver();
    let (subscription, ids) = three_events().await;
    deliver().await;
    let found = against(subscription, &list_of(&[&ids[0]])).await;
    assert!(audits("integrations.reconciliation_redelivered").await.is_empty());

    redeliver(found.id).await;

    let written = audits("integrations.reconciliation_redelivered").await;
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].subject, Some(format!("reconciliation_run:{}", found.id)));
    assert_eq!(written[0].actor_sub.as_deref(), Some("sub-sari"));
    let meta = written[0].meta.0.clone();
    assert_eq!(
        (
            meta["created"].clone(),
            meta["requeued"].clone(),
            meta["waiting"].clone(),
            meta["skipped"].clone()
        ),
        (json!(0), json!(2), json!(0), json!(0))
    );
    assert_eq!(meta["subscription"], subscription);
    assert!(!meta.to_string().contains(&ids[1]));
    // The refusal that follows is not audited.
    let _ = redeliver_as("sub-sari", found.id).await;
    assert_eq!(audits("integrations.reconciliation_redelivered").await.len(), 1);
}

// Who may, and what is refused.

#[laravel::test(app = create)]
async fn needs_integrations_manage_else_refused(app: Application) {
    office(&app).await;
    let (subscription, ids) = three_events().await;
    lose(subscription, &ids[0]).await;
    let found = against(subscription, &list_of(&[&ids[1]])).await;
    let (from, to) = around();
    let before = stored_runs().await.len();

    assert_eq!(
        internal_as("sub-budi", from, to).await,
        Err(ReconciliationRefusal::NotAllowed)
    );
    assert_eq!(
        against_as("sub-budi", subscription, around(), &list_of(&[&ids[1]])).await,
        Err(ReconciliationRefusal::NotAllowed)
    );
    assert_eq!(
        redeliver_as("sub-budi", found.id).await,
        Err(ReconciliationRefusal::NotAllowed)
    );
    assert_eq!(runs_as("sub-budi").await, Err(ReconciliationRefusal::NotAllowed));
    assert_eq!(
        run_as("sub-budi", found.id).await,
        Err(ReconciliationRefusal::NotAllowed)
    );

    // Nothing was made, sent again, or written down.
    assert_eq!(stored_runs().await.len(), before);
    assert!(delivery_of(subscription, &ids[0]).await.is_none());
    assert_eq!(run_as("sub-sari", found.id).await.unwrap().redelivered_at, None);
    assert_eq!(audits("integrations.reconciliation").await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_subscription_that_is_unknown_or_off_and_a_window_that_is_wrong_are_refused(app: Application) {
    office(&app).await;
    let (subscription, ids) = three_events().await;
    let (from, to) = around();
    let file = list_of(&[&ids[0]]);

    assert_eq!(
        against_as("sub-sari", subscription + 1000, (from, to), &file).await,
        Err(ReconciliationRefusal::UnknownSubscription)
    );
    assert_eq!(
        against_as("sub-sari", subscription, (to, from), &file).await,
        Err(ReconciliationRefusal::BadWindow)
    );
    assert_eq!(
        against_as("sub-sari", subscription, (from, from), &file).await,
        Err(ReconciliationRefusal::BadWindow)
    );
    assert_eq!(
        internal_as("sub-sari", to, from).await,
        Err(ReconciliationRefusal::BadWindow)
    );
    assert_eq!(
        internal_as("sub-sari", from, from).await,
        Err(ReconciliationRefusal::BadWindow)
    );
    switch(subscription, false).await.unwrap();
    assert_eq!(
        against_as("sub-sari", subscription, (from, to), &file).await,
        Err(ReconciliationRefusal::Inactive)
    );
    assert_eq!(
        run_as("sub-sari", 424_242).await,
        Err(ReconciliationRefusal::UnknownRun)
    );

    assert!(stored_runs().await.is_empty());
}

#[laravel::test(app = create)]
async fn a_window_with_more_than_fifty_thousand_events_is_refused(app: Application) {
    office(&app).await;
    let subscription = register(URL_A, &["hrms.employee.*"]).await.id;
    here(async |tenant| {
        let (tenant_id, public_id) = (tenant.id, tenant.sso_tenant_id.clone());
        laravel::db::query!(
            "INSERT INTO outbox_events (event_id, tenant_id, tenant_public_id, name, subject, payload, occurred_at, fanned_out_at) \
             SELECT gen_random_uuid()::text, {tenant_id}, {public_id}, 'hrms.employee.created.v1', 'x', \
             jsonb_build_object('a', 1), now(), now() FROM generate_series(1, 50001)"
        )
        .statement()
        .await
        .unwrap();
    })
    .await;
    let wide = (at("2020-01-01T00:00:00Z"), at("2040-01-01T00:00:00Z"));

    assert_eq!(
        against_as("sub-sari", subscription, wide, &list_of(&[UNKNOWN])).await,
        Err(ReconciliationRefusal::WindowTooLarge)
    );
    // An internal run may not begin before deliveries are kept; from a month back it is the size that refuses.
    let kept = (laravel::now().timestamp() - (30 * 24).hours(), wide.1);
    assert_eq!(
        internal_as("sub-sari", kept.0, kept.1).await,
        Err(ReconciliationRefusal::WindowTooLarge)
    );
    assert!(stored_runs().await.is_empty());
    assert!(held(subscription).await.is_empty());
}

/// Rows of another organisation in this database, and what another organisation holds, are nobody's
/// business, and an id of theirs shows nothing of them.
#[laravel::test(app = create)]
async fn isolation(app: Application) {
    office(&app).await;
    let (subscription, ids) = three_events().await;
    let (from, to) = around();
    let foreign = "44444444-4444-4444-8444-444444444444";
    here(async |tenant| {
        let other = tenant.id + 1000;
        // An event of another organisation that this subscriber's patterns would ask for, a delivery
        // of its own that is not ours, and a run of its own.
        laravel::db::query!(
            "INSERT INTO outbox_events (event_id, tenant_id, tenant_public_id, name, subject, payload, occurred_at, fanned_out_at) \
             VALUES ({foreign}, {other}, 'lain', 'hrms.employee.created.v1', 'x', jsonb_build_object('a', 1), '2026-12-14 02:00:00', now())"
        )
        .statement()
        .await
        .unwrap();
        insert!(ReconciliationRunRow {
            tenant_id: other,
            kind: "list".to_owned(),
            subscription_id: None,
            window_from: from,
            window_to: to,
            operator_sub: "lain".to_owned(),
            published: 9,
            received: None,
            matched: 0,
            missing: 0,
            unknown: 0,
            duplicates: 0,
            orphans: 0,
            recreated: 0,
            missing_ids: Json(vec![]),
            unknown_ids: Json(vec![]),
            redelivered: 0,
        })
        .await
        .unwrap();
    })
    .await;

    // Its event is not ours to owe a subscriber, and listing it is listing an id HRMS does not know.
    let found = against(subscription, &list_of(&[&ids[0], foreign])).await;
    assert_eq!((found.published, found.matched, found.unknown), (3, 1, 1));
    assert_eq!(found.unknown_ids, vec![foreign.to_owned()]);
    let internal = internal(from, to).await;
    assert_eq!((internal.published, internal.orphans), (3, 0));
    assert_eq!(held(subscription).await.len(), 3);

    // Its run is not in our list and cannot be opened or sent again.
    let theirs = here(async |tenant| {
        ReconciliationRunRow::query()
            .filter(ReconciliationRunRow::tenant_id.eq(tenant.id + 1000))
            .first()
            .await
            .unwrap()
            .unwrap()
            .id
    })
    .await;
    assert!(runs_as("sub-sari").await.unwrap().iter().all(|run| run.id != theirs));
    assert_eq!(run_as("sub-sari", theirs).await, Err(ReconciliationRefusal::UnknownRun));
    assert_eq!(
        redeliver_as("sub-sari", theirs).await,
        Err(ReconciliationRefusal::UnknownRun)
    );

    // Nothing of this organisation shows in another's database.
    let elsewhere = in_tenant("sentosa", async || {
        let tenant = Tenant::first_or_create(
            Tenant::sso_tenant_id.eq(tenant_id("sentosa")),
            insert!(Tenant {
                name: "sentosa".to_owned(),
                ..
            }),
        )
        .await
        .unwrap();
        let scope = TenantScope::of(&tenant);
        let ports = reconciliation_ports();
        let runs = ports.runs().recent(scope, 10).await.unwrap();
        let events = events::published_between(scope, at("2020-01-01T00:00:00Z"), at("2040-01-01T00:00:00Z"), 10)
            .await
            .unwrap()
            .len();

        (runs.len(), events)
    })
    .await;
    assert_eq!(elsewhere, (0, 0));
}

#[laravel::test(app = create)]
async fn an_internal_run_does_not_look_back_further_than_deliveries_are_kept(app: Application) {
    use crate::domains::integrations::RECONCILIATION_REACH_DAYS;

    office(&app).await;
    register(URL_A, &["hrms.employee.*"]).await;
    publish("E-001").await;
    pass_on().await;
    let now = laravel::now().timestamp();
    let ahead = now + 1.hours();

    // As far back as the reach, to the second, is taken; a second further is not.
    let reach = now - (RECONCILIATION_REACH_DAYS * 24).hours();
    assert!(internal_as("sub-sari", reach, ahead).await.is_ok());
    let before = stored_runs().await.len();
    assert_eq!(
        internal_as("sub-sari", reach - 1.seconds(), ahead).await,
        Err(ReconciliationRefusal::BeyondRetention)
    );
    // It writes nothing, makes no delivery, and says so in a fixed sentence.
    assert_eq!(stored_runs().await.len(), before);
    let said = crate::domains::integrations::delivery::http::responses::reconciliation_message(
        &ReconciliationRefusal::BeyondRetention,
    );
    assert!(said.contains("89 hari") && !said.contains("E-001"), "{said}");
}
