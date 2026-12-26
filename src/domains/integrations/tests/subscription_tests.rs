//! Registering a receiver for a tenant's events: what may be asked for, where the secret may be, who
//! may do it, and what is written down about it.

use std::collections::HashMap;

use laravel::db::Json;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::json;

use crate::domains::integrations::application::ports::{Variables, WebhookPorts};
use crate::domains::integrations::delivery::http::responses::SubscriptionView;
use crate::domains::integrations::domain::patterns::{Coverage, coverage, matches, tidy};
use crate::domains::integrations::domain::repositories::{SubscriptionRepository, WebhookRepository};
use crate::domains::integrations::domain::secret_ref::{SecretRef, SecretRefusal};
use crate::domains::integrations::domain::subscription::NewSubscription;
use crate::domains::integrations::domain::webhook_delivery::NewWebhook;
use crate::domains::integrations::infrastructure::process_variables::ProcessVariables;
use crate::domains::integrations::infrastructure::records::IntegrationSubscription;
use crate::domains::integrations::{
    Subscription, SubscriptionChange, SubscriptionDraft, SubscriptionRefusal, UrlRefusal, deliver_webhooks,
    manage_subscriptions, webhook_ports_with,
};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::{Person, tenant};
use crate::testing::fixtures::{create, in_tenant, platform};

pub const SECRET: &str = "rahasia-langganan-webhook-000001";
pub const OTHER_SECRET: &str = "rahasia-langganan-webhook-000002";
pub const FROM_ENV: &str = "rahasia-dari-lingkungan-00000001";
pub const URL_A: &str = "https://penerima-a.example.test/hook";
pub const URL_B: &str = "https://penerima-b.example.test/hook";

/// What the variables of the company in these tests begin with: the platform's id of `maju-jaya`,
/// `6f1c2a52-8d0e-4c1b-9a57-3e0d1b7a4c11`, in capitals and without the hyphens.
pub const OWN: &str = "HRMS_INTEGRATION_6F1C2A528D0E4C1B9A573E0D1B7A4C11_";
/// The same for `sentosa`, `b2e49d7c-51f3-4a86-8c2d-70a1f5e9d322`.
pub const THEIRS: &str = "HRMS_INTEGRATION_B2E49D7C51F34A868C2D70A1F5E9D322_";

/// The variables the process has: one for this company, and one of another company that is just as set.
pub fn variables() -> HashMap<String, String> {
    HashMap::from([
        (format!("{OWN}ERP"), FROM_ENV.to_owned()),
        (format!("{THEIRS}ERP"), OTHER_SECRET.to_owned()),
        // How it was named before there was a prefix per company.
        ("HRMS_INTEGRATION_ERP".to_owned(), FROM_ENV.to_owned()),
    ])
}

/// Monday 14 December 2026, a company with Sari who manages the integrations and Budi who does not.
pub async fn office(app: &Application) {
    app.travel_to("2026-12-14T02:00:00Z".parse::<Timestamp>().unwrap());
    let platform = platform();
    let _web = platform.serve();
    Person::with(
        app,
        &platform,
        "sub-sari",
        &[permission::INTEGRATIONS_MANAGE, permission::SELF_VIEW],
    )
    .await;
    Person::with(app, &platform, "sub-budi", &[permission::SELF_VIEW]).await;
}

pub async fn person(sub: &str) -> User {
    User::first_where(User::sub.eq(sub.to_owned())).await.unwrap().unwrap()
}

pub fn draft(url: &str, patterns: &[&str], secret: &str) -> SubscriptionDraft {
    SubscriptionDraft {
        name: "Gudang data".to_owned(),
        url: url.to_owned(),
        patterns: patterns.iter().map(|pattern| (*pattern).to_owned()).collect(),
        everything: false,
        secret: secret.to_owned(),
    }
}

fn change(url: &str, patterns: &[&str]) -> SubscriptionChange {
    SubscriptionChange {
        name: "Gudang data".to_owned(),
        url: url.to_owned(),
        patterns: patterns.iter().map(|pattern| (*pattern).to_owned()).collect(),
        everything: false,
    }
}

type Answer = Result<Subscription, SubscriptionRefusal>;

