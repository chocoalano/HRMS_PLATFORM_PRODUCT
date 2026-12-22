//! Offers over HTTP: making and sending them, the second approval above the budget, what the
//! candidate answered, the clock, the seats, and who may see any of it.

use laravel::model::create;
use laravel::testing::TestRequest;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use super::pipeline_flow_tests::{
    Office, added, errors, file, move_card, moved, office, opened, page, published, registered, scheduled, siti, trail,
};
use crate::domains::ats::{manage_requisitions, ports};
use crate::domains::employees::DocumentKind;
use crate::domains::employees::records::DocumentTemplate;
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::events::OutboxEvent;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::{Person, SELF, tenant, told_to};
use crate::testing::fixtures::{create, in_tenant, platform, tenant_id};

const BODY: &str = "Kepada {{full_name}},\n\nKami menawarkan posisi {{ job_title }} dengan gaji {{salary}} per bulan, \
                    mulai {{start_date}}. Mohon jawab paling lambat {{offer_expires_on}}.";

pub(super) async fn template(name: &str, body: &str) -> u64 {
    let (name, body) = (name.to_owned(), body.to_owned());
    let maju = tenant().await;
    in_tenant("maju-jaya", async || {
        create!(DocumentTemplate {
            tenant_id: TenantScope::of(&maju).id(),
            name: name,
            kind: DocumentKind::Contract,
            body: body,
        })
        .await
        .unwrap()
        .id
    })
    .await
}

/// An opened requisition (paying 5 to 6 million) with Siti applying, and a letter to offer with.
pub(super) struct Offering {
    pub(super) requisition: u64,
    pub(super) candidate: u64,
    pub(super) application: u64,
    pub(super) template: u64,
}

pub(super) async fn offering(app: &Application, office: &Office, headcount: u32) -> Offering {
    let requisition = opened(app, office, headcount, "k-1").await;
    let candidate = siti(app, office).await;
    let application = added(app, &office.recruiter, requisition, candidate).await;

    Offering {
        requisition,
        candidate,
        application,
        template: template("Surat penawaran", BODY).await,
    }
}

pub(super) fn terms(template: u64, salary: i64, key: &str) -> Value {
    json!({
        "template_id": template,
        "job_title": "Kasir Senior",
        "salary": salary,
        "start_date": "2027-01-04",
        "expires_on": "2026-12-21",
        "client_key": key,
    })
}

pub(super) fn make(app: &Application, who: &Person, application: u64, body: &Value) -> TestRequest {
    who.post(app, &format!("/ats/applications/{application}/offers"), body.clone())
}

pub(super) async fn offers(app: &Application, who: &Person, application: u64) -> Vec<Value> {
    file(app, who, application, "offers")
        .await
        .as_array()
        .expect("the offers")
        .clone()
}

/// The newest version.
pub(super) async fn latest(app: &Application, who: &Person, application: u64) -> Value {
    offers(app, who, application).await.first().expect("an offer").clone()
}

pub(super) async fn made(
    app: &Application,
    who: &Person,
    application: u64,
    template: u64,
    salary: i64,
    key: &str,
) -> u64 {
    make(app, who, application, &terms(template, salary, key))
        .await
        .assert_redirect_back_without_errors();

    latest(app, who, application).await["id"].as_u64().unwrap()
}

pub(super) fn act(app: &Application, who: &Person, offer: u64, action: &str, body: Value) -> TestRequest {
    who.post(app, &format!("/ats/offers/{offer}/{action}"), body)
}

pub(super) fn send(app: &Application, who: &Person, offer: u64) -> TestRequest {
    act(app, who, offer, "dispatch", json!({}))
}

pub(super) fn answered(app: &Application, who: &Person, offer: u64, outcome: &str, reason: &str) -> TestRequest {
    act(
        app,
        who,
        offer,
        "response",
        json!({ "outcome": outcome, "reason": reason }),
    )
}

fn decide(app: &Application, who: &Person, offer: u64, approved: bool, note: &str) -> TestRequest {
    who.put(
        app,
        &format!("/ats/offer-decisions/{offer}"),
        json!({ "approved": approved, "level": 1, "note": note }),
    )
}

fn revise(app: &Application, who: &Person, offer: u64, body: &Value) -> TestRequest {
    who.put(app, &format!("/ats/offers/{offer}"), body.clone())
}

async fn refused(app: &Application, who: &Person, field: &str) -> String {
    let errors = errors(app, who).await;

    errors[field]
        .as_str()
        .unwrap_or_else(|| panic!("no error on {field}: {errors}"))
        .to_owned()
}

async fn expire(app: &Application) {
    app.command("ats:offers-due").await.assert_successful();
}

/// Moving the clock by days ends the session, so whoever acts next signs in again.
async fn travel(app: &Application, platform: &FakePlatform, to: &str) -> Person {
    app.travel_to(to.parse::<Timestamp>().unwrap());

    Person::with(
        app,
        platform,
        "sub-rudi",
        &[permission::ATS_RECRUIT, permission::SELF_VIEW],
    )
    .await
}

