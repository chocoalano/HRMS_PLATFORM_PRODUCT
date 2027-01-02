//! The second channel: what is emailed, once, and what becomes of an email that can't go.

use laravel::mail;
use laravel::model::update;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sso_sas::testing::FakePlatform;

use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::notifications::{self, Delivery, InAppNotification, Notice, NotificationEmail};
use crate::shared::tenancy::TenantContext;
use crate::testing::fixtures::api::{body, get, put};
use crate::testing::fixtures::workforce::{Person, SELF, joins, tenant};
use crate::testing::fixtures::{self as common, bearers, create, platform};

const HR: [&str; 2] = [permission::SELF_VIEW, permission::NOTIFICATIONS_MANAGE];

async fn budi(app: &Application, platform: &FakePlatform) -> Person {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    joins(platform, "sub-budi", "Budi Santoso");

    Person::with(app, platform, "sub-budi", &SELF).await
}

async fn tell(sub: &str, key: &str, title: &str, link: &str) {
    common::in_tenant("maju-jaya", async || {
        let notice = Notice {
            key,
            title,
            link: Some(link),
        };
        notifications::deliver(&tenant().await, sub, &notice).await.unwrap();
    })
    .await;
}

async fn delivery(key: &str) -> Delivery {
    common::in_tenant("maju-jaya", async || {
        let notice = InAppNotification::query()
            .filter(InAppNotification::key.eq(key))
            .sole()
            .await
            .unwrap();

        Delivery::query()
            .filter(Delivery::notification_id.eq(notice.id))
            .sole()
            .await
            .unwrap()
    })
    .await
}

async fn address_of(sub: &str, email: &str) {
    update!(User::query().filter(User::sub.eq(sub)) {
        email: email.to_owned(),
    })
    .await
    .unwrap();
}

async fn send(app: &Application) {
    app.command("notifications:email").await.assert_successful();
}

async fn page(app: &Application, who: &Person, prop: &str) -> Value {
    who.get(app, "/notifications")
        .await
        .assert_ok()
        .assert_inertia()
        .prop(prop)
        .cloned()
        .unwrap_or(Value::Null)
}

#[laravel::test(app = create)]
async fn a_notice_is_emailed_once(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    budi(&app, &platform).await;
    let mail = mail::fake();
    let title = "Cuti Andi menunggu persetujuan Anda";

    tell("sub-budi", "approval:1:1", title, "/approvals").await;
    tell("sub-budi", "approval:1:1", title, "/approvals").await;
    assert_eq!(delivery("approval:1:1").await.status, "queued");
    send(&app).await;
    send(&app).await;

    mail.assert_sent_times::<NotificationEmail>(1);
    mail.assert_sent_where::<NotificationEmail>(|sent| {
        sent.has_to("sub-budi@example.test")
            && sent.subject() == title
            && sent.html().is_some_and(|html| html.contains("approvals"))
    });
    let kept = delivery("approval:1:1").await;
    assert_eq!(kept.status, "sent");
    assert!(kept.sent_at.is_some());
}

#[laravel::test(app = common::renamed)]
async fn the_link_in_the_email_names_the_application_as_configured(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    budi(&app, &platform).await;
    let mail = mail::fake();

    tell("sub-budi", "approval:1:1", "Cuti Andi", "/approvals").await;
    send(&app).await;

    mail.assert_sent_where::<NotificationEmail>(|sent| {
        sent.html()
            .is_some_and(|html| html.contains("Buka di Acme") && !html.contains("HRMS"))
    });
}

/// Lets another run send everything else the moment this one has sent its first, as happens when a
/// batch outlasts the lock that keeps one sender at a time.
fn another_run_sends_the_rest() {
    let context = TenantContext::of(common::tenant_id("maju-jaya")).expect("a test tenant");
    let mut url = crate::testing::server();
    url.set_path(context.database());
    let script = r"
CREATE FUNCTION hrms.another_run() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF pg_trigger_depth() = 1 THEN
        UPDATE hrms.notification_deliveries SET status = 'sent' WHERE id <> NEW.id AND status = 'queued';
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER another_run AFTER UPDATE ON hrms.notification_deliveries
    FOR EACH ROW WHEN (NEW.status = 'sent') EXECUTE FUNCTION hrms.another_run();";

    crate::testing::psql(&url, script).expect("the trigger is in place");
}