/// Sari registers, with the variables of `variables()` set.
pub async fn register_as(sub: &str, strict: bool, draft: SubscriptionDraft) -> Answer {
    in_tenant("maju-jaya", async || {
        let (tenant, actor) = (tenant().await, person(sub).await);
        manage_subscriptions::create(&webhook_ports_with(strict, variables()), &tenant, &actor, draft)
            .await
            .unwrap()
    })
    .await
}

pub async fn register(url: &str, patterns: &[&str]) -> Subscription {
    register_as("sub-sari", false, draft(url, patterns, SECRET))
        .await
        .expect("registered")
}

pub async fn switch(id: u64, active: bool) -> Answer {
    in_tenant("maju-jaya", async || {
        let (tenant, actor) = (tenant().await, person("sub-sari").await);
        manage_subscriptions::set_active(&webhook_ports_with(false, variables()), &tenant, &actor, id, active)
            .await
            .unwrap()
    })
    .await
}

pub async fn rotate(id: u64, secret: &str) -> Answer {
    let secret = secret.to_owned();
    in_tenant("maju-jaya", async || {
        let (tenant, actor) = (tenant().await, person("sub-sari").await);
        manage_subscriptions::rotate_secret(&webhook_ports_with(false, variables()), &tenant, &actor, id, secret)
            .await
            .unwrap()
    })
    .await
}

async fn edit(id: u64, strict: bool, change: SubscriptionChange) -> Answer {
    in_tenant("maju-jaya", async || {
        let (tenant, actor) = (tenant().await, person("sub-sari").await);
        manage_subscriptions::update(&webhook_ports_with(strict, variables()), &tenant, &actor, id, change)
            .await
            .unwrap()
    })
    .await
}

async fn listed() -> Vec<Subscription> {
    in_tenant("maju-jaya", async || {
        let (tenant, actor) = (tenant().await, person("sub-sari").await);
        manage_subscriptions::list(&webhook_ports_with(false, variables()), &tenant, &actor)
            .await
            .unwrap()
            .expect("allowed")
    })
    .await
}

pub async fn audits(prefix: &str) -> Vec<AuditEvent> {
    in_tenant("maju-jaya", async || {
        AuditEvent::query()
            .order_by(AuditEvent::id.asc())
            .get()
            .await
            .unwrap()
            .into_iter()
            .filter(|row| row.action.starts_with(prefix))
            .collect()
    })
    .await
}

#[test]
fn pattern_matching() {
    let created = "hrms.employee.created.v1";
    assert!(matches("*", created));
    assert!(matches(created, created));
    assert!(!matches(created, "hrms.employee.created.v2"));
    assert!(!matches(created, "hrms.employee.created.v11"));
    assert!(matches("hrms.employee.*", created));
    assert!(matches("hrms.employee.*", "hrms.employee.created.v2"));
    // One part and its version, no more: a dot is never crossed, nor a longer domain name taken.
    for name in [
        "hrms.employee.document.added.v1",
        "hrms.employee.v1",
        "hrms.employees.created.v1",
        "hrms.employee_x.created.v1",
        "hrms.payroll.cutoff_exported.v1",
        "hrms.employee.created",
    ] {
        assert!(!matches("hrms.employee.*", name), "{name}");
    }
    assert!(!matches("hrms.*", created));
    assert!(!matches("hrms.employee.created.*", created));
    assert!(!matches("hrms.employee", created));
    assert!(!matches("", created));
}

#[test]
fn an_event_that_a_newer_version_replaces_is_left_out_of_the_wide_patterns() {
    let old = "hrms.payroll.cutoff_reopened.v1";
    let new = "hrms.payroll.cutoff_reopened.v2";
    // Nothing replaces the others, so they still match as they did.
    assert!(matches("*", "hrms.payroll.cutoff_locked.v1"));
    assert!(matches("hrms.payroll.*", "hrms.payroll.cutoff_locked.v1"));
    // The old one is sent only to a pattern that says its name.
    assert!(!matches("*", old));
    assert!(!matches("hrms.payroll.*", old));
    assert!(matches(old, old));
    assert!(matches("*", new));
    assert!(matches("hrms.payroll.*", new));
    assert!(matches(new, new));
    // A pattern that names it is still a pattern of the catalog.
    assert_eq!(tidy(&owned(&[old])), Some(owned(&[old])));
    assert_eq!(tidy(&owned(&["hrms.payroll.*"])), Some(owned(&["hrms.payroll.*"])));
}