#[laravel::test(app = create)]
async fn an_offer_within_the_range_is_sent_once_downloaded_and_accepted(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = offering(&app, &office, 2).await;
    let recruiter = &office.recruiter;

    let panel = file(&app, recruiter, set.application, "offering").await;
    assert_eq!(panel["salary_min"], 5_000_000);
    assert_eq!(panel["salary_max"], 6_000_000);
    assert_eq!(panel["blocked"], Value::Null);
    assert_eq!(panel["templates"][0]["name"], "Surat penawaran");

    // Exactly the maximum needs no approval, and a form sent twice makes one.
    let offer = made(&app, recruiter, set.application, set.template, 6_000_000, "o-1").await;
    make(&app, recruiter, set.application, &terms(set.template, 6_000_000, "o-1"))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(offers(&app, recruiter, set.application).await.len(), 1);
    let draft = latest(&app, recruiter, set.application).await;
    assert_eq!(draft["status"], "draft");
    assert_eq!(draft["version"], 1);
    assert_eq!(draft["above_budget"], false);
    assert_eq!(draft["can"]["send"], true);
    assert_eq!(draft["can"]["submit"], false);
    assert_eq!(draft["can"]["download"], false);
    let preview = draft["letter"].as_str().unwrap();
    for part in [
        "Siti Aminah",
        "Kasir Senior",
        "Rp 6.000.000",
        "04-01-2027",
        "21-12-2026",
    ] {
        assert!(preview.contains(part), "{part} in {preview}");
    }

    act(&app, recruiter, offer, "submission", json!({}))
        .await
        .assert_redirect();
    assert!(refused(&app, recruiter, "action").await.contains("tidak di atas"));
    recruiter
        .get(&app, &format!("/ats/offers/{offer}/letter"))
        .await
        .assert_status(404);

    send(&app, recruiter, offer).await.assert_redirect_back_without_errors();
    send(&app, recruiter, offer).await.assert_redirect_back_without_errors();
    assert_eq!(trail("ats.offer_sent").await, 1);
    assert_eq!(published("hrms.ats.offer_sent.v1").await.len(), 1);
    let sent = latest(&app, recruiter, set.application).await;
    assert_eq!(sent["status"], "sent");
    assert_eq!(sent["can"]["send"], false);
    assert_eq!(sent["can"]["respond"], true);
    assert_eq!(sent["can"]["download"], true);
    assert!(sent["sent_at"].as_str().unwrap().ends_with("WIB"));

    // The letter is as it was sent, whatever becomes of the template.
    in_tenant("maju-jaya", async || {
        DocumentTemplate::query().delete().await.unwrap();
    })
    .await;
    assert_eq!(latest(&app, recruiter, set.application).await["letter"], preview);

    let taken = recruiter.get(&app, &format!("/ats/offers/{offer}/letter")).await;
    taken.assert_ok();
    taken.assert_header_contains("content-type", "application/pdf");
    taken.assert_header_contains("content-disposition", "surat-penawaran-REQ-2026-0001-v1.pdf");
    assert_eq!(trail("ats.offer_downloaded").await, 1);
    let looked = in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq("ats.offer_downloaded".to_owned()))
            .get()
            .await
            .unwrap()
    })
    .await;
    assert_eq!(
        looked[0].subject.as_deref(),
        Some(format!("ats_candidate:{}", set.candidate).as_str())
    );

    answered(&app, recruiter, offer, "accepted", "")
        .await
        .assert_redirect_back_without_errors();
    answered(&app, recruiter, offer, "accepted", "")
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(trail("ats.offer_accepted").await, 1);
    let accepted = latest(&app, recruiter, set.application).await;
    assert_eq!(accepted["status"], "accepted");
    assert_eq!(accepted["can"]["respond"], false);
    assert_eq!(accepted["can"]["withdraw"], true);
    // Accepting does not move the card: becoming an employee is the conversion's.
    let application = file(&app, recruiter, set.application, "application").await;
    assert_eq!(application["status"], "active");
    assert_eq!(application["stage"], "Applied");

    answered(&app, recruiter, offer, "declined", "Berubah pikiran")
        .await
        .assert_redirect();
    assert!(refused(&app, recruiter, "action").await.contains("sudah berubah"));

    // Neither the trail nor the outbox says who or how much.
    let written = in_tenant("maju-jaya", async || {
        let audit: Vec<String> = AuditEvent::all()
            .await
            .unwrap()
            .into_iter()
            .filter(|one| one.action.starts_with("ats.offer"))
            .map(|one| one.meta.to_string())
            .collect();
        let outbox: Vec<String> = OutboxEvent::all()
            .await
            .unwrap()
            .into_iter()
            .filter(|one| one.name.starts_with("hrms.ats.offer"))
            .map(|one| one.payload.to_string())
            .collect();
        assert!(outbox.len() >= 3, "created, sent, accepted");
        [audit, outbox].concat().join(" ")
    })
    .await;
    for secret in ["Siti", "siti@", "6000000", "6.000.000", "Kasir Senior"] {
        assert!(!written.contains(secret), "{secret} in {written}");
    }
}

