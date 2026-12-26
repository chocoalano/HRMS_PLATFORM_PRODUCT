//! What support keeps about a trouble with a connection: opened, taken up, mitigated, resolved, and
//! written down; a clock that shows nothing until a target is agreed; and one incident, not many,
//! when the queue of failed items grows.

use laravel::model::{create as insert, update};
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::Value;

use super::subscription_tests::{URL_A, audits, office, person, register, variables};
use crate::domains::integrations::application::ports::{IncidentPorts, WebhookPorts};
use crate::domains::integrations::application::services::manage_incidents::Watch;
use crate::domains::integrations::domain::incident::{
    Incident, IncidentKind, IncidentStatus, NewIncident, Reference, ReferenceKind, Severity, Targets, Tracked, clock,
    dead_letter_title, dead_letters_over_threshold, text_within,
};
use crate::domains::integrations::domain::repositories::{IncidentRepository, WebhookRepository};
use crate::domains::integrations::domain::webhook_delivery::NewWebhook;
use crate::domains::integrations::infrastructure::records::{
    SupportIncidentRow, SupportSlaTargetRow, WebhookDeliveryRow,
};
use crate::domains::integrations::{
    IncidentDraft, IncidentRefusal, incident_ports, manage_incidents, webhook_ports_with,
};
use crate::shared::notifications::InAppNotification;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::tenant;
use crate::testing::fixtures::{create, in_tenant};

type Moved = Result<Incident, IncidentRefusal>;

fn now() -> Timestamp {
    laravel::now().timestamp()
}

async fn here<T>(work: impl AsyncFnOnce(Tenant) -> T) -> T {
    in_tenant("maju-jaya", async || work(tenant().await).await).await
}

fn draft(severity: Severity, title: &str) -> IncidentDraft {
    IncidentDraft {
        severity,
        title: title.to_owned(),
        reference: None,
    }
}

async fn open_as(sub: &str, draft: IncidentDraft) -> Moved {
    in_tenant("maju-jaya", async || {
        let (tenant, actor) = (tenant().await, person(sub).await);
        manage_incidents::open(&incident_ports(), &tenant, &actor, draft)
            .await
            .unwrap()
    })
    .await
}

async fn open(severity: Severity, title: &str) -> Incident {
    open_as("sub-sari", draft(severity, title)).await.expect("opened")
}

async fn acknowledge_as(sub: &str, id: u64) -> Moved {
    in_tenant("maju-jaya", async || {
        let (tenant, actor) = (tenant().await, person(sub).await);
        manage_incidents::acknowledge(&incident_ports(), &tenant, &actor, id)
            .await
            .unwrap()
    })
    .await
}

async fn mitigate_as(sub: &str, id: u64, note: &str) -> Moved {
    in_tenant("maju-jaya", async || {
        let (tenant, actor) = (tenant().await, person(sub).await);
        manage_incidents::mitigate(&incident_ports(), &tenant, &actor, id, note)
            .await
            .unwrap()
    })
    .await
}

async fn resolve_as(sub: &str, id: u64, note: &str) -> Moved {
    in_tenant("maju-jaya", async || {
        let (tenant, actor) = (tenant().await, person(sub).await);
        manage_incidents::resolve(&incident_ports(), &tenant, &actor, id, note)
            .await
            .unwrap()
    })
    .await
}

async fn show(id: u64) -> Result<Tracked, IncidentRefusal> {
    in_tenant("maju-jaya", async || {
        let (tenant, actor) = (tenant().await, person("sub-sari").await);
        manage_incidents::show(&incident_ports(), &tenant, &actor, id)
            .await
            .unwrap()
    })
    .await
}

async fn listed(sub: &str) -> Result<Vec<Tracked>, IncidentRefusal> {
    in_tenant("maju-jaya", async || {
        let (tenant, actor) = (tenant().await, person(sub).await);
        manage_incidents::list(&incident_ports(), &tenant, &actor)
            .await
            .unwrap()
    })
    .await
}

async fn agree(
    sub: &str,
    severity: Severity,
    respond: Option<u32>,
    restore: Option<u32>,
) -> Result<Targets, IncidentRefusal> {
    in_tenant("maju-jaya", async || {
        let (tenant, actor) = (tenant().await, person(sub).await);
        let targets = Targets {
            respond_minutes: respond,
            restore_minutes: restore,
        };
        manage_incidents::set_targets(&incident_ports(), &tenant, &actor, severity, targets)
            .await
            .unwrap()
    })
    .await
}

async fn watch() -> Watch {
    here(async |tenant| manage_incidents::watch(&incident_ports(), &tenant).await.unwrap()).await
}