fn owned(patterns: &[&str]) -> Vec<String> {
    patterns.iter().map(|pattern| (*pattern).to_owned()).collect()
}

#[test]
fn only_patterns_that_ask_for_an_event_are_kept() {
    assert_eq!(
        tidy(&owned(&[
            " hrms.employee.* ",
            "hrms.employee.*",
            "hrms.employee.created.v1"
        ])),
        Some(owned(&["hrms.employee.*", "hrms.employee.created.v1"]))
    );
    assert_eq!(tidy(&owned(&["*"])), Some(owned(&["*"])));
    for wrong in [
        &[][..],
        &[""],
        &["hrms.nothing.*"],
        &["hrms.*"],
        &["hrms.employee.createdx.v1"],
        &["hrms.employee.created.v9"],
        &["hrms.employee.*", "salah"],
    ] {
        assert_eq!(tidy(&owned(wrong)), None, "{wrong:?}");
    }
    let many: Vec<&str> = crate::shared::events::catalog::EVENTS
        .iter()
        .map(|entry| entry.name)
        .take(21)
        .collect();
    assert_eq!(tidy(&owned(&many[..20])).map(|kept| kept.len()), Some(20));
    assert_eq!(tidy(&owned(&many)), None);
}

#[test]
fn what_patterns_send_away_is_named() {
    let all = coverage(&owned(&["*"]));
    assert_eq!(all.classes, vec!["financial", "operational", "personal"]);
    // Everything and the whole domain no longer carry the old event with its text; naming it does.
    assert!(all.free_text.is_empty());
    assert_eq!(
        coverage(&owned(&["hrms.payroll.cutoff_reopened.v1"])).free_text,
        vec!["hrms.payroll.cutoff_reopened.v1"]
    );
    assert_eq!(
        coverage(&owned(&["hrms.employee.*"])),
        Coverage {
            classes: vec!["personal"],
            free_text: Vec::new(),
        }
    );
    assert!(coverage(&owned(&["hrms.payroll.*"])).free_text.is_empty());
}

#[test]
fn the_prefix_of_a_company_is_made_of_its_platform_id() {
    use crate::domains::integrations::tenant_prefix;

    assert_eq!(tenant_prefix("6f1c2a52-8d0e-4c1b-9a57-3e0d1b7a4c11"), OWN);
    assert_eq!(tenant_prefix("6F1C2A52-8D0E-4C1B-9A57-3E0D1B7A4C11"), OWN);
    assert_eq!(tenant_prefix("b2e49d7c-51f3-4a86-8c2d-70a1f5e9d322"), THEIRS);
    // Capitals, digits and underscores only, one length, and nothing of a name or a slug.
    for prefix in [OWN, THEIRS] {
        assert_eq!(prefix.len(), "HRMS_INTEGRATION_".len() + 32 + 1);
        assert!(
            prefix
                .bytes()
                .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
        );
    }
    // Two ids that differ only where a hyphen was turned into an underscore, or the other way, are two prefixes.
    assert_ne!(
        tenant_prefix("00000000-0000-4000-8000-00000000000a"),
        tenant_prefix("00000000-0000-4000-8000-00000000000b")
    );
    // What is not a platform id has no prefix, and so no variable.
    for wrong in [
        "",
        "maju-jaya",
        "6f1c2a528d0e4c1b9a573e0d1b7a4c11",
        "6f1c2a52_8d0e_4c1b_9a57_3e0d1b7a4c11",
        "zzzzzzzz-8d0e-4c1b-9a57-3e0d1b7a4c11",
    ] {
        assert_eq!(tenant_prefix(wrong), "", "{wrong}");
    }
    assert_eq!(
        SecretRef::parse("env:HRMS_INTEGRATION__ERP", ""),
        Err(SecretRefusal::EnvName)
    );
}