#[laravel::test(app = create)]
async fn pay_above_the_maximum_needs_someone_elses_approval(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = offering(&app, &office, 2).await;
    // HR both recruits and decides requests: they may not decide their own.
    let hr = &office.hr;

    let offer = made(&app, hr, set.application, set.template, 6_000_001, "o-1").await;
    let draft = latest(&app, hr, set.application).await;
    assert_eq!(draft["above_budget"], true);
    assert_eq!(draft["can"]["send"], false);
    assert_eq!(draft["can"]["submit"], true);
    send(&app, hr, offer).await.assert_redirect();
    assert!(refused(&app, hr, "action").await.contains("persetujuan"));

    act(&app, hr, offer, "submission", json!({}))
        .await
        .assert_redirect_back_without_errors();
    act(&app, hr, offer, "submission", json!({}))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(trail("ats.offer_submitted").await, 1);
    let pending = latest(&app, hr, set.application).await;
    assert_eq!(pending["status"], "pending_approval");
    assert_eq!(pending["approval"]["state"], "pending");
    decide(&app, hr, offer, true, "").await.assert_redirect();
    assert!(refused(&app, hr, "decision").await.contains("sendiri"));

    let waiting = page(&app, &office.approver, "/approvals", "waiting").await;
    assert_eq!(waiting[0]["subject"], "offer");
    assert_eq!(waiting[0]["decide_url"], format!("/ats/offer-decisions/{offer}"));
    assert!(waiting[0]["title"].as_str().unwrap().contains("Siti Aminah"));
    assert!(!waiting[0]["title"].as_str().unwrap().contains("Rp"));
    assert!(waiting[0]["detail"].as_str().unwrap().contains("Rp 6.000.001"));
    // The one who asked for the people is not the one who decides what is paid above their budget.
    assert!(
        page(&app, &office.asker, "/approvals", "waiting")
            .await
            .as_array()
            .unwrap()
            .is_empty()
    );
    // Someone with no part in it is told there is nothing there.
    decide(&app, &office.dewi, offer, true, "").await.assert_status(404);

    decide(&app, &office.approver, offer, false, "").await.assert_redirect();
    let answer = page(&app, &office.approver, "/approvals", "errors").await;
    assert!(answer["note"].as_str().is_some(), "{answer}");
    decide(&app, &office.approver, offer, false, "Terlalu tinggi")
        .await
        .assert_redirect_back_without_errors();
    let turned = latest(&app, hr, set.application).await;
    assert_eq!(turned["status"], "draft");
    assert_eq!(turned["approval"]["state"], "rejected");
    assert_eq!(turned["approval"]["note"], "Terlalu tinggi");
    assert_eq!(turned["can"]["submit"], false);
    assert_eq!(turned["can"]["send"], false);
    act(&app, hr, offer, "submission", json!({})).await.assert_redirect();
    assert!(refused(&app, hr, "action").await.contains("Ubah dulu"));
    send(&app, hr, offer).await.assert_redirect();
    assert!(refused(&app, hr, "action").await.contains("persetujuan"));

    // Changing what was turned down makes a new version, so what was turned down stays on record.
    revise(&app, hr, offer, &terms(set.template, 6_100_000, "o-2"))
        .await
        .assert_redirect_back_without_errors();
    let all = offers(&app, hr, set.application).await;
    assert_eq!(all.len(), 2);
    assert_eq!(all[1]["status"], "withdrawn");
    assert_eq!(all[1]["salary"], 6_000_001);
    assert_eq!(all[0]["version"], 2);
    assert_eq!(all[0]["status"], "draft");
    let second = all[0]["id"].as_u64().unwrap();

    act(&app, hr, second, "submission", json!({}))
        .await
        .assert_redirect_back_without_errors();
    decide(&app, &office.approver, second, true, "")
        .await
        .assert_redirect_back_without_errors();
    let approved = latest(&app, hr, set.application).await;
    assert_eq!(approved["status"], "approved");
    assert_eq!(approved["can"]["send"], true);
    send(&app, hr, second).await.assert_redirect_back_without_errors();
    assert_eq!(latest(&app, hr, set.application).await["status"], "sent");
    assert_eq!(published("hrms.ats.offer_approved.v1").await.len(), 1);
    assert_eq!(published("hrms.ats.offer_rejected.v1").await.len(), 1);
}