/// Who was told under the key, and whether each has read it.
async fn bells(key: &str) -> Vec<(String, bool)> {
    let key = key.to_owned();
    here(async |tenant| {
        let mut told: Vec<(String, bool)> = InAppNotification::query()
            .filter(InAppNotification::tenant_id.eq(tenant.id) & InAppNotification::key.eq(key))
            .get()
            .await
            .unwrap()
            .into_iter()
            .map(|notice| (notice.user_sub, notice.read_at.is_some()))
            .collect();
        told.sort();

        told
    })
    .await
}

/// `count` deliveries that failed for good, of one subscription.
async fn fail_webhooks(subscription: u64, count: usize, tag: &str) {
    here(async |tenant| {
        let scope = TenantScope::of(&tenant);
        let ports = webhook_ports_with(false, variables());
        for n in 0..count {
            let new = NewWebhook {
                subscription_id: subscription,
                event_id: format!("{tag}-{n}"),
                event_name: "hrms.employee.created.v1".to_owned(),
                body: "{}".to_owned(),
                correlation_id: None,
            };
            assert!(ports.webhooks().add(scope, &new).await.unwrap());
        }
        update!(WebhookDeliveryRow::query().filter(WebhookDeliveryRow::event_id.starts_with(format!("{tag}-"))) {
            status: "failed".to_owned(),
            attempts: 6,
            failed_at: Some(now()),
            last_error: Some("Penerima menjawab HTTP 500".to_owned()),
        })
        .await
        .unwrap();
    })
    .await
}

fn meta_keys(meta: &Value) -> Vec<String> {
    let mut keys: Vec<String> = meta
        .as_object()
        .map(|object| object.keys().cloned().collect())
        .unwrap_or_default();
    keys.sort();

    keys
}

// The clock, without a database.

fn incident_at(opened_at: Timestamp, responded_at: Option<Timestamp>, resolved_at: Option<Timestamp>) -> Incident {
    Incident {
        id: 1,
        kind: IncidentKind::Manual,
        severity: Severity::S2,
        title: "Webhook mati".to_owned(),
        reference: None,
        status: IncidentStatus::Open,
        opened_by_sub: Some("sub-sari".to_owned()),
        opened_at,
        responded_at,
        responded_by_sub: None,
        mitigated_at: None,
        mitigation: None,
        resolved_at,
        resolved_by_sub: None,
        resolution: None,
    }
}

#[test]
fn the_clock_runs_only_for_the_targets_that_are_set() {
    let opened = "2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap();
    let incident = incident_at(opened, None, None);
    let later = opened + 5.hours();

    let none = clock(&incident, &Targets::default(), later);
    assert!(none.respond.is_none() && none.restore.is_none());

    let respond_only = clock(
        &incident,
        &Targets {
            respond_minutes: Some(30),
            restore_minutes: None,
        },
        later,
    );
    assert!(respond_only.respond.is_some() && respond_only.restore.is_none());

    let restore_only = clock(
        &incident,
        &Targets {
            respond_minutes: None,
            restore_minutes: Some(120),
        },
        later,
    );
    assert!(restore_only.respond.is_none() && restore_only.restore.is_some());
}

#[test]
fn the_clock_is_overrun_after_the_target_and_not_at_it() {
    let opened = "2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap();
    let targets = Targets {
        respond_minutes: Some(30),
        restore_minutes: Some(120),
    };
    let open = incident_at(opened, None, None);

    let at_the_time = clock(&open, &targets, opened + 30.minutes());
    let respond = at_the_time.respond.expect("a clock");
    assert_eq!((respond.target_minutes, respond.due_at), (30, opened + 30.minutes()));
    assert!(!respond.breached && !respond.overrun());
    let just_after = clock(&open, &targets, opened + 30.minutes() + 1.seconds());
    assert!(just_after.respond.expect("a clock").overrun());
    assert!(!just_after.restore.expect("a clock").breached);
    assert!(
        clock(&open, &targets, opened + 120.minutes() + 1.seconds())
            .restore
            .expect("a clock")
            .overrun()
    );
    assert!(
        !clock(&open, &targets, opened + 120.minutes())
            .restore
            .expect("a clock")
            .breached
    );

    // Answered in time, or late: late is a breach that nobody need be told of any more.
    let on_time = clock(
        &incident_at(opened, Some(opened + 30.minutes()), None),
        &targets,
        opened + 5.hours(),
    );
    let answered = on_time.respond.expect("a clock");
    assert!(!answered.breached && answered.done_at == Some(opened + 30.minutes()) && !answered.overrun());
    let late = clock(
        &incident_at(opened, Some(opened + 31.minutes()), None),
        &targets,
        opened + 5.hours(),
    );
    let answered = late.respond.expect("a clock");
    assert!(answered.breached && !answered.overrun());

    let restored_late = clock(
        &incident_at(opened, Some(opened), Some(opened + 121.minutes())),
        &targets,
        opened + 9.hours(),
    );
    let restored = restored_late.restore.expect("a clock");
    assert!(restored.breached && !restored.overrun());
    let restored_in_time = clock(
        &incident_at(opened, Some(opened), Some(opened + 120.minutes())),
        &targets,
        opened + 9.hours(),
    );
    assert!(!restored_in_time.restore.expect("a clock").breached);
}