#[test]
fn env_secret_must_start_with_the_prefix_of_the_company() {
    let mine = |name: &str| format!("env:{OWN}{name}");
    for name in [
        "env:APP_KEY".to_owned(),
        "env:HRMS_WEBHOOK_SECRET".to_owned(),
        // The old shape, with no company in it, and the shape of another company.
        "env:HRMS_INTEGRATION_ERP".to_owned(),
        format!("env:{THEIRS}ERP"),
        format!("env:{THEIRS}"),
        "env:HRMS_INTEGRATION_".to_owned(),
        // Its own, and not well formed.
        format!("env:{OWN}"),
        mine("erp"),
        mine("ERP=x"),
        mine("ERP APP_KEY"),
        format!("env: {OWN}ERP"),
        // The token alone, or the prefix cut short, is not the prefix.
        format!("env:{}ERP", OWN.trim_end_matches('_')),
        format!("env:{}ERP", &OWN[..OWN.len() - 3]),
        "env:".to_owned(),
    ] {
        assert_eq!(SecretRef::parse(&name, OWN), Err(SecretRefusal::EnvName), "{name}");
    }
    assert_eq!(
        SecretRef::parse(&format!(" {} ", mine("ERP")), OWN),
        Ok(SecretRef::Env(format!("{OWN}ERP")))
    );
    assert!(SecretRef::parse(&mine("ERP_2026"), OWN).is_ok());
    // The same text is the other company's, and not ours, the other way round.
    assert_eq!(
        SecretRef::parse(&format!("env:{THEIRS}ERP"), THEIRS),
        Ok(SecretRef::Env(format!("{THEIRS}ERP")))
    );
    assert_eq!(SecretRef::parse(&mine("ERP"), THEIRS), Err(SecretRefusal::EnvName));
    let long = format!("env:{OWN}{}", "A".repeat(100));
    assert_eq!(SecretRef::parse(&long, OWN), Err(SecretRefusal::EnvName));

    let value = |text: &'static str| move |_: &str| Some(text.to_owned());
    let named = SecretRef::Env(format!("{OWN}ERP"));
    assert_eq!(named.resolve(OWN, |_| None), Err(SecretRefusal::EnvMissing));
    assert_eq!(
        named.resolve(OWN, value("12345678901234567890123")),
        Err(SecretRefusal::Weak)
    );
    assert_eq!(
        named.resolve(OWN, value(" 123456789012345678901234 ")),
        Ok("123456789012345678901234".to_owned())
    );
    // A row that names something else is not read, however it got there, and the process is not even asked.
    for name in [
        "APP_KEY".to_owned(),
        "HRMS_INTEGRATION_".to_owned(),
        "HRMS_INTEGRATION_ERP".to_owned(),
        format!("{THEIRS}ERP"),
        OWN.to_owned(),
    ] {
        let other = SecretRef::Env(name.clone());
        let asked = std::cell::Cell::new(false);
        let found = other.resolve(OWN, |_| {
            asked.set(true);
            Some(SECRET.to_owned())
        });
        assert_eq!(found, Err(SecretRefusal::EnvName), "{name}");
        assert!(!asked.get(), "{name} was read");
    }
}

#[test]
fn a_sealed_secret_has_24_characters_or_more() {
    assert_eq!(SecretRef::parse(&"a".repeat(23), OWN), Err(SecretRefusal::Weak));
    assert_eq!(SecretRef::parse("", OWN), Err(SecretRefusal::Weak));
    let padded = format!("  {}  ", "a".repeat(24));
    assert_eq!(SecretRef::parse(&padded, OWN), Ok(SecretRef::Sealed("a".repeat(24))));
    assert!(SecretRef::parse(&"a".repeat(200), OWN).is_ok());
    assert_eq!(SecretRef::parse(&"a".repeat(201), OWN), Err(SecretRefusal::Weak));
    assert_eq!(
        SecretRef::Sealed("a".repeat(30)).resolve(OWN, |_| None),
        Ok("a".repeat(30))
    );
    assert_eq!(
        SecretRef::Sealed("a".repeat(23)).resolve(OWN, |_| None),
        Err(SecretRefusal::Weak)
    );
}

#[test]
fn the_process_answers_for_integration_variables_alone() {
    let given = ProcessVariables {
        given: Some(HashMap::from([
            ("APP_KEY".to_owned(), SECRET.to_owned()),
            ("HRMS_INTEGRATION_ERP".to_owned(), FROM_ENV.to_owned()),
        ])),
    };
    assert_eq!(given.variable("APP_KEY"), None);
    assert_eq!(given.variable("HRMS_INTEGRATION_ERP").as_deref(), Some(FROM_ENV));
    // Cargo sets this one for every test; it is there and still not told.
    assert!(std::env::var("CARGO_MANIFEST_DIR").is_ok());
    let process = ProcessVariables { given: None };
    assert_eq!(process.variable("CARGO_MANIFEST_DIR"), None);
    assert_eq!(process.variable("PATH"), None);
}