#[laravel::test(app = create)]
async fn a_change_after_it_left_draft_is_a_new_version_and_only_one_is_live(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = offering(&app, &office, 2).await;
    let recruiter = &office.recruiter;

    let offer = made(&app, recruiter, set.application, set.template, 5_500_000, "o-1").await;
    // A draft nobody has seen is changed where it is.
    revise(&app, recruiter, offer, &terms(set.template, 5_600_000, "o-1b"))
        .await
        .assert_redirect_back_without_errors();
    let changed = latest(&app, recruiter, set.application).await;
    assert_eq!(changed["id"], offer);
    assert_eq!(changed["version"], 1);
    assert_eq!(changed["salary"], 5_600_000);

    make(&app, recruiter, set.application, &terms(set.template, 5_500_000, "o-x"))
        .await
        .assert_redirect();
    assert!(refused(&app, recruiter, "action").await.contains("masih berlaku"));

    send(&app, recruiter, offer).await.assert_redirect_back_without_errors();
    revise(&app, recruiter, offer, &terms(set.template, 5_700_000, "o-2"))
        .await
        .assert_redirect_back_without_errors();
    revise(&app, recruiter, offer, &terms(set.template, 5_700_000, "o-2"))
        .await
        .assert_redirect_back_without_errors();
    let all = offers(&app, recruiter, set.application).await;
    assert_eq!(all.len(), 2);
    assert_eq!(all[0]["version"], 2);
    assert_eq!(all[0]["status"], "draft");
    assert_eq!(all[1]["status"], "withdrawn");
    assert_eq!(all[1]["response_reason"], "Diganti versi 2");
    // What was sent can still be read back.
    assert_eq!(all[1]["can"]["download"], true);
    recruiter
        .get(&app, &format!("/ats/offers/{offer}/letter"))
        .await
        .assert_ok();

    revise(&app, recruiter, offer, &terms(set.template, 5_800_000, "o-3"))
        .await
        .assert_redirect();
    assert!(refused(&app, recruiter, "action").await.contains("sudah berubah"));

    let second = all[0]["id"].as_u64().unwrap();
    act(
        &app,
        recruiter,
        second,
        "withdrawal",
        json!({ "reason": "Batal dibuka" }),
    )
    .await
    .assert_redirect_back_without_errors();
    act(
        &app,
        recruiter,
        second,
        "withdrawal",
        json!({ "reason": "Batal dibuka" }),
    )
    .await
    .assert_redirect_back_without_errors();
    assert_eq!(
        latest(&app, recruiter, set.application).await["response_reason"],
        "Batal dibuka"
    );
    // With none live, the next one is the next version.
    made(&app, recruiter, set.application, set.template, 5_500_000, "o-4").await;
    assert_eq!(latest(&app, recruiter, set.application).await["version"], 3);
}

#[laravel::test(app = create)]
async fn declining_and_not_answering_take_a_reason(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = offering(&app, &office, 2).await;
    let recruiter = &office.recruiter;

    let offer = made(&app, recruiter, set.application, set.template, 5_500_000, "o-1").await;
    answered(&app, recruiter, offer, "declined", "Belum dikirim")
        .await
        .assert_redirect();
    assert!(refused(&app, recruiter, "action").await.contains("sudah berubah"));
    send(&app, recruiter, offer).await.assert_redirect_back_without_errors();

    for outcome in ["declined", "no_response"] {
        answered(&app, recruiter, offer, outcome, "  ").await.assert_redirect();
        assert!(refused(&app, recruiter, "reason").await.contains("alasan"), "{outcome}");
    }
    answered(&app, recruiter, offer, "declined", "Gaji lebih rendah dari tempat lama")
        .await
        .assert_redirect_back_without_errors();
    let declined = latest(&app, recruiter, set.application).await;
    assert_eq!(declined["status"], "declined");
    assert_eq!(declined["response_reason"], "Gaji lebih rendah dari tempat lama");

    let next = made(&app, recruiter, set.application, set.template, 5_500_000, "o-2").await;
    send(&app, recruiter, next).await.assert_redirect_back_without_errors();
    answered(&app, recruiter, next, "no_response", "Tidak membalas")
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(latest(&app, recruiter, set.application).await["status"], "no_response");
    assert_eq!(published("hrms.ats.offer_declined.v1").await.len(), 1);
    assert_eq!(published("hrms.ats.offer_no_response.v1").await.len(), 1);
}