#[test]
fn titles_and_notes_are_trimmed_and_bounded() {
    assert_eq!(text_within("  Webhook mati  ", 200), Some("Webhook mati".to_owned()));
    assert_eq!(text_within("", 200), None);
    assert_eq!(text_within("   ", 200), None);
    assert_eq!(text_within(&"a".repeat(200), 200), Some("a".repeat(200)));
    assert_eq!(text_within(&"a".repeat(201), 200), None);
    // Characters, not bytes.
    assert_eq!(text_within(&"é".repeat(200), 200), Some("é".repeat(200)));
}

#[test]
fn the_queue_opens_an_incident_at_ten_items_not_nine() {
    assert!(!dead_letters_over_threshold(0));
    assert!(!dead_letters_over_threshold(9));
    assert!(dead_letters_over_threshold(10));
    assert!(dead_letters_over_threshold(11));
    assert!(dead_letter_title(12).contains("12"));
}

#[test]
fn severities_and_states_are_what_they_are_called() {
    for severity in Severity::ALL {
        assert_eq!(Severity::parse(severity.as_str()), Some(severity));
    }
    assert_eq!(Severity::parse("S5"), None);
    assert_eq!(Severity::parse("s1"), None);
    for status in [
        IncidentStatus::Open,
        IncidentStatus::Acknowledged,
        IncidentStatus::Mitigated,
        IncidentStatus::Resolved,
    ] {
        assert_eq!(IncidentStatus::parse(status.as_str()), Some(status));
    }
    assert_eq!(IncidentStatus::parse("closed"), None);
    for kind in [
        ReferenceKind::Delivery,
        ReferenceKind::Event,
        ReferenceKind::Run,
        ReferenceKind::Subscription,
    ] {
        assert_eq!(ReferenceKind::parse(kind.as_str()), Some(kind));
    }
}

// The life of an incident.

#[laravel::test(app = create)]
async fn incident_lifecycle_and_audit(app: Application) {
    office(&app).await;
    let reference = Some(Reference {
        kind: ReferenceKind::Subscription,
        id: " 42 ".to_owned(),
    });

    let opened = open_as(
        "sub-sari",
        IncidentDraft {
            severity: Severity::S2,
            title: "  Gudang data tidak menerima  ".to_owned(),
            reference,
        },
    )
    .await
    .expect("opened");

    assert_eq!(opened.status, IncidentStatus::Open);
    assert_eq!((opened.kind, opened.severity), (IncidentKind::Manual, Severity::S2));
    assert_eq!(opened.title, "Gudang data tidak menerima");
    assert_eq!(opened.opened_by_sub.as_deref(), Some("sub-sari"));
    assert_eq!(opened.opened_at, now());
    assert_eq!(
        opened.reference,
        Some(Reference {
            kind: ReferenceKind::Subscription,
            id: "42".to_owned()
        })
    );
    assert!(opened.responded_at.is_none() && opened.resolved_at.is_none());

    app.travel(10.minutes());
    let taken = acknowledge_as("sub-sari", opened.id).await.expect("taken up");
    assert_eq!(taken.status, IncidentStatus::Acknowledged);
    assert_eq!(taken.responded_at, Some(now()));
    assert_eq!(taken.responded_by_sub.as_deref(), Some("sub-sari"));

    app.travel(20.minutes());
    let held = mitigate_as("sub-sari", opened.id, "  Penerima dialihkan ke alamat cadangan  ")
        .await
        .expect("held back");
    assert_eq!(held.status, IncidentStatus::Mitigated);
    assert_eq!(held.mitigated_at, Some(now()));
    assert_eq!(
        held.mitigation.as_deref(),
        Some("Penerima dialihkan ke alamat cadangan")
    );
    // The response stays what it was.
    assert_eq!(held.responded_at, taken.responded_at);

    app.travel(30.minutes());
    let done = resolve_as("sub-sari", opened.id, "Penerima pulih")
        .await
        .expect("resolved");
    assert_eq!(done.status, IncidentStatus::Resolved);
    assert_eq!(done.resolved_at, Some(now()));
    assert_eq!(done.resolved_by_sub.as_deref(), Some("sub-sari"));
    assert_eq!(done.resolution.as_deref(), Some("Penerima pulih"));
    assert_eq!(done.responded_at, taken.responded_at);

    // It is in the trail, step by step, without what a person wrote.
    let trail = audits("integrations.incident_").await;
    let actions: Vec<&str> = trail.iter().map(|row| row.action.as_str()).collect();
    assert_eq!(
        actions,
        vec![
            "integrations.incident_opened",
            "integrations.incident_acknowledged",
            "integrations.incident_mitigated",
            "integrations.incident_resolved",
        ]
    );
    let subject = format!("support_incident:{}", opened.id);
    assert!(trail.iter().all(|row| row.subject.as_deref() == Some(subject.as_str())));
    assert!(trail.iter().all(|row| row.actor_sub.as_deref() == Some("sub-sari")));
    assert_eq!(meta_keys(&trail[0].meta.0), vec!["automatic", "kind", "severity"]);
    assert_eq!(trail[0].meta.0["automatic"], false);
    assert_eq!(trail[0].meta.0["kind"], "manual");
    assert_eq!(trail[0].meta.0["severity"], "S2");
    for later in &trail[1..] {
        assert_eq!(meta_keys(&later.meta.0), vec!["severity"]);
    }
    let written = serde_json::to_string(&trail.iter().map(|row| &row.meta.0).collect::<Vec<_>>()).unwrap();
    for secret in ["Gudang", "alamat cadangan", "pulih"] {
        assert!(!written.contains(secret), "{secret} is in the trail: {written}");
    }
}