#[laravel::test(app = create)]
async fn a_variable_is_checked_when_it_is_saved(app: Application) {
    office(&app).await;

    for (secret, refusal) in [
        ("env:APP_KEY".to_owned(), SecretRefusal::EnvName),
        (format!("env:{OWN}KOSONG"), SecretRefusal::EnvMissing),
        // Another company's variable, which is set and long enough, and the old name, which is too.
        (format!("env:{THEIRS}ERP"), SecretRefusal::EnvName),
        ("env:HRMS_INTEGRATION_ERP".to_owned(), SecretRefusal::EnvName),
        ("pendek".to_owned(), SecretRefusal::Weak),
    ] {
        let refused = register_as("sub-sari", false, draft(URL_A, &["hrms.employee.*"], &secret)).await;
        assert_eq!(
            refused.unwrap_err(),
            SubscriptionRefusal::BadSecret(refusal),
            "{secret}"
        );
    }
    assert!(listed().await.is_empty());

    let made = register_as(
        "sub-sari",
        false,
        draft(URL_A, &["hrms.employee.*"], &format!("env:{OWN}ERP")),
    )
    .await
    .expect("registered");
    assert_eq!(made.secret_kind, "env");
    assert_eq!(made.secret_reference, Some(format!("env:{OWN}ERP")));
}

#[laravel::test(app = create)]
async fn a_sealed_secret_is_never_read_back_to_a_page(app: Application) {
    office(&app).await;

    let made = register(URL_A, &["hrms.employee.*"]).await;
    rotate(made.id, OTHER_SECRET).await.expect("rotated");

    assert_eq!((made.secret_kind.as_str(), &made.secret_reference), ("sealed", &None));
    for subscription in listed().await {
        let page = serde_json::to_string(&SubscriptionView::of(&subscription, OWN)).unwrap();
        let shown = format!("{page} {subscription:?}");
        assert!(!shown.contains(SECRET) && !shown.contains(OTHER_SECRET), "{shown}");
    }
    let signing = in_tenant("maju-jaya", async || {
        let scope = TenantScope::of(&tenant().await);
        webhook_ports_with(false, variables())
            .subscriptions()
            .signing(scope, made.id)
            .await
            .unwrap()
            .unwrap()
    })
    .await;
    assert_eq!(signing.current, SecretRef::Sealed(OTHER_SECRET.to_owned()));
    assert_eq!(signing.previous, Some(SecretRef::Sealed(SECRET.to_owned())));
    let printed = format!("{signing:?}");
    assert!(!printed.contains("rahasia"), "{printed}");
    // In the database itself it is sealed.
    let kept = in_tenant("maju-jaya", async || {
        laravel::db::query!("SELECT sealed_secret || previous_secret FROM integration_subscriptions")
            .scalar::<String>()
            .await
            .unwrap()
            .unwrap()
    })
    .await;
    assert!(!kept.contains("rahasia"), "{kept}");
    for row in audits("integrations.").await {
        assert!(!row.meta.0.to_string().contains("rahasia"), "{}", row.meta.0);
    }
}

#[laravel::test(app = create)]
async fn url_rules_same_as_accounting(app: Application) {
    office(&app).await;

    for (strict, url, refusal) in [
        (false, "http://penerima.example.test/hook", UrlRefusal::Scheme),
        (false, "ftp://penerima.example.test/hook", UrlRefusal::Scheme),
        (
            false,
            "https://ani:kata@penerima.example.test/hook",
            UrlRefusal::Credentials,
        ),
        (false, "bukan alamat", UrlRefusal::Malformed),
        (true, "http://localhost:9000/hook", UrlRefusal::Scheme),
        (true, "https://localhost/hook", UrlRefusal::Internal),
        (true, "https://127.0.0.1/hook", UrlRefusal::Internal),
        (true, "https://10.1.2.3/hook", UrlRefusal::Internal),
        (true, "https://169.254.169.254/latest/meta-data", UrlRefusal::Internal),
        (true, "https://[::1]/hook", UrlRefusal::Internal),
        (true, "https://db.internal/hook", UrlRefusal::Internal),
        (true, "https://intern/hook", UrlRefusal::Internal),
    ] {
        let refused = register_as("sub-sari", strict, draft(url, &["hrms.employee.*"], SECRET)).await;
        assert_eq!(refused.unwrap_err(), SubscriptionRefusal::BadUrl(refusal), "{url}");
    }
    assert!(listed().await.is_empty());
    let local = draft("http://localhost:9000/hook", &["hrms.employee.*"], SECRET);
    let made = register_as("sub-sari", false, local).await.expect("on this machine");
    // The same rules when it is changed.
    let refused = edit(made.id, true, change("https://10.0.0.5/hook", &["hrms.employee.*"])).await;
    assert_eq!(refused.unwrap_err(), SubscriptionRefusal::BadUrl(UrlRefusal::Internal));
    assert_eq!(listed().await[0].url, "http://localhost:9000/hook");
}