#[laravel::test(app = create)]
async fn an_offer_ends_after_its_last_day_by_the_companys_clock_and_is_reminded_once(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = offering(&app, &office, 2).await;
    let recruiter = &office.recruiter;

    let mut body = terms(set.template, 5_500_000, "o-1");
    body["expires_on"] = json!("2026-12-18");
    make(&app, recruiter, set.application, &body)
        .await
        .assert_redirect_back_without_errors();
    let offer = latest(&app, recruiter, set.application).await["id"].as_u64().unwrap();
    send(&app, recruiter, offer).await.assert_redirect_back_without_errors();
    let reminders = async || {
        told_to("sub-rudi")
            .await
            .into_iter()
            .filter(|(title, _)| title.contains("Offer"))
            .collect::<Vec<_>>()
    };

    expire(&app).await;
    assert!(reminders().await.is_empty(), "four days before is too soon");
    travel(&app, &platform, "2026-12-16T02:00:00Z").await;
    expire(&app).await;
    expire(&app).await;
    let told = reminders().await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].0.contains("Siti Aminah") && !told[0].1);

    // 00.30 on the 19th in Jakarta, while it is still the 18th in UTC.
    let recruiter = &travel(&app, &platform, "2026-12-18T17:30:00Z").await;
    answered(&app, recruiter, offer, "accepted", "").await.assert_redirect();
    assert!(refused(&app, recruiter, "action").await.contains("sudah lewat"));
    assert_eq!(latest(&app, recruiter, set.application).await["status"], "sent");
    expire(&app).await;
    expire(&app).await;
    assert_eq!(latest(&app, recruiter, set.application).await["status"], "expired");
    assert_eq!(trail("ats.offer_expired").await, 1);
    assert_eq!(published("hrms.ats.offer_expired.v1").await.len(), 1);
    let by_system = in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .filter(AuditEvent::action.eq("ats.offer_expired".to_owned()))
            .get()
            .await
            .unwrap()[0]
            .actor_user_id
    })
    .await;
    assert_eq!(by_system, None);
    // What waited on the reminder is dealt with.
    assert!(reminders().await[0].1);
}

#[laravel::test(app = create)]
async fn making_and_sending_need_a_running_application_an_open_requisition_and_consent(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = offering(&app, &office, 2).await;
    let recruiter = &office.recruiter;
    let body = terms(set.template, 5_500_000, "o-1");

    moved(&app, recruiter, set.requisition, "hold").await;
    let panel = file(&app, recruiter, set.application, "offering").await;
    assert!(panel["blocked"].as_str().unwrap().contains("dibuka"), "{panel}");
    make(&app, recruiter, set.application, &body).await.assert_redirect();
    assert!(refused(&app, recruiter, "action").await.contains("dibuka"));
    moved(&app, recruiter, set.requisition, "resume").await;

    let offer = made(&app, recruiter, set.application, set.template, 5_500_000, "o-1").await;
    moved(&app, recruiter, set.requisition, "hold").await;
    send(&app, recruiter, offer).await.assert_redirect();
    assert!(refused(&app, recruiter, "action").await.contains("dibuka"));
    moved(&app, recruiter, set.requisition, "resume").await;

    // Consent obtained a year ago to the day runs out after today.
    let old = registered(&app, recruiter, "Budi Lama", "lama@contoh.com", "2025-12-15").await;
    let lapsing = added(&app, recruiter, set.requisition, old).await;
    let its = made(&app, recruiter, lapsing, set.template, 5_500_000, "o-2").await;
    let recruiter = &travel(&app, &platform, "2026-12-16T02:00:00Z").await;
    send(&app, recruiter, its).await.assert_redirect();
    assert!(refused(&app, recruiter, "action").await.contains("Persetujuan data"));
    let next = registered(&app, recruiter, "Citra Lama", "citra@contoh.com", "2025-12-17").await;
    let other = added(&app, recruiter, set.requisition, next).await;
    let recruiter = &travel(&app, &platform, "2026-12-18T02:00:00Z").await;
    make(&app, recruiter, other, &terms(set.template, 5_500_000, "o-3"))
        .await
        .assert_redirect();
    assert!(refused(&app, recruiter, "action").await.contains("Persetujuan data"));

    // The expiry date passed before it was sent.
    let recruiter = &travel(&app, &platform, "2026-12-22T02:00:00Z").await;
    send(&app, recruiter, offer).await.assert_redirect();
    assert!(refused(&app, recruiter, "action").await.contains("sudah lewat"));
}

#[laravel::test(app = create)]
async fn rejecting_or_withdrawing_an_application_withdraws_its_live_offer(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = offering(&app, &office, 2).await;
    let recruiter = &office.recruiter;

    let offer = made(&app, recruiter, set.application, set.template, 6_500_000, "o-1").await;
    act(&app, recruiter, offer, "submission", json!({}))
        .await
        .assert_redirect_back_without_errors();
    move_card(
        &app,
        recruiter,
        set.requisition,
        set.candidate,
        "Rejected",
        "Tidak cocok",
    )
    .await
    .await
    .assert_redirect_back_without_errors();
    let gone = latest(&app, recruiter, set.application).await;
    assert_eq!(gone["status"], "withdrawn");
    assert_eq!(gone["response_reason"], "Lamaran ditolak");
    assert_eq!(gone["approval"]["state"], "cancelled");
    assert!(
        page(&app, &office.approver, "/approvals", "waiting")
            .await
            .as_array()
            .unwrap()
            .is_empty()
    );
    let panel = file(&app, recruiter, set.application, "offering").await;
    assert!(panel["blocked"].as_str().unwrap().contains("berakhir"), "{panel}");
    make(&app, recruiter, set.application, &terms(set.template, 5_500_000, "o-2"))
        .await
        .assert_redirect();
    assert!(refused(&app, recruiter, "action").await.contains("berakhir"));

    // One who accepted and then left.
    let budi = registered(&app, recruiter, "Budi Hasan", "budi.h@contoh.com", "2026-12-14").await;
    let application = added(&app, recruiter, set.requisition, budi).await;
    let accepted = made(&app, recruiter, application, set.template, 5_500_000, "o-3").await;
    send(&app, recruiter, accepted)
        .await
        .assert_redirect_back_without_errors();
    answered(&app, recruiter, accepted, "accepted", "")
        .await
        .assert_redirect_back_without_errors();
    let version = file(&app, recruiter, application, "application").await["version"].clone();
    recruiter
        .post(
            &app,
            &format!("/ats/applications/{application}/withdrawals"),
            json!({ "version": version }),
        )
        .await
        .assert_redirect_back_without_errors();
    let left = latest(&app, recruiter, application).await;
    assert_eq!(left["status"], "withdrawn");
    assert_eq!(left["response_reason"], "Kandidat mundur");
    assert_eq!(published("hrms.ats.offer_withdrawn.v1").await.len(), 2);
}

