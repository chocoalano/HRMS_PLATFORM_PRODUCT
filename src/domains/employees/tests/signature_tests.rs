//! Letters filled in from a template and signed: HR first, then the employee, through a provider
//! whose signed reports are the only thing taken at their word.

use laravel::model::{create, update};
use laravel::stream::TryStreamExt;
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use laravel::time::civil::date;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::domains::employees::manage_signatures::{self, Applied, Report};
use crate::domains::employees::records::{Employee, EmployeeDocument, SignatureRequest};
use crate::domains::employees::{EmployeeStatus, SignatureReport, browse_employees, ports};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::{self, permission};
use crate::shared::events::hmac_hex;
use crate::shared::notifications::InAppNotification;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::{self as common, configure, platform, sign_in, tenant_id};

const SECRET: &str = "rahasia-penyedia-tanda-tangan-uji";
const WEBHOOK: &str = "/api/v1/hrms/integrations/webhooks/simulasi";
const BODY: &str = "Kontrak untuk {{full_name}} sebagai {{job_title}}, mulai {{start_date}} sampai {{end_date}}.";

fn create_with_provider() -> Application {
    configure(&FakePlatform::new())
        .with_env("HRMS_ESIGN_WEBHOOK_SECRET", SECRET)
        .create()
}

struct Person(TestResponse);

impl Person {
    fn get(&self, app: &Application, uri: impl Into<String>) -> TestRequest {
        app.get(uri.into()).with_cookies_from(&self.0)
    }

    /// A form sent from a page of the Maju Jaya tenant.
    fn delete(&self, app: &Application, uri: impl Into<String>) -> TestRequest {
        app.delete(uri.into())
            .with_cookies_from(&self.0)
            .json(json!({ "tenant": tenant_id("maju-jaya") }))
    }

    fn post(&self, app: &Application, uri: impl Into<String>, mut fields: Value) -> TestRequest {
        fields["tenant"] = json!(tenant_id("maju-jaya"));
        app.post(uri.into()).with_cookies_from(&self.0).json(fields)
    }
}

async fn local_tenant() -> Tenant {
    Tenant::first_or_create(
        Tenant::sso_tenant_id.eq(tenant_id("maju-jaya")),
        create!(Tenant { name: "Maju Jaya", .. }),
    )
    .await
    .unwrap()
}

/// Budi, the HR officer.
async fn hr(app: &Application, platform: &FakePlatform) -> Person {
    let cookies = sign_in(app, platform, "sub-budi").await;
    app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();
    common::in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
        let permissions: Vec<String> = [
            permission::EMPLOYEES_VIEW,
            permission::EMPLOYEES_UPDATE,
            permission::EMPLOYEES_SENSITIVE,
            permission::SELF_VIEW,
        ]
        .map(str::to_owned)
        .to_vec();
        access::sync_access(&user, &local_tenant().await, &[], &permissions)
            .await
            .unwrap();
    })
    .await;

    Person(cookies)
}

/// Sari, who signs in as the employee the letters are for.
async fn employee(app: &Application, platform: &FakePlatform) -> (Person, u64) {
    let cookies = sign_in(app, platform, "sub-sari").await;
    app.post("/workspace")
        .with_cookies_from(&cookies)
        .form([("tenant", tenant_id("maju-jaya"))])
        .await
        .assert_redirect();
    app.get("/dashboard").with_cookies_from(&cookies).await.assert_ok();
    let id = common::in_tenant("maju-jaya", async || {
        let user = User::first_where(User::sub.eq("sub-sari")).await.unwrap().unwrap();
        create!(Employee {
            tenant_id: local_tenant().await.id,
            employee_number: "E-001",
            full_name: "Sari Wijaya",
            position: "Staf Gudang",
            hire_date: date(2026, 1, 5),
            status: EmployeeStatus::Active,
            user_id: user.id,
        })
        .await
        .unwrap()
        .id
    })
    .await;

    (Person(cookies), id)
}

async fn template(app: &Application, budi: &Person, body: &str) -> TestResponse {
    budi.post(
        app,
        "/document-templates",
        json!({ "name": "PKWT", "kind": "contract", "body": body }),
    )
    .await
}