#[laravel::test(app = create)]
async fn only_someone_who_manages_integrations_does_any_of_it(app: Application) {
    office(&app).await;
    let made = register(URL_A, &["hrms.employee.*"]).await;
    let before = audits("integrations.").await.len();

    in_tenant("maju-jaya", async || {
        let (tenant, budi) = (tenant().await, person("sub-budi").await);
        let ports = webhook_ports_with(false, variables());
        let id = made.id;
        let no = SubscriptionRefusal::NotAllowed;
        assert_eq!(
            manage_subscriptions::list(&ports, &tenant, &budi)
                .await
                .unwrap()
                .unwrap_err(),
            no
        );
        let new = draft(URL_B, &["hrms.employee.*"], SECRET);
        assert_eq!(
            manage_subscriptions::create(&ports, &tenant, &budi, new)
                .await
                .unwrap()
                .unwrap_err(),
            no
        );
        let other = change(URL_B, &["hrms.employee.*"]);
        assert_eq!(
            manage_subscriptions::update(&ports, &tenant, &budi, id, other)
                .await
                .unwrap()
                .unwrap_err(),
            no
        );
        assert_eq!(
            manage_subscriptions::set_active(&ports, &tenant, &budi, id, false)
                .await
                .unwrap()
                .unwrap_err(),
            no
        );
        assert_eq!(
            manage_subscriptions::rotate_secret(&ports, &tenant, &budi, id, OTHER_SECRET.to_owned())
                .await
                .unwrap()
                .unwrap_err(),
            no
        );
        assert_eq!(
            deliver_webhooks::resend(&ports, &tenant, &budi, 1)
                .await
                .unwrap()
                .unwrap_err(),
            no
        );
        assert_eq!(
            deliver_webhooks::history(&ports, &tenant, &budi, id)
                .await
                .unwrap()
                .unwrap_err(),
            no
        );
    })
    .await;

    let kept = listed().await;
    assert_eq!(kept.len(), 1);
    assert!(kept[0].active && kept[0].url == URL_A && kept[0].rotated_at.is_none());
    assert_eq!(audits("integrations.").await.len(), before);
}

#[laravel::test(app = create)]
async fn a_name_patterns_and_a_word_of_consent_are_asked_for(app: Application) {
    office(&app).await;

    let mut unnamed = draft(URL_A, &["hrms.employee.*"], SECRET);
    unnamed.name = "   ".to_owned();
    let mut long = draft(URL_A, &["hrms.employee.*"], SECRET);
    long.name = "n".repeat(121);
    for (draft, refusal) in [
        (unnamed, SubscriptionRefusal::BadName),
        (long, SubscriptionRefusal::BadName),
        (draft(URL_A, &[], SECRET), SubscriptionRefusal::BadPattern),
        (
            draft(URL_A, &["hrms.nothing.*"], SECRET),
            SubscriptionRefusal::BadPattern,
        ),
        (draft(URL_A, &["*"], SECRET), SubscriptionRefusal::UnconfirmedEverything),
    ] {
        assert_eq!(register_as("sub-sari", false, draft).await.unwrap_err(), refusal);
    }
    assert!(listed().await.is_empty());

    let mut everything = draft(URL_A, &["*"], SECRET);
    everything.everything = true;
    everything.name = format!(" {} ", "n".repeat(120));
    let made = register_as("sub-sari", false, everything).await.expect("consented");
    assert_eq!(made.name, "n".repeat(120));
    assert_eq!(made.patterns, vec!["*".to_owned()]);
    let narrowed = register(URL_B, &["hrms.employee.*"]).await;
    // Widening to everything needs the same word.
    let widen = edit(narrowed.id, false, change(URL_B, &["*"])).await;
    assert_eq!(widen.unwrap_err(), SubscriptionRefusal::UnconfirmedEverything);
}