#[laravel::test(app = create)]
async fn accepted_offers_and_hires_together_fill_the_seats(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = offering(&app, &office, 2).await;
    let recruiter = &office.recruiter;

    let others = [("Budi Hasan", "budi.h@contoh.com"), ("Citra Dewi", "citra@contoh.com")];
    let mut applications = vec![set.application];
    for (name, email) in others {
        let candidate = registered(&app, recruiter, name, email, "2026-12-14").await;
        applications.push(added(&app, recruiter, set.requisition, candidate).await);
    }
    let mut sent = Vec::new();
    for (at, application) in applications.iter().take(2).enumerate() {
        let offer = made(
            &app,
            recruiter,
            *application,
            set.template,
            5_500_000,
            &format!("o-{at}"),
        )
        .await;
        send(&app, recruiter, offer).await.assert_redirect_back_without_errors();
        sent.push(offer);
    }
    // Two waiting for an answer for two seats: warned of, not refused.
    let seats = file(&app, recruiter, applications[2], "offering").await["seats"].clone();
    assert_eq!(seats, json!({ "headcount": 2, "taken": 0, "offered": 2 }));
    let third = made(&app, recruiter, applications[2], set.template, 5_500_000, "o-2").await;
    send(&app, recruiter, third).await.assert_redirect_back_without_errors();

    // One person hired outside these offers takes a seat.
    let maju = tenant().await;
    in_tenant("maju-jaya", async || {
        let hr = User::first_where(User::sub.eq("sub-sari".to_owned()))
            .await
            .unwrap()
            .unwrap();
        manage_requisitions::register_hire(&ports(), &maju, &hr, set.requisition)
            .await
            .unwrap()
            .unwrap();
    })
    .await;
    answered(&app, recruiter, sent[0], "accepted", "")
        .await
        .assert_redirect_back_without_errors();
    let seats = file(&app, recruiter, applications[2], "offering").await["seats"].clone();
    assert_eq!(seats["taken"], 2, "{seats}");
    answered(&app, recruiter, sent[1], "accepted", "")
        .await
        .assert_redirect();
    assert!(refused(&app, recruiter, "action").await.contains("kursi"));
    let fourth = registered(&app, recruiter, "Dodi Putra", "dodi@contoh.com", "2026-12-14").await;
    let application = added(&app, recruiter, set.requisition, fourth).await;
    let last = made(&app, recruiter, application, set.template, 5_500_000, "o-4").await;
    send(&app, recruiter, last).await.assert_redirect();
    assert!(refused(&app, recruiter, "action").await.contains("kursi"));

    // The count does not go below those hired and those who accepted.
    office
        .hr
        .post(
            &app,
            &format!("/ats/requisition-status/{}", set.requisition),
            json!({ "action": "headcount", "headcount": 1 }),
        )
        .await
        .assert_redirect();
    assert!(refused(&app, &office.hr, "headcount").await.contains("offer"));
}

#[laravel::test(app = create)]
async fn a_template_asking_for_what_a_candidate_has_not_is_refused_by_name(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = offering(&app, &office, 2).await;
    let asks = template("Kontrak lengkap", "{{full_name}} {{nik}} {{end_date}} {{salary}}").await;

    make(&app, &office.recruiter, set.application, &terms(asks, 5_500_000, "o-1"))
        .await
        .assert_redirect();
    let message = refused(&app, &office.recruiter, "template_id").await;
    assert!(
        message.contains("NIK") && message.contains("Tanggal berakhir"),
        "{message}"
    );
    assert!(offers(&app, &office.recruiter, set.application).await.is_empty());

    make(&app, &office.recruiter, set.application, &terms(999, 5_500_000, "o-2"))
        .await
        .assert_redirect();
    assert!(
        refused(&app, &office.recruiter, "template_id")
            .await
            .contains("tidak ada")
    );
}