async fn requests() -> Vec<SignatureRequest> {
    common::in_tenant("maju-jaya", async || {
        SignatureRequest::query()
            .order_by(SignatureRequest::id.asc())
            .get()
            .await
            .unwrap()
    })
    .await
}

async fn only_request() -> SignatureRequest {
    requests().await.pop().expect("a signature request")
}

async fn documents() -> usize {
    common::in_tenant("maju-jaya", async || EmployeeDocument::all().await.unwrap().len()).await
}

/// HR drafts the letter from the template, for a contract ending at the end of 2027.
async fn draft(app: &Application, budi: &Person, employee: u64) -> u64 {
    template(app, budi, BODY).await.assert_redirect();
    let id = common::in_tenant("maju-jaya", async || {
        crate::domains::employees::records::DocumentTemplate::all()
            .await
            .unwrap()[0]
            .id
    })
    .await;
    budi.post(
        app,
        format!("/employees/{employee}/signature-requests"),
        json!({ "template": id, "start_date": "2026-01-05", "end_date": "2027-12-31" }),
    )
    .await
    .assert_redirect();

    only_request().await.id
}

async fn sent(app: &Application, budi: &Person, employee: u64) -> u64 {
    let id = draft(app, budi, employee).await;
    budi.post(app, format!("/signature-requests/{id}/dispatch"), json!({}))
        .await
        .assert_redirect();

    id
}

#[laravel::test(app = create_with_provider)]
async fn a_template_takes_only_the_placeholders_that_can_be_filled(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = hr(&app, &platform).await;

        template(&app, &budi, "Gaji {{base_salary}} untuk {{full_name}}")
            .await
            .assert_invalid(&["body"]);
        template(&app, &budi, BODY).await.assert_redirect();
        // One name, one template.
        template(&app, &budi, BODY).await.assert_invalid(&["name"]);
    })
    .await;
}

#[laravel::test(app = create_with_provider)]
async fn pay_and_an_offers_last_day_are_only_filled_for_an_offer(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = hr(&app, &platform).await;
        let (_, employee) = employee(&app, &platform).await;
        // A template for offers is kept like any other.
        template(&app, &budi, "Gaji {{salary}} sampai {{offer_expires_on}}")
            .await
            .assert_redirect();
        let id = common::in_tenant("maju-jaya", async || {
            crate::domains::employees::records::DocumentTemplate::all()
                .await
                .unwrap()[0]
                .id
        })
        .await;

        let answer = budi
            .post(
                &app,
                format!("/employees/{employee}/signature-requests"),
                json!({ "template": id }),
            )
            .await;
        answer.assert_invalid_messages(&[("template", "Gaji"), ("template", "Batas jawaban offer")]);
        assert!(requests().await.is_empty());
    })
    .await;
}