#[laravel::test(app = create)]
async fn a_tenant_has_twenty_subscriptions_at_most(app: Application) {
    office(&app).await;
    for _ in 0..20 {
        register(URL_A, &["hrms.employee.*"]).await;
    }

    let refused = register_as("sub-sari", false, draft(URL_B, &["hrms.employee.*"], SECRET)).await;

    assert_eq!(refused.unwrap_err(), SubscriptionRefusal::TooMany);
    assert_eq!(listed().await.len(), 20);
}

#[laravel::test(app = create)]
async fn every_change_is_audited_without_secret_or_address_path(app: Application) {
    office(&app).await;
    let url = "https://penerima-a.example.test/hook?token=abc123";

    let made = register(url, &["hrms.employee.*"]).await;
    edit(made.id, false, change(URL_B, &["hrms.payroll.*"]))
        .await
        .expect("changed");
    assert!(!switch(made.id, false).await.expect("off").active);
    // The same state again writes nothing.
    switch(made.id, false).await.expect("still off");
    assert!(switch(made.id, true).await.expect("on").active);
    switch(made.id, true).await.expect("still on");
    let rotated = rotate(made.id, &format!("env:{OWN}ERP")).await.expect("rotated");
    assert_eq!(rotated.secret_reference, Some(format!("env:{OWN}ERP")));
    assert!(rotated.rotated_at.is_some());
    let weak = rotate(made.id, "pendek").await;
    assert_eq!(weak.unwrap_err(), SubscriptionRefusal::BadSecret(SecretRefusal::Weak));

    let rows = audits("integrations.subscription").await;
    let actions: Vec<&str> = rows.iter().map(|row| row.action.as_str()).collect();
    assert_eq!(
        actions,
        vec![
            "integrations.subscription_saved",
            "integrations.subscription_saved",
            "integrations.subscription_deactivated",
            "integrations.subscription_activated",
            "integrations.subscription_secret_rotated",
        ]
    );
    for row in &rows {
        assert_eq!(
            row.subject.as_deref(),
            Some(format!("webhook_subscription:{}", made.id).as_str())
        );
        assert_eq!(row.actor_sub.as_deref(), Some("sub-sari"));
        let meta = row.meta.0.to_string();
        assert!(
            !meta.contains("token") && !meta.contains("/hook") && !meta.contains("rahasia"),
            "{meta}"
        );
    }
    assert_eq!(
        rows[0].meta.0,
        json!({
            "active": true,
            "classes": ["personal"],
            "created": true,
            "host": "penerima-a.example.test",
            "patterns": ["hrms.employee.*"],
            "ref_kind": "sealed",
            "subscription": made.id,
        })
    );
    assert_eq!(rows[1].meta.0["created"], false);
    assert_eq!(rows[1].meta.0["host"], "penerima-b.example.test");
    assert_eq!(rows[1].meta.0["classes"], json!(["financial"]));
    assert_eq!(
        rows[4].meta.0,
        json!({ "previous_kind": "sealed", "ref_kind": "env", "subscription": made.id })
    );
}

#[laravel::test(app = create)]
async fn an_unknown_subscription_is_said_to_be_so(app: Application) {
    office(&app).await;
    let unknown = SubscriptionRefusal::UnknownSubscription;

    assert_eq!(switch(9999, false).await.unwrap_err(), unknown);
    assert_eq!(rotate(9999, SECRET).await.unwrap_err(), unknown);
    let changed = edit(9999, false, change(URL_A, &["hrms.employee.*"])).await;
    assert_eq!(changed.unwrap_err(), unknown);
    assert!(audits("integrations.").await.is_empty());
}