#[laravel::test(app = create)]
async fn only_recruiters_and_hr_see_offers_and_what_is_paid(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = offering(&app, &office, 2).await;
    let recruiter = &office.recruiter;
    let offer = made(&app, recruiter, set.application, set.template, 5_432_100, "o-1").await;
    send(&app, recruiter, offer).await.assert_redirect_back_without_errors();
    scheduled(&app, recruiter, set.application, &[office.dewi_id], "iv-1").await;

    let shown = office
        .dewi
        .get(&app, &format!("/ats/applications/{}", set.application))
        .await;
    shown.assert_ok();
    let inertia = shown.assert_inertia();
    assert_eq!(inertia.prop("offers"), Some(&Value::Null));
    assert_eq!(inertia.prop("offering"), Some(&Value::Null));
    for name in ["offers", "offering", "requisition", "history", "application"] {
        let text = inertia.prop(name).cloned().unwrap_or_default().to_string();
        assert!(
            !text.contains("5432100") && !text.contains("5.432.100"),
            "{name}: {text}"
        );
    }

    for who in [&office.dewi, &office.asker, &office.approver] {
        who.get(&app, &format!("/ats/offers/{offer}/letter"))
            .await
            .assert_status(403);
        make(&app, who, set.application, &terms(set.template, 5_000_000, "o-9"))
            .await
            .assert_status(403);
        send(&app, who, offer).await.assert_status(403);
        answered(&app, who, offer, "declined", "x").await.assert_status(403);
        act(&app, who, offer, "withdrawal", json!({})).await.assert_status(403);
        act(&app, who, offer, "submission", json!({})).await.assert_status(403);
        revise(&app, who, offer, &terms(set.template, 5_000_000, "o-9"))
            .await
            .assert_status(403);
    }
    recruiter.get(&app, "/ats/offers/999/letter").await.assert_status(404);
    send(&app, recruiter, 999).await.assert_status(404);

    // HR who does not recruit may still act on offers.
    let keeper = Person::with(
        &app,
        &platform,
        "sub-eko",
        &[permission::ATS_MANAGE, permission::SELF_VIEW],
    )
    .await;
    keeper
        .get(&app, &format!("/ats/offers/{offer}/letter"))
        .await
        .assert_ok();
}

#[laravel::test(app = create)]
async fn another_tenants_offer_does_not_exist(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = offering(&app, &office, 2).await;
    let offer = made(&app, &office.recruiter, set.application, set.template, 5_500_000, "o-1").await;

    let sari = Person::with(&app, &platform, "sub-sari", &SELF).await;
    app.post("/workspace")
        .with_cookies_from(&sari.cookies)
        .form([("tenant", tenant_id("sentosa"))])
        .await
        .assert_redirect();
    app.get("/dashboard").with_cookies_from(&sari.cookies).await.assert_ok();
    in_tenant("sentosa", async || {
        let sentosa = Tenant::first_where(Tenant::sso_tenant_id.eq(tenant_id("sentosa")))
            .await
            .unwrap()
            .unwrap();
        let user = User::first_where(User::sub.eq("sub-sari".to_owned()))
            .await
            .unwrap()
            .unwrap();
        let wanted = [permission::ATS_RECRUIT.to_owned(), permission::ATS_MANAGE.to_owned()];
        access::sync_access(&user, &sentosa, &[], &wanted).await.unwrap();
    })
    .await;

    app.get(format!("/ats/offers/{offer}/letter"))
        .with_cookies_from(&sari.cookies)
        .await
        .assert_status(404);
    for action in ["dispatch", "submission", "withdrawal"] {
        app.post(format!("/ats/offers/{offer}/{action}"))
            .with_cookies_from(&sari.cookies)
            .form([("tenant", tenant_id("sentosa"))])
            .await
            .assert_status(404);
    }
    app.post(format!("/ats/applications/{}/offers", set.application))
        .with_cookies_from(&sari.cookies)
        .form([
            ("tenant", tenant_id("sentosa")),
            ("template_id", "1"),
            ("job_title", "Kasir"),
            ("salary", "1"),
            ("start_date", "2027-01-04"),
            ("expires_on", "2026-12-21"),
        ])
        .await
        .assert_status(404);
}