#[laravel::test(app = create)]
async fn an_incident_can_be_taken_up_late_or_closed_without_it(app: Application) {
    office(&app).await;

    // Held back at once: that is its response too.
    let first = open(Severity::S3, "Satu").await;
    app.travel(5.minutes());
    let held = mitigate_as("sub-sari", first.id, "Dialihkan").await.expect("held back");
    assert_eq!(
        (held.status, held.responded_at),
        (IncidentStatus::Mitigated, Some(now()))
    );
    assert_eq!(held.responded_by_sub.as_deref(), Some("sub-sari"));

    // Closed at once: so is that.
    let second = open(Severity::S4, "Dua").await;
    app.travel(5.minutes());
    let done = resolve_as("sub-sari", second.id, "Salah lihat")
        .await
        .expect("resolved");
    assert_eq!(
        (done.status, done.responded_at, done.resolved_at),
        (IncidentStatus::Resolved, Some(now()), Some(now()))
    );

    // Taken up, and closed without holding it back.
    let third = open(Severity::S1, "Tiga").await;
    acknowledge_as("sub-sari", third.id).await.expect("taken up");
    assert_eq!(
        resolve_as("sub-sari", third.id, "Pulih sendiri").await.unwrap().status,
        IncidentStatus::Resolved
    );
}

#[laravel::test(app = create)]
async fn an_incident_moves_on_only_from_where_it_may(app: Application) {
    office(&app).await;
    let id = open(Severity::S2, "Satu").await.id;

    assert_eq!(
        acknowledge_as("sub-sari", id).await.unwrap().status,
        IncidentStatus::Acknowledged
    );
    // Taken up already.
    assert_eq!(acknowledge_as("sub-sari", id).await, Err(IncidentRefusal::WrongState));
    mitigate_as("sub-sari", id, "Dialihkan").await.expect("held back");
    // Held back already, and not open any more.
    assert_eq!(
        mitigate_as("sub-sari", id, "Lagi").await,
        Err(IncidentRefusal::WrongState)
    );
    assert_eq!(acknowledge_as("sub-sari", id).await, Err(IncidentRefusal::WrongState));
    resolve_as("sub-sari", id, "Selesai").await.expect("resolved");
    // Nothing moves a resolved incident.
    for refused in [
        acknowledge_as("sub-sari", id).await,
        mitigate_as("sub-sari", id, "Lagi").await,
        resolve_as("sub-sari", id, "Lagi").await,
    ] {
        assert_eq!(refused, Err(IncidentRefusal::WrongState));
    }
    // What was refused wrote nothing more.
    assert_eq!(audits("integrations.incident_").await.len(), 4);
    assert_eq!(show(id).await.unwrap().incident.status, IncidentStatus::Resolved);
}

#[laravel::test(app = create)]
async fn only_the_first_of_two_who_take_it_up_at_once_does(app: Application) {
    office(&app).await;
    let id = open(Severity::S2, "Satu").await.id;

    let (first, second) = here(async |tenant| {
        let ports = incident_ports();
        let scope = TenantScope::of(&tenant);
        let one = ports
            .incidents()
            .acknowledge(scope, id, "sub-sari", now())
            .await
            .unwrap();
        let two = ports
            .incidents()
            .acknowledge(scope, id, "sub-budi", now())
            .await
            .unwrap();

        (one, two)
    })
    .await;

    assert!((first, second) == (true, false));
    assert_eq!(
        show(id).await.unwrap().incident.responded_by_sub.as_deref(),
        Some("sub-sari")
    );
}