#[laravel::test(app = create)]
async fn a_notice_another_run_has_sent_meanwhile_is_not_sent_again(app: Application) {
    another_run_sends_the_rest();
    let platform = platform();
    let _web = platform.serve();
    budi(&app, &platform).await;
    let mail = mail::fake();
    tell("sub-budi", "approval:1:1", "Menunggu Anda", "/approvals").await;
    tell("sub-budi", "approval:2:1", "Menunggu Anda juga", "/approvals").await;

    send(&app).await;

    mail.assert_sent_times::<NotificationEmail>(1);
    assert_eq!(delivery("approval:2:1").await.status, "sent");
}

#[laravel::test(app = create)]
async fn what_is_not_wanted_is_held_back(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let budi = budi(&app, &platform).await;
    joins(&platform, "sub-citra", "Citra Dewi");
    let citra = Person::with(&app, &platform, "sub-citra", &SELF).await;
    let mail = mail::fake();

    citra
        .put(&app, "/notification-preferences", json!({ "email": false }))
        .await
        .assert_redirect();
    assert_eq!(page(&app, &citra, "email").await, json!(false));
    assert_eq!(page(&app, &budi, "email").await, json!(true));
    // Only who keeps the settings sees them.
    assert_eq!(page(&app, &budi, "company").await, Value::Null);

    tell("sub-budi", "attendance:1", "Anda belum absen", "/attendance").await;
    tell("sub-budi", "announcement:1:v1", "Pengumuman: Libur", "/announcements").await;
    common::in_tenant("maju-jaya", async || {
        notifications::seen(&tenant().await, "sub-budi", "announcement:1:v1")
            .await
            .unwrap();
    })
    .await;
    tell("sub-citra", "approval:2:1", "Menunggu Anda", "/approvals").await;
    tell("sub-hantu", "approval:3:1", "Menunggu Anda juga", "/approvals").await;
    send(&app).await;

    mail.assert_nothing_sent();
    for (key, reason) in [
        ("attendance:1", "Jenis ini tidak diemailkan."),
        ("announcement:1:v1", "Sudah dibaca di aplikasi."),
        ("approval:2:1", "Dimatikan oleh penerima."),
        ("approval:3:1", "Akun tidak aktif atau tanpa email."),
    ] {
        let held = delivery(key).await;
        assert_eq!(held.status, "suppressed", "{key}");
        assert_eq!(held.last_error.as_deref(), Some(reason), "{key}");
    }
}

#[laravel::test(app = create)]
async fn a_send_that_fails_is_tried_again_then_waits_for_hr(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let budi = budi(&app, &platform).await;
    let sari = Person::with(&app, &platform, "sub-sari", &HR).await;
    let mail = mail::fake();
    address_of("sub-budi", "bukan alamat").await;

    tell("sub-budi", "approval:1:1", "Menunggu Anda", "/approvals").await;
    send(&app).await;
    let first = delivery("approval:1:1").await;
    assert_eq!((first.status.as_str(), first.attempts), ("queued", 1));
    // Not before its time.
    send(&app).await;
    assert_eq!(delivery("approval:1:1").await.attempts, 1);
    for minutes in [10, 20, 30, 40] {
        app.travel_to(format!("2026-12-14T02:{minutes}:00Z").parse::<Timestamp>().unwrap());
        send(&app).await;
    }
    let given_up = delivery("approval:1:1").await;
    assert_eq!((given_up.status.as_str(), given_up.attempts), ("failed", 5));
    mail.assert_nothing_sent();

    let company = page(&app, &sari, "company").await;
    assert_eq!(company["failed"][0]["name"], "Budi Santoso");
    assert_eq!(company["failed"][0]["title"], "Menunggu Anda");
    let retry = format!("/notification-deliveries/{}/retry", given_up.id);
    budi.post(&app, &retry, json!({})).await.assert_status(403);
    address_of("sub-budi", "sub-budi@example.test").await;
    sari.post(&app, &retry, json!({})).await.assert_redirect();
    send(&app).await;

    assert_eq!(delivery("approval:1:1").await.status, "sent");
    mail.assert_sent_times::<NotificationEmail>(1);
}