#[laravel::test(app = create)]
async fn merging_candidates_keeps_every_offer_with_one_still_live(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = offering(&app, &office, 2).await;
    let recruiter = &office.recruiter;
    // The same person entered twice, both applying here.
    let answer = recruiter
        .post(
            &app,
            "/ats/candidates",
            json!({
                "full_name": "Siti A.",
                "email": "siti@contoh.com",
                "source": "referral",
                "method": "written",
                "obtained_on": "2026-12-14",
                "allow_duplicate": true,
                "client_key": "twin",
            }),
        )
        .await;
    let twin: u64 = answer
        .header("location")
        .and_then(|to| to.strip_prefix("/ats/candidates/"))
        .expect("its own page")
        .parse()
        .unwrap();
    let theirs = added(&app, recruiter, set.requisition, twin).await;

    let mine = made(&app, recruiter, set.application, set.template, 5_500_000, "o-1").await;
    let other = made(&app, recruiter, theirs, set.template, 6_500_000, "o-2").await;
    send(&app, recruiter, mine).await.assert_redirect_back_without_errors();
    act(&app, recruiter, other, "submission", json!({}))
        .await
        .assert_redirect_back_without_errors();

    recruiter
        .post(
            &app,
            &format!("/ats/candidates/{}/merges", set.candidate),
            json!({ "duplicate_id": twin }),
        )
        .await
        .assert_redirect_back_without_errors();

    let all = offers(&app, recruiter, set.application).await;
    assert_eq!(all.len(), 2, "{all:?}");
    let versions: Vec<u64> = all.iter().map(|one| one["version"].as_u64().unwrap()).collect();
    assert_eq!(versions, [2, 1]);
    // The sent one is further along than the one waiting for approval, which is taken back.
    let kept: Vec<&Value> = all.iter().filter(|one| one["status"] == "sent").collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0]["id"], mine);
    let dropped = all.iter().find(|one| one["id"] == other).unwrap();
    assert_eq!(dropped["status"], "withdrawn");
    assert!(
        dropped["response_reason"].as_str().unwrap().contains("digabung"),
        "{dropped}"
    );
    assert_eq!(dropped["approval"]["state"], "cancelled");
    recruiter
        .get(&app, &format!("/ats/offers/{mine}/letter"))
        .await
        .assert_ok();
}

#[laravel::test(app = create)]
async fn the_second_approval_runs_by_the_rule_of_the_requisitions(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = offering(&app, &office, 2).await;
    // HR adds its own turn after the manager's for requisitions; offers above budget follow.
    office
        .hr
        .put(
            &app,
            "/approval-rules",
            json!({ "subject": "requisition", "levels": 1, "hr": true }),
        )
        .await
        .assert_redirect_back_without_errors();
    let rules = page(&app, &office.hr, "/approvals", "rules").await;
    let subjects: Vec<&str> = rules
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["subject"].as_str().unwrap())
        .collect();
    assert_eq!(subjects, ["requisition"]);
    office
        .hr
        .put(&app, "/approval-rules", json!({ "subject": "offer", "levels": 1 }))
        .await
        .assert_invalid(&["subject"]);

    let offer = made(&app, &office.recruiter, set.application, set.template, 7_000_000, "o-1").await;
    act(&app, &office.recruiter, offer, "submission", json!({}))
        .await
        .assert_redirect_back_without_errors();
    let approval = latest(&app, &office.recruiter, set.application).await["approval"].clone();
    assert_eq!(approval["levels"], 2);
    decide(&app, &office.approver, offer, true, "")
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(
        latest(&app, &office.recruiter, set.application).await["status"],
        "pending_approval"
    );
    office
        .hr
        .put(
            &app,
            &format!("/ats/offer-decisions/{offer}"),
            json!({ "approved": true, "level": 2 }),
        )
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(
        latest(&app, &office.recruiter, set.application).await["status"],
        "approved"
    );
}

/// Whoever sent the offer up may not decide it, so no job asks them to.
#[laravel::test(app = create)]
async fn whoever_submitted_an_offer_is_never_asked_to_approve_it(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let office = office(&app, &platform).await;
    let set = offering(&app, &office, 2).await;
    office
        .hr
        .put(
            &app,
            "/approval-rules",
            json!({ "subject": "requisition", "levels": 1, "hours": 8, "on_overdue": "escalate" }),
        )
        .await
        .assert_redirect_back_without_errors();
    // The requester's own manager also recruits and keeps recruitment: the turn goes to HR instead.
    let andi = Person::with(
        &app,
        &platform,
        "sub-andi",
        &[permission::ATS_MANAGE, permission::ATS_RECRUIT, permission::SELF_VIEW],
    )
    .await;
    let offer = made(&app, &andi, set.application, set.template, 7_000_000, "o-1").await;
    act(&app, &andi, offer, "submission", json!({}))
        .await
        .assert_redirect_back_without_errors();
    let asked = async |sub: &str| -> Vec<String> {
        told_to(sub)
            .await
            .into_iter()
            .map(|one| one.0)
            .filter(|said| said.contains("Offer di atas anggaran"))
            .collect()
    };

    app.command("approvals:remind").await.assert_successful();
    assert_eq!(asked("sub-andi").await, Vec::<String>::new());
    assert_eq!(asked("sub-sari").await.len(), 1);
    // Half the time, then past it.
    app.travel_to("2026-12-14T07:00:00Z".parse::<Timestamp>().unwrap());
    app.command("approvals:deadlines").await.assert_successful();
    assert_eq!(asked("sub-andi").await, Vec::<String>::new());
    app.travel_to("2026-12-14T11:00:00Z".parse::<Timestamp>().unwrap());
    app.command("approvals:deadlines").await.assert_successful();
    assert_eq!(asked("sub-andi").await, Vec::<String>::new());
    assert_eq!(asked("sub-sari").await.len(), 3, "{:?}", asked("sub-sari").await);
}