#[laravel::test(app = create)]
async fn what_is_asked_wrongly_is_refused(app: Application) {
    office(&app).await;
    let id = open(Severity::S2, "Satu").await.id;

    for title in ["", "   ", &"a".repeat(201)] {
        assert_eq!(
            open_as("sub-sari", draft(Severity::S2, title)).await,
            Err(IncidentRefusal::BadTitle)
        );
    }
    assert!(open_as("sub-sari", draft(Severity::S2, &"a".repeat(200))).await.is_ok());
    for reference in [
        Reference {
            kind: ReferenceKind::Run,
            id: String::new(),
        },
        Reference {
            kind: ReferenceKind::Run,
            id: "x".repeat(65),
        },
    ] {
        let asked = IncidentDraft {
            severity: Severity::S2,
            title: "Satu".to_owned(),
            reference: Some(reference),
        };
        assert_eq!(open_as("sub-sari", asked).await, Err(IncidentRefusal::BadReference));
    }
    let longest = IncidentDraft {
        severity: Severity::S2,
        title: "Satu".to_owned(),
        reference: Some(Reference {
            kind: ReferenceKind::Event,
            id: "x".repeat(64),
        }),
    };
    assert!(open_as("sub-sari", longest).await.is_ok());
    for note in ["", "  ", &"a".repeat(501)] {
        assert_eq!(mitigate_as("sub-sari", id, note).await, Err(IncidentRefusal::BadNote));
        assert_eq!(resolve_as("sub-sari", id, note).await, Err(IncidentRefusal::BadNote));
    }
    assert_eq!(
        mitigate_as("sub-sari", 9999, "Ya").await,
        Err(IncidentRefusal::UnknownIncident)
    );
    assert_eq!(
        acknowledge_as("sub-sari", 9999).await,
        Err(IncidentRefusal::UnknownIncident)
    );
    assert_eq!(show(9999).await.unwrap_err(), IncidentRefusal::UnknownIncident);
    // What was refused changed nothing: the incident is as it was opened.
    assert_eq!(show(id).await.unwrap().incident.status, IncidentStatus::Open);
    assert!(mitigate_as("sub-sari", id, &"a".repeat(500)).await.is_ok());
}

#[laravel::test(app = create)]
async fn only_a_person_who_manages_integrations_may_do_any_of_it(app: Application) {
    office(&app).await;
    let id = open(Severity::S2, "Satu").await.id;

    assert_eq!(
        open_as("sub-budi", draft(Severity::S2, "Dua")).await,
        Err(IncidentRefusal::NotAllowed)
    );
    assert_eq!(acknowledge_as("sub-budi", id).await, Err(IncidentRefusal::NotAllowed));
    assert_eq!(
        mitigate_as("sub-budi", id, "Ya").await,
        Err(IncidentRefusal::NotAllowed)
    );
    assert_eq!(resolve_as("sub-budi", id, "Ya").await, Err(IncidentRefusal::NotAllowed));
    assert_eq!(listed("sub-budi").await.unwrap_err(), IncidentRefusal::NotAllowed);
    assert_eq!(
        agree("sub-budi", Severity::S2, Some(30), None).await,
        Err(IncidentRefusal::NotAllowed)
    );
    assert_eq!(show(id).await.unwrap().incident.status, IncidentStatus::Open);
    assert_eq!(audits("integrations.").await.len(), 1);
}

#[laravel::test(app = create)]
async fn incidents_are_listed_newest_first_with_their_clock(app: Application) {
    office(&app).await;
    let first = open(Severity::S1, "Satu").await;
    app.travel(1.minutes());
    let second = open(Severity::S2, "Dua").await;
    agree("sub-sari", Severity::S2, Some(30), Some(60))
        .await
        .expect("agreed");

    let all = listed("sub-sari").await.unwrap();

    assert_eq!(
        all.iter().map(|tracked| tracked.incident.id).collect::<Vec<_>>(),
        vec![second.id, first.id]
    );
    // Targets are of a severity: the one of S2 has a clock and the one of S1 has none.
    assert!(all[0].clock.respond.is_some() && all[0].clock.restore.is_some());
    assert!(all[1].clock.respond.is_none() && all[1].clock.restore.is_none());
}

// The service level.