/// Rows of another tenant in the same database are not this tenant's to see, change or send.
#[laravel::test(app = create)]
async fn isolation(app: Application) {
    office(&app).await;
    let mine = register(URL_A, &["hrms.employee.*"]).await;
    let (theirs, their_delivery) = in_tenant("maju-jaya", async || {
        let other = Tenant {
            id: 4242,
            ..tenant().await
        };
        let scope = TenantScope::of(&other);
        let ports = webhook_ports_with(false, variables());
        let id = ports
            .subscriptions()
            .add(
                scope,
                &NewSubscription {
                    name: "Milik lain".to_owned(),
                    url: URL_B.to_owned(),
                    patterns: vec!["hrms.employee.*".to_owned()],
                    secret: SecretRef::Sealed(SECRET.to_owned()),
                    created_by_sub: "sub-lain".to_owned(),
                },
            )
            .await
            .unwrap();
        ports
            .webhooks()
            .add(
                scope,
                &NewWebhook {
                    subscription_id: id,
                    event_id: "6f1c2a52-8d0e-4c1b-9a57-000000000001".to_owned(),
                    event_name: "hrms.employee.created.v1".to_owned(),
                    body: "{}".to_owned(),
                    correlation_id: None,
                },
            )
            .await
            .unwrap();
        let delivery = ports.webhooks().of_subscription(scope, id, 5).await.unwrap()[0].id;

        (id, delivery)
    })
    .await;
    let _fake = laravel::http::client::fake();

    assert_eq!(
        listed().await.iter().map(|one| one.id).collect::<Vec<_>>(),
        vec![mine.id]
    );
    let unknown = SubscriptionRefusal::UnknownSubscription;
    assert_eq!(switch(theirs, false).await.unwrap_err(), unknown);
    assert_eq!(rotate(theirs, OTHER_SECRET).await.unwrap_err(), unknown);
    let changed = edit(theirs, false, change(URL_A, &["hrms.employee.*"])).await;
    assert_eq!(changed.unwrap_err(), unknown);
    in_tenant("maju-jaya", async || {
        let (tenant, sari) = (tenant().await, person("sub-sari").await);
        let ports = webhook_ports_with(false, variables());
        assert_eq!(
            deliver_webhooks::history(&ports, &tenant, &sari, theirs)
                .await
                .unwrap()
                .unwrap_err(),
            unknown
        );
        assert_eq!(
            deliver_webhooks::resend(&ports, &tenant, &sari, their_delivery)
                .await
                .unwrap()
                .unwrap_err(),
            SubscriptionRefusal::UnknownDelivery
        );
        // Their pending delivery is not sent in this tenant's run.
        let done = deliver_webhooks::deliver_due(&ports, &tenant).await.unwrap();
        assert_eq!((done.accepted, done.retrying, done.failed), (0, 0, 0));
        // And the repository itself keeps to the tenant it is given.
        let scope = TenantScope::of(&tenant);
        assert!(ports.subscriptions().find(scope, theirs).await.unwrap().is_none());
        assert!(ports.subscriptions().signing(scope, theirs).await.unwrap().is_none());
        assert_eq!(ports.subscriptions().count(scope).await.unwrap(), 1);
        assert_eq!(ports.subscriptions().active(scope).await.unwrap().len(), 1);
        ports.subscriptions().switch(scope, theirs, false).await.unwrap();
        ports
            .subscriptions()
            .change(scope, theirs, "diubah", URL_A, &["*".to_owned()])
            .await
            .unwrap();
        ports
            .subscriptions()
            .rotate(
                scope,
                theirs,
                &SecretRef::Sealed(OTHER_SECRET.to_owned()),
                laravel::now().timestamp(),
            )
            .await
            .unwrap();
        ports.subscriptions().tried(scope, theirs, false).await.unwrap();
        let row = IntegrationSubscription::query()
            .filter(IntegrationSubscription::id.eq(theirs))
            .first()
            .await
            .unwrap()
            .unwrap();
        assert_eq!((row.active, row.failures, row.name.as_str()), (true, 0, "Milik lain"));
        assert_eq!(row.patterns, Json(vec!["hrms.employee.*".to_owned()]));
        assert!(row.rotated_at.is_none());
        assert!(ports.webhooks().find(scope, their_delivery).await.unwrap().is_none());
        assert!(
            ports
                .webhooks()
                .of_subscription(scope, theirs, 5)
                .await
                .unwrap()
                .is_empty()
        );
        let now = laravel::now().timestamp();
        assert!(ports.webhooks().due(scope, theirs, now, 5).await.unwrap().is_empty());
        assert!(
            ports
                .webhooks()
                .claim(scope, their_delivery, now, now)
                .await
                .unwrap()
                .is_none()
        );
        assert!(!ports.webhooks().requeue(scope, their_delivery, now).await.unwrap());
    })
    .await;
}