#[laravel::test(app = create_with_provider)]
async fn hr_signs_and_sends_and_then_the_employee_signs(app: Application) {
    let _disk = laravel::storage::fake("local").unwrap();
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = hr(&app, &platform).await;
        let (sari, employee) = employee(&app, &platform).await;
        let id = draft(&app, &budi, employee).await;

        // Nothing is signed by anyone before HR has sent it.
        sari.get(&app, format!("/profile/signature-requests/{id}"))
            .await
            .assert_not_found();
        sari.post(
            &app,
            format!("/profile/signature-requests/{id}/signature"),
            json!({ "agreed": true }),
        )
        .await
        .assert_not_found();

        budi.post(&app, format!("/signature-requests/{id}/dispatch"), json!({}))
            .await
            .assert_redirect();
        assert_eq!(only_request().await.state, "sent");
        let bell = common::in_tenant("maju-jaya", async || InAppNotification::all().await.unwrap()).await;
        assert_eq!(bell.len(), 1);

        // Someone else's letter does not exist.
        budi.get(&app, format!("/profile/signature-requests/{id}"))
            .await
            .assert_not_found();
        let page = sari.get(&app, format!("/profile/signature-requests/{id}")).await;
        page.assert_ok();
        assert!(page.text().contains("Kontrak untuk Sari Wijaya sebagai Staf Gudang"));
        assert!(page.text().contains("2027-12-31") || page.text().contains("31-12-2027"));
        assert_eq!(only_request().await.state, "viewed");

        sari.post(&app, format!("/profile/signature-requests/{id}/signature"), json!({}))
            .await
            .assert_invalid(&["agreed"]);
        sari.post(
            &app,
            format!("/profile/signature-requests/{id}/signature"),
            json!({ "agreed": true }),
        )
        .await
        .assert_redirect();
        let kept = only_request().await;
        assert_eq!(kept.state, "signed");
        assert!(
            crate::testing::fixtures::workforce::told_to("sub-sari")
                .await
                .iter()
                .all(|(_, dealt)| *dealt),
            "what asked for the signature no longer waits"
        );
        assert_eq!(kept.hr_name.as_deref(), Some("Budi Santoso"));
        assert_eq!(kept.signer_name.as_deref(), Some("Sari Wijaya"));
        let document = kept.document_id.expect("the signed copy");
        let file = sari.get(&app, format!("/profile/documents/{document}")).await;
        file.assert_ok()
            .assert_header_contains("content-type", "application/pdf");
        assert!(file.text().contains("Sari Wijaya"));
        assert!(file.text().contains("Budi Santoso"));

        sari.post(
            &app,
            format!("/profile/signature-requests/{id}/signature"),
            json!({ "agreed": true }),
        )
        .await
        .assert_invalid(&["state"]);
        assert_eq!(documents().await, 1);
        let actions: Vec<String> = common::in_tenant("maju-jaya", async || AuditEvent::all().await.unwrap())
            .await
            .into_iter()
            .map(|event| event.action)
            .collect();
        for action in ["signature.requested", "signature.sent", "signature.signed"] {
            assert!(
                actions.iter().any(|kept| kept == action),
                "{action} is not in the audit"
            );
        }
    })
    .await;
}

#[laravel::test(app = create_with_provider)]
async fn a_value_the_record_lacks_stops_the_draft(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = hr(&app, &platform).await;
        let (_sari, employee) = employee(&app, &platform).await;
        common::in_tenant("maju-jaya", async || {
            update!(Employee::query().filter(Employee::id.eq(employee)) { position: None::<String> })
                .await
                .unwrap();
        })
        .await;
        template(&app, &budi, BODY).await.assert_redirect();
        let template = common::in_tenant("maju-jaya", async || {
            crate::domains::employees::records::DocumentTemplate::all()
                .await
                .unwrap()[0]
                .id
        })
        .await;

        budi.post(
            &app,
            format!("/employees/{employee}/signature-requests"),
            json!({ "template": template }),
        )
        .await
        .assert_invalid(&["template"]);

        assert!(requests().await.is_empty());
    })
    .await;
}

#[laravel::test(app = create_with_provider)]
async fn a_refusal_needs_a_reason_and_shows_up_to_be_followed_up(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = hr(&app, &platform).await;
        let (sari, employee) = employee(&app, &platform).await;
        let id = sent(&app, &budi, employee).await;

        sari.post(&app, format!("/profile/signature-requests/{id}/refusal"), json!({}))
            .await
            .assert_invalid(&["reason"]);
        sari.post(
            &app,
            format!("/profile/signature-requests/{id}/refusal"),
            json!({ "reason": "Tanggal mulai salah" }),
        )
        .await
        .assert_redirect();

        assert_eq!(only_request().await.state, "declined");
        assert_eq!(documents().await, 0);
        let page = budi.get(&app, "/employee-reconciliations").await;
        page.assert_ok();
        assert!(page.text().contains("Tanggal mulai salah"));
    })
    .await;
}

/// What the provider posts, signed as it signs: the time, the event's id and the body.
async fn report(app: &Application, event_id: &str, body: &Value, secret: &str, at: i64) -> TestResponse {
    let body = body.to_string();
    let signature = hmac_hex(secret, format!("{at}.{event_id}.{body}").as_bytes());

    app.post(WEBHOOK)
        .header("content-type", "application/json")
        .header("x-event-id", event_id)
        .header("x-provider-timestamp", at.to_string())
        .header("x-provider-signature", signature)
        .body(body)
        .await
}

/// Where the inbox got with one event, and what the signature records made of it.
async fn outcome(event_id: &str) -> String {
    common::in_tenant("maju-jaya", async || {
        laravel::db::query!(
            "SELECT status || ' ' || coalesce(result, '-') FROM inbox_events WHERE event_id = {event_id}"
        )
        .scalar::<String>()
        .await
        .unwrap()
        .expect("an inbox row")
    })
    .await
}