#[laravel::test(app = create)]
async fn sla_clock_hidden_until_targets_are_set_and_breach_raises_a_bell(app: Application) {
    office(&app).await;
    let incident = open(Severity::S2, "Gudang data tidak menerima").await;

    // Nothing was agreed: no clock, and nothing to overrun however long it waits.
    app.travel(48.hours());
    let shown = show(incident.id).await.unwrap();
    assert!(shown.clock.respond.is_none() && shown.clock.restore.is_none());
    assert_eq!(watch().await, Watch::default());
    assert!(bells(&format!("incident:{}:respond", incident.id)).await.is_empty());

    // Agreed for a severity, and the clock is of that severity alone.
    let agreed = agree("sub-sari", Severity::S2, Some(30), Some(120))
        .await
        .expect("agreed");
    assert_eq!((agreed.respond_minutes, agreed.restore_minutes), (Some(30), Some(120)));
    let other = open(Severity::S3, "Lain").await;
    assert!(show(other.id).await.unwrap().clock.respond.is_none());

    // A new incident, with the clock from its opening.
    let fresh = open(Severity::S2, "Baru").await;
    let respond_key = format!("incident:{}:respond", fresh.id);
    let restore_key = format!("incident:{}:restore", fresh.id);
    app.travel(30.minutes());
    let at_the_target = show(fresh.id).await.unwrap().clock;
    assert_eq!(at_the_target.respond.map(|phase| phase.target_minutes), Some(30));
    assert!(!at_the_target.respond.unwrap().breached);
    // Exactly at the target is not past it: no bell for this one yet (the first is long overdue).
    watch().await;
    assert!(bells(&respond_key).await.is_empty());

    app.travel(1.minutes());
    assert!(show(fresh.id).await.unwrap().clock.respond.unwrap().overrun());
    let rung = watch().await;
    // The first overran both its response and its restoring, this one its response; the other
    // severity has no target.
    assert_eq!(rung.overrun, 3);
    // Told: the one who manages integrations, and nobody else.
    assert_eq!(bells(&respond_key).await, vec![("sub-sari".to_owned(), false)]);
    assert!(bells(&format!("incident:{}:respond", other.id)).await.is_empty());
    assert!(bells(&restore_key).await.is_empty());
    // Again and again, and still told once.
    watch().await;
    watch().await;
    assert_eq!(bells(&respond_key).await.len(), 1);

    // The restore clock runs out as well, while it is being worked on.
    acknowledge_as("sub-sari", fresh.id).await.expect("taken up");
    assert_eq!(bells(&respond_key).await, vec![("sub-sari".to_owned(), true)]);
    app.travel(89.minutes());
    watch().await;
    assert!(bells(&restore_key).await.is_empty());
    app.travel(1.minutes());
    watch().await;
    assert_eq!(bells(&restore_key).await, vec![("sub-sari".to_owned(), false)]);

    // Resolved, it is not watched any more, and what was told of it is dealt with.
    resolve_as("sub-sari", fresh.id, "Pulih").await.expect("resolved");
    assert_eq!(bells(&restore_key).await, vec![("sub-sari".to_owned(), true)]);
    let after = show(fresh.id).await.unwrap().clock;
    assert!(after.restore.unwrap().breached && !after.restore.unwrap().overrun());
    let before = bells(&restore_key).await;
    watch().await;
    assert_eq!(bells(&restore_key).await, before);
}

#[laravel::test(app = create)]
async fn targets_are_agreed_per_severity_and_can_be_taken_back(app: Application) {
    office(&app).await;

    assert_eq!(
        agree("sub-sari", Severity::S1, Some(0), None).await,
        Err(IncidentRefusal::BadTarget)
    );
    assert_eq!(
        agree("sub-sari", Severity::S1, None, Some(0)).await,
        Err(IncidentRefusal::BadTarget)
    );
    assert_eq!(
        agree("sub-sari", Severity::S1, Some(525_601), None).await,
        Err(IncidentRefusal::BadTarget)
    );
    assert_eq!(
        agree("sub-sari", Severity::S1, None, Some(525_601)).await,
        Err(IncidentRefusal::BadTarget)
    );
    assert!(audits("integrations.sla_targets_set").await.is_empty());
    assert!(agree("sub-sari", Severity::S1, Some(1), Some(525_600)).await.is_ok());

    // Saved again, it is the same row; left out, it is no target.
    agree("sub-sari", Severity::S1, Some(15), None).await.expect("agreed");
    let rows = here(async |tenant| {
        SupportSlaTargetRow::query()
            .filter(SupportSlaTargetRow::tenant_id.eq(tenant.id))
            .get()
            .await
            .unwrap()
    })
    .await;
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].respond_minutes, rows[0].restore_minutes), (Some(15), None));
    let incident = open(Severity::S1, "Satu").await;
    let clock = show(incident.id).await.unwrap().clock;
    assert!(clock.respond.is_some() && clock.restore.is_none());

    // Taken back altogether.
    agree("sub-sari", Severity::S1, None, None).await.expect("agreed");
    let clock = show(incident.id).await.unwrap().clock;
    assert!(clock.respond.is_none() && clock.restore.is_none());

    let trail = audits("integrations.sla_targets_set").await;
    assert_eq!(trail.len(), 3);
    assert_eq!(trail[1].subject.as_deref(), Some("support_sla:S1"));
    assert_eq!(
        meta_keys(&trail[1].meta.0),
        vec!["respond_minutes", "restore_minutes", "severity"]
    );
    assert_eq!(trail[1].meta.0["respond_minutes"], 15);
    assert_eq!(trail[1].meta.0["restore_minutes"], Value::Null);
}

// The queue of failed items.