#[laravel::test(app = create)]
async fn hr_chooses_what_is_emailed_and_how_it_ends(app: Application) {
    let platform = platform();
    let _web = platform.serve();
    let budi = budi(&app, &platform).await;
    let sari = Person::with(&app, &platform, "sub-sari", &HR).await;
    let mail = mail::fake();
    let chosen = json!({ "kinds": ["attendance"], "closing": "Salam, Tim HR" });

    budi.put(&app, "/notification-settings", chosen.clone())
        .await
        .assert_status(403);
    sari.put(&app, "/notification-settings", json!({ "kinds": ["semua"] }))
        .await
        .assert_redirect_back_with_errors(&["kinds"]);
    sari.put(&app, "/notification-settings", chosen).await.assert_redirect();
    let company = page(&app, &sari, "company").await;
    assert_eq!(company["kinds"], json!(["attendance"]));
    assert_eq!(company["closing"], "Salam, Tim HR");

    tell("sub-budi", "attendance:1", "Anda belum absen", "/attendance").await;
    tell("sub-budi", "approval:1:1", "Menunggu Anda", "/approvals").await;
    send(&app).await;

    mail.assert_sent_times::<NotificationEmail>(1);
    mail.assert_sent_where::<NotificationEmail>(|sent| {
        sent.subject() == "Anda belum absen" && sent.html().is_some_and(|html| html.contains("Salam, Tim HR"))
    });
    assert_eq!(delivery("approval:1:1").await.status, "suppressed");
    let stats = page(&app, &sari, "company").await["stats"].clone();
    assert_eq!(
        stats,
        json!({ "notices": 2, "read": 0, "queued": 0, "sent": 1, "failed": 0, "suppressed": 1 })
    );
}

#[laravel::test(app = create)]
async fn the_phone_turns_a_persons_email_off(app: Application) {
    let platform = platform();
    let web = platform.serve();
    budi(&app, &platform).await;
    drop(web);
    let _api = bearers();
    let path = "/notification-preferences";

    let before = get(&app, "sub-budi", path).await;
    before.assert_ok();
    assert_eq!(body(&before)["data"]["email"], json!(true));
    put(&app, "sub-budi", path, "mati", json!({ "email": false }))
        .await
        .assert_ok();
    let after = get(&app, "sub-budi", path).await;
    assert_eq!(body(&after)["data"]["email"], json!(false));
}

#[laravel::test(app = create)]
async fn a_company_words_its_emails_and_marks_what_matters(app: Application) {
    let platform = platform();
    joins(&platform, "sub-sari", "Sari Wulandari");
    let web = platform.serve();
    let budi = budi(&app, &platform).await;
    let sari = Person::with(&app, &platform, "sub-sari", &HR).await;
    let mail = mail::fake();
    let company_name = common::in_tenant("maju-jaya", async || tenant().await.name).await;
    let template = json!({
        "important": true,
        "subject": "{perusahaan}: {judul}",
        "intro": "Mohon segera ditindaklanjuti, {nama}.",
    });

    budi.put(&app, "/notification-templates/approvals", template.clone())
        .await
        .assert_forbidden();
    sari.put(&app, "/notification-templates/rahasia", template.clone())
        .await
        .assert_redirect_back_with_errors(&["kind"]);
    sari.put(
        &app,
        "/notification-templates/approvals",
        json!({ "important": true, "subject": "x".repeat(201) }),
    )
    .await
    .assert_redirect_back_with_errors(&["subject"]);
    sari.put(&app, "/notification-templates/approvals", template)
        .await
        .assert_redirect_back_without_errors();
    let kept = page(&app, &sari, "company").await["templates"].clone();
    assert_eq!(
        kept[0],
        json!({
            "kind": "approvals",
            "important": true,
            "subject": "{perusahaan}: {judul}",
            "intro": "Mohon segera ditindaklanjuti, {nama}.",
        })
    );
    assert_eq!(
        kept[1],
        json!({ "kind": "decisions", "important": false, "subject": null, "intro": null })
    );

    tell("sub-budi", "approval:1:1", "Cuti Andi menunggu", "/approvals").await;
    tell("sub-budi", "announcement:1:v1", "Pengumuman: Libur", "/announcements").await;
    send(&app).await;

    let subject = format!("[Penting] {company_name}: Cuti Andi menunggu");
    mail.assert_sent_where::<NotificationEmail>(|sent| {
        sent.subject() == subject
            && sent
                .html()
                .is_some_and(|html| html.contains("Mohon segera ditindaklanjuti, Budi Santoso."))
    });
    mail.assert_sent_where::<NotificationEmail>(|sent| sent.subject() == "Pengumuman: Libur");

    let listed = page(&app, &budi, "notifications").await["data"].clone();
    let important: Vec<bool> = listed
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["important"].as_bool().unwrap())
        .collect();
    // The latest first: the announcement, then the approval.
    assert_eq!(important, [false, true]);

    drop(web);
    let _api = bearers();
    let answer = get(&app, "sub-budi", "/notifications").await;
    assert_eq!(body(&answer)["data"]["notifications"][1]["important"], true);
}