async fn audited(action: &str) -> usize {
    common::in_tenant("maju-jaya", async || AuditEvent::all().await.unwrap())
        .await
        .into_iter()
        .filter(|event| event.action == action)
        .count()
}

#[laravel::test(app = create_with_provider)]
async fn the_provider_is_believed_only_when_it_signs_what_it_says(app: Application) {
    let _disk = laravel::storage::fake("local").unwrap();
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = hr(&app, &platform).await;
        let (_sari, employee) = employee(&app, &platform).await;
        sent(&app, &budi, employee).await;
        let reference = only_request().await.provider_reference.unwrap();
        let signed = json!({ "tenant": tenant_id("maju-jaya"), "reference": reference, "event": "signed" });
        let now = laravel::now().timestamp().as_second();

        report(&app, "evt-1", &signed, "kunci-yang-salah-sama-sekali", now)
            .await
            .assert_status(401);
        report(&app, "evt-1", &signed, SECRET, now - 3600)
            .await
            .assert_status(401);
        assert_eq!(only_request().await.state, "sent");

        let nowhere = json!({ "tenant": "tidak-ada", "reference": reference, "event": "signed" });
        report(&app, "evt-0", &nowhere, SECRET, now).await.assert_status(404);
        // Whether anybody knows the reference is only found out afterwards, and it is tried again.
        let mut unknown = signed.clone();
        unknown["reference"] = json!("sim-tidak-ada");
        report(&app, "evt-0", &unknown, SECRET, now).await.assert_status(202);
        assert_eq!(outcome("evt-0").await, "failed -");

        report(&app, "evt-1", &signed, SECRET, now)
            .await
            .assert_status(202)
            .assert_json(json!({ "status": "accepted" }));
        assert_eq!(outcome("evt-1").await, "processed applied");
        report(&app, "evt-1", &signed, SECRET, now)
            .await
            .assert_ok()
            .assert_json(json!({ "status": "duplicate" }));
        // A refusal that arrives after the signature changes nothing.
        let mut declined = signed.clone();
        declined["event"] = json!("declined");
        report(&app, "evt-2", &declined, SECRET, now).await.assert_status(202);
        assert_eq!(outcome("evt-2").await, "processed ignored");

        assert_eq!(only_request().await.state, "signed");
        assert_eq!(documents().await, 1);
    })
    .await;
}

#[laravel::test(app = create_with_provider)]
async fn processing_applies_esign_status_exactly_once(app: Application) {
    let _disk = laravel::storage::fake("local").unwrap();
    let platform = platform();
    let _fake = platform.serve();
    let budi = hr(&app, &platform).await;
    let (_sari, employee) = employee(&app, &platform).await;
    sent(&app, &budi, employee).await;
    let reference = only_request().await.provider_reference.unwrap();
    let signed = json!({ "tenant": tenant_id("maju-jaya"), "reference": reference, "event": "signed" });
    let _queue = laravel::queue::fake();

    report(&app, "evt-1", &signed, SECRET, laravel::now().timestamp().as_second())
        .await
        .assert_status(202);
    assert_eq!(only_request().await.state, "sent");
    assert_eq!(documents().await, 0);

    app.command("integrations:process-inbox").await.assert_successful();

    assert_eq!(only_request().await.state, "signed");
    assert_eq!(outcome("evt-1").await, "processed applied");
    assert_eq!((documents().await, audited("signature.signed").await), (1, 1));

    // As after a run that stopped between doing the work and writing down that it had.
    common::in_tenant("maju-jaya", async || {
        laravel::db::query!("UPDATE inbox_events SET status = 'processing', next_attempt_at = NULL, result = NULL")
            .update()
            .await
            .unwrap();
    })
    .await;
    app.command("integrations:process-inbox").await.assert_successful();

    assert_eq!(outcome("evt-1").await, "processed duplicate");
    assert_eq!((documents().await, audited("signature.signed").await), (1, 1));
}