#[laravel::test(app = create)]
async fn dlq_growth_opens_one_incident_not_many(app: Application) {
    office(&app).await;
    let subscription = register(URL_A, &["hrms.employee.*"]).await.id;

    // Nine is not enough.
    fail_webhooks(subscription, 9, "a").await;
    assert_eq!(watch().await, Watch::default());
    assert!(listed("sub-sari").await.unwrap().is_empty());

    // The tenth opens one, and the system is who opened it.
    fail_webhooks(subscription, 1, "b").await;
    let first = watch().await;
    let id = first.opened.expect("an incident");
    let made = show(id).await.unwrap().incident;
    assert_eq!(
        (made.kind, made.severity, made.status),
        (IncidentKind::DeadLetters, Severity::S3, IncidentStatus::Open)
    );
    assert_eq!(made.opened_by_sub, None);
    assert_eq!(made.title, dead_letter_title(10));
    assert_eq!(made.opened_at, now());

    // The queue goes on growing, and watch after watch there is the one.
    fail_webhooks(subscription, 5, "c").await;
    for _ in 0..3 {
        assert_eq!(watch().await.opened, None);
    }
    assert_eq!(listed("sub-sari").await.unwrap().len(), 1);
    // Taken up and held back, it still stands for the queue.
    acknowledge_as("sub-sari", id).await.expect("taken up");
    mitigate_as("sub-sari", id, "Dialihkan").await.expect("held back");
    assert_eq!(watch().await.opened, None);
    assert_eq!(listed("sub-sari").await.unwrap().len(), 1);

    let trail = audits("integrations.incident_opened").await;
    assert_eq!(trail.len(), 1);
    assert_eq!(trail[0].actor_sub, None);
    assert_eq!(trail[0].meta.0["automatic"], true);
    assert_eq!(trail[0].meta.0["kind"], "dead_letters");

    // Resolved, the next wave of the queue is a new incident.
    resolve_as("sub-sari", id, "Penerima pulih").await.expect("resolved");
    let again = watch().await.opened.expect("a new incident");
    assert_ne!(again, id);
    assert_eq!(watch().await.opened, None);
    assert_eq!(listed("sub-sari").await.unwrap().len(), 2);
}

#[laravel::test(app = create)]
async fn the_command_watches_every_tenant_and_is_on_the_schedule(app: Application) {
    office(&app).await;
    let subscription = register(URL_A, &["hrms.employee.*"]).await.id;
    fail_webhooks(subscription, 10, "a").await;

    app.command("integrations:watch-incidents")
        .await
        .assert_successful()
        .assert_output_contains("1 insiden dibuka, 0 target terlewati.");
    app.command("integrations:watch-incidents")
        .await
        .assert_successful()
        .assert_output_contains("0 insiden dibuka, 0 target terlewati.");

    assert_eq!(listed("sub-sari").await.unwrap().len(), 1);
    let on_schedule = app.command("schedule:list").await;
    on_schedule.assert_successful();
    let line = on_schedule
        .output()
        .lines()
        .find(|line| line.contains("integrations:watch-incidents"))
        .expect("a line for the job");
    assert!(line.contains("*/5 * * * *"), "{line}");
}

#[laravel::test(app = create)]
async fn what_a_person_set_aside_is_not_in_the_queue_that_opens_an_incident(app: Application) {
    office(&app).await;
    let subscription = register(URL_A, &["hrms.employee.*"]).await.id;
    fail_webhooks(subscription, 10, "a").await;
    // One of them is dealt with: nine are left.
    here(async |_| {
        update!(WebhookDeliveryRow::query().filter(WebhookDeliveryRow::event_id.eq("a-0".to_owned())) {
            status: "discarded".to_owned(),
        })
        .await
        .unwrap();
    })
    .await;

    assert_eq!(watch().await.opened, None);
}

// Another organisation's rows.