#[laravel::test(app = create_with_provider)]
async fn a_refusal_from_the_provider_keeps_500_characters_of_its_reason(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    let budi = hr(&app, &platform).await;
    let (_sari, employee) = employee(&app, &platform).await;
    sent(&app, &budi, employee).await;
    let reference = only_request().await.provider_reference.unwrap();
    let declined = json!({
        "tenant": tenant_id("maju-jaya"),
        "reference": reference,
        "event": "declined",
        "reason": "é".repeat(600),
    });

    report(&app, "evt-1", &declined, SECRET, laravel::now().timestamp().as_second())
        .await
        .assert_status(202);

    let letter = only_request().await;
    assert_eq!(letter.state, "declined");
    assert_eq!(letter.decline_reason, Some("é".repeat(500)));
    assert_eq!(outcome("evt-1").await, "processed applied");
}

#[laravel::test(app = create_with_provider)]
async fn a_draft_can_be_thrown_away_and_a_sent_letter_cannot(app: Application) {
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = hr(&app, &platform).await;
        let (_sari, employee) = employee(&app, &platform).await;
        let id = sent(&app, &budi, employee).await;
        let discard = |id: u64| {
            app.delete(format!("/signature-requests/{id}"))
                .with_cookies_from(&budi.0)
                .json(json!({ "tenant": tenant_id("maju-jaya") }))
        };

        discard(id).await.assert_invalid(&["state"]);
        assert_eq!(requests().await.len(), 1);
    })
    .await;
}

fn create_without_provider() -> Application {
    configure(&FakePlatform::new()).create()
}

#[laravel::test(app = create_without_provider)]
async fn without_a_provider_secret_there_is_no_webhook(app: Application) {
    let body = json!({ "tenant": tenant_id("maju-jaya"), "reference": "sim-1", "event": "signed" });

    report(&app, "evt-1", &body, SECRET, laravel::now().timestamp().as_second())
        .await
        .assert_not_found();
}

/// HR limited to one branch can't throw away a letter drafted for someone of another.
#[laravel::test(app = create_with_provider)]
async fn a_draft_of_someone_outside_ones_branches_cannot_be_thrown_away(app: Application) {
    let _disk = laravel::storage::fake("local").unwrap();
    let branch = common::add_branch("maju-jaya", "Maju", "Bandung", false);
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = hr(&app, &platform).await;
        let (_, employee) = employee(&app, &platform).await;
        let id = draft(&app, &budi, employee).await;
        let user = User::first_where(User::sub.eq("sub-budi")).await.unwrap().unwrap();
        let scope = TenantScope::of(&local_tenant().await);
        crate::shared::tenancy::branch_access::save(scope, user.id, &[branch])
            .await
            .unwrap();

        budi.delete(&app, format!("/signature-requests/{id}"))
            .await
            .assert_not_found();
        assert_eq!(requests().await.len(), 1);
    })
    .await;
}

/// Two reports about one letter at once: the one that comes second files nothing.
#[laravel::test(app = create_with_provider)]
async fn a_report_that_loses_the_race_leaves_no_copy_behind(app: Application) {
    let _disk = laravel::storage::fake("local").unwrap();
    common::in_tenant("maju-jaya", async || {
        let platform = platform();
        let _fake = platform.serve();
        let budi = hr(&app, &platform).await;
        let (_, employee) = employee(&app, &platform).await;
        let id = sent(&app, &budi, employee).await;
        let tenant = local_tenant().await;
        let ports = ports();
        let person = browse_employees::find(&ports, TenantScope::of(&tenant), employee)
            .await
            .unwrap();
        let read_before = manage_signatures::own(&ports, TenantScope::of(&tenant), &person, id)
            .await
            .unwrap()
            .unwrap();
        let signed = |event: &str| Report {
            event_id: event.to_owned(),
            report: SignatureReport::Signed,
            reason: None,
        };

        let first = manage_signatures::receive(&ports, &tenant, None, &read_before, signed("ev-1"))
            .await
            .unwrap();
        let second = manage_signatures::receive(&ports, &tenant, None, &read_before, signed("ev-2"))
            .await
            .unwrap();

        assert_eq!((first, second), (Applied::Done, Applied::Ignored));
        let files: Vec<String> = laravel::storage::disk("local")
            .unwrap()
            .all_files("tenants")
            .try_collect()
            .await
            .unwrap();
        assert_eq!((documents().await, files.len()), (1, 1), "{files:?}");
    })
    .await;
}