#[laravel::test(app = create)]
async fn isolation(app: Application) {
    office(&app).await;
    let subscription = register(URL_A, &["hrms.employee.*"]).await.id;
    let (theirs, other) = here(async |tenant| {
        let other = tenant.id + 1000;
        let ports = incident_ports();
        let id = ports
            .incidents()
            .add(
                TenantScope::of(&Tenant {
                    id: other,
                    ..tenant.clone()
                }),
                &NewIncident {
                    kind: IncidentKind::DeadLetters,
                    severity: Severity::S1,
                    title: "Milik lain".to_owned(),
                    reference: None,
                    opened_by_sub: None,
                    auto_key: Some("dead_letters".to_owned()),
                    opened_at: now(),
                },
            )
            .await
            .unwrap();
        insert!(SupportSlaTargetRow {
            tenant_id: other,
            severity: "S2".to_owned(),
            respond_minutes: Some(1),
            restore_minutes: Some(1),
        })
        .await
        .unwrap();
        // Failed items of theirs: the queue here is not full of them.
        for n in 0..12 {
            insert!(WebhookDeliveryRow {
                tenant_id: other,
                subscription_id: subscription,
                event_id: format!("lain-{n}"),
                event_name: "hrms.employee.created.v1".to_owned(),
                body: "{}".to_owned(),
                status: "failed".to_owned(),
                attempts: 6,
                resends: 0,
            })
            .await
            .unwrap();
        }

        (id, other)
    })
    .await;

    // Theirs is not in our list, cannot be opened, moved, or watched against our targets, and its
    // key does not stand in the way of ours.
    assert!(listed("sub-sari").await.unwrap().is_empty());
    assert_eq!(show(theirs).await.unwrap_err(), IncidentRefusal::UnknownIncident);
    assert_eq!(
        acknowledge_as("sub-sari", theirs).await,
        Err(IncidentRefusal::UnknownIncident)
    );
    assert_eq!(
        mitigate_as("sub-sari", theirs, "Ya").await,
        Err(IncidentRefusal::UnknownIncident)
    );
    assert_eq!(
        resolve_as("sub-sari", theirs, "Ya").await,
        Err(IncidentRefusal::UnknownIncident)
    );
    assert_eq!(watch().await, Watch::default());
    let mine = open(Severity::S2, "Milik kita").await;
    assert!(show(mine.id).await.unwrap().clock.respond.is_none());
    fail_webhooks(subscription, 10, "a").await;
    assert!(watch().await.opened.is_some());

    let theirs_now = here(async |_| {
        SupportIncidentRow::query()
            .filter(SupportIncidentRow::tenant_id.eq(other))
            .first()
            .await
            .unwrap()
            .unwrap()
    })
    .await;
    assert_eq!((theirs_now.id, theirs_now.status.as_str()), (theirs, "open"));
}

#[test]
fn who_acted_is_named_by_the_platform_or_by_a_fixed_sentence_and_nobody_when_the_system_did() {
    use crate::domains::integrations::domain::incident::{DELETED_ACCOUNT, who};
    let names = std::collections::HashMap::from([("sub-sari".to_owned(), "Sari Wijaya".to_owned())]);

    assert_eq!(who(Some("sub-sari"), &names).as_deref(), Some("Sari Wijaya"));
    assert_eq!(who(Some("sub-hilang"), &names).as_deref(), Some(DELETED_ACCOUNT));
    assert_eq!(DELETED_ACCOUNT, "Akun sudah dihapus");
    assert_eq!(who(None, &names), None);
}

#[laravel::test(app = create)]
async fn the_names_of_those_who_answered_for_an_incident_come_from_the_platform_and_skip_the_deleted(app: Application) {
    office(&app).await;
    let id = open(Severity::S2, "Satu").await.id;
    here(async |tenant| {
        let ports = incident_ports();
        let scope = TenantScope::of(&tenant);
        ports
            .incidents()
            .acknowledge(scope, id, "sub-budi", now())
            .await
            .unwrap();
        ports
            .incidents()
            .resolve(scope, id, "sub-sari", "Selesai", now())
            .await
            .unwrap();
    })
    .await;
    let sari = here(async |_| person("sub-sari").await.name).await;
    let budi = here(async |_| person("sub-budi").await.name).await;
    let all = || async { listed("sub-sari").await.unwrap() };
    let named = |tracked: Vec<Tracked>| async move {
        here(async |_| manage_incidents::names(&incident_ports(), &tracked).await.unwrap()).await
    };

    let names = named(all().await).await;
    assert_eq!(names.get("sub-sari"), Some(&sari));
    assert_eq!(names.get("sub-budi"), Some(&budi));
    assert_eq!(names.len(), 2);

    // Budi's account is deleted: he has no name any more, and nobody else's is touched.
    here(async |_| {
        update!(crate::shared::auth::User::query().filter(crate::shared::auth::User::sub.eq("sub-budi")) {
            deleted_at: Some(now()),
        })
        .await
        .unwrap();
    })
    .await;
    let names = named(all().await).await;
    assert_eq!(names.get("sub-budi"), None);
    assert_eq!(names.get("sub-sari"), Some(&sari));

    // An incident the system opened has nobody to name; only those who took it up are.
    let automatic = here(async |tenant| {
        let ports = incident_ports();
        let scope = TenantScope::of(&tenant);
        let new = NewIncident {
            kind: IncidentKind::DeadLetters,
            severity: Severity::S3,
            title: "Antrean gagal menumpuk".to_owned(),
            reference: None,
            opened_by_sub: None,
            auto_key: Some("dead-letters".to_owned()),
            opened_at: now(),
        };
        let id = ports.incidents().add(scope, &new).await.unwrap();
        manage_incidents::show(&ports, &tenant, &person("sub-sari").await, id)
            .await
            .unwrap()
            .unwrap()
    })
    .await;
    assert_eq!(automatic.incident.opened_by_sub, None);
    let names = named(vec![automatic]).await;
    assert!(names.is_empty());
}
