//! What certifying, naming an owner, retiring and saving the settings do: who may, what they leave
//! behind, and what they leave out.

use std::sync::atomic::{AtomicBool, Ordering};

use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

use crate::domains::analytics::application::ports::{Holders, Journal, Ports};
use crate::domains::analytics::domain::anomaly::Privilege;
use crate::domains::analytics::infrastructure::audiences::ReaderAudiences;
use crate::domains::analytics::infrastructure::bell_team::BellTeam;
use crate::domains::analytics::infrastructure::feeds::SourceFeeds;
use crate::domains::analytics::infrastructure::platform_accounts::PlatformAccounts;
use crate::domains::analytics::infrastructure::postgres_anomaly_repository::PostgresAnomalyRepository;
use crate::domains::analytics::infrastructure::postgres_audit_reader::PostgresAuditReader;
use crate::domains::analytics::infrastructure::postgres_certification_repository::PostgresCertificationRepository;
use crate::domains::analytics::infrastructure::postgres_governance_repository::PostgresGovernanceRepository;
use crate::domains::analytics::infrastructure::postgres_grant_repository::PostgresGrantRepository;
use crate::domains::analytics::infrastructure::postgres_report_repository::PostgresReportRepository;
use crate::domains::analytics::infrastructure::postgres_run_repository::PostgresRunRepository;
use crate::domains::analytics::infrastructure::postgres_settings_repository::PostgresSettingsRepository;
use crate::domains::analytics::infrastructure::run_files::SealedOutputs;
use crate::domains::analytics::infrastructure::tenant_journal::TenantJournal;
use crate::domains::analytics::infrastructure::viewers::ReaderViewers;
use crate::domains::analytics::{
    AnalyticsRefusal, AssignOwner, AuditEntry, CertState, Certify, MetricKey, Settings, Standing, manage_catalog,
    manage_settings,
};
use crate::shared::audit::AuditEvent;
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::events::OutboxEvent;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::{create, in_tenant, tenant_id};

/// Who holds `analytics.view` and `analytics.manage`, as the tests say.
struct Holding {
    view: Vec<&'static str>,
    manage: Vec<&'static str>,
}

impl Holders for Holding {
    async fn holding(&self, _tenant: &Tenant, wanted: &str) -> laravel::Result<Vec<String>> {
        let subs = match wanted {
            permission::ANALYTICS_VIEW => &self.view,
            permission::ANALYTICS_MANAGE => &self.manage,
            _ => return Ok(Vec::new()),
        };

        Ok(subs.iter().map(|sub| (*sub).to_owned()).collect())
    }

    async fn privileges(&self, _tenant: &Tenant, _permissions: &[&str]) -> laravel::Result<Vec<Privilege>> {
        Ok(Vec::new())
    }
}

/// The tenant's journal, whose audit trail can be made to fail.
struct Journaling {
    audit_fails: AtomicBool,
}

impl Journal for Journaling {
    async fn audit(&self, tenant: &Tenant, actor: &User, entry: AuditEntry) -> laravel::Result<()> {
        if self.audit_fails.load(Ordering::SeqCst) {
            return Err(laravel::Error::msg("the audit trail cannot be written"));
        }

        TenantJournal.audit(tenant, actor, entry).await
    }

    async fn publish(
        &self,
        tenant: &Tenant,
        actor: &User,
        name: &'static str,
        subject: &str,
        payload: Value,
    ) -> laravel::Result<()> {
        TenantJournal.publish(tenant, actor, name, subject, payload).await
    }
}

struct Wired {
    certifications: PostgresCertificationRepository,
    settings: PostgresSettingsRepository,
    reports: PostgresReportRepository,
    runs: PostgresRunRepository,
    outputs: SealedOutputs,
    accounts: PlatformAccounts,
    journal: Journaling,
    holders: Holding,
    audiences: ReaderAudiences,
    feeds: SourceFeeds,
    grants: PostgresGrantRepository,
    team: BellTeam,
    trail: PostgresAuditReader,
    governance: PostgresGovernanceRepository,
    viewers: ReaderViewers,
    anomalies: PostgresAnomalyRepository,
}

impl Ports for Wired {
    type Certifications = PostgresCertificationRepository;
    type Settings = PostgresSettingsRepository;
    type Definitions = PostgresReportRepository;
    type Runs = PostgresRunRepository;
    type Outputs = SealedOutputs;
    type Accounts = PlatformAccounts;
    type Journal = Journaling;
    type Holders = Holding;
    type Audiences = ReaderAudiences;
    type Feeds = SourceFeeds;
    type Grants = PostgresGrantRepository;
    type Team = BellTeam;
    type Trail = PostgresAuditReader;
    type Governance = PostgresGovernanceRepository;
    type Viewers = ReaderViewers;
    type Anomalies = PostgresAnomalyRepository;

    fn certifications(&self) -> &Self::Certifications {
        &self.certifications
    }

    fn settings(&self) -> &Self::Settings {
        &self.settings
    }

    fn definitions(&self) -> &Self::Definitions {
        &self.reports
    }

    fn runs(&self) -> &Self::Runs {
        &self.runs
    }

    fn outputs(&self) -> &Self::Outputs {
        &self.outputs
    }

    fn accounts(&self) -> &Self::Accounts {
        &self.accounts
    }

    fn journal(&self) -> &Self::Journal {
        &self.journal
    }

    fn holders(&self) -> &Self::Holders {
        &self.holders
    }

    fn audiences(&self) -> &Self::Audiences {
        &self.audiences
    }

    fn feeds(&self) -> &Self::Feeds {
        &self.feeds
    }

    fn grants(&self) -> &Self::Grants {
        &self.grants
    }

    fn team(&self) -> &Self::Team {
        &self.team
    }

    fn trail(&self) -> &Self::Trail {
        &self.trail
    }

    fn governance(&self) -> &Self::Governance {
        &self.governance
    }

    fn viewers(&self) -> &Self::Viewers {
        &self.viewers
    }

    fn anomalies(&self) -> &Self::Anomalies {
        &self.anomalies
    }
}

fn wired(view: &[&'static str], manage: &[&'static str]) -> Wired {
    Wired {
        certifications: PostgresCertificationRepository,
        settings: PostgresSettingsRepository,
        reports: PostgresReportRepository,
        runs: PostgresRunRepository,
        outputs: SealedOutputs,
        accounts: PlatformAccounts,
        journal: Journaling {
            audit_fails: AtomicBool::new(false),
        },
        holders: Holding {
            view: view.to_vec(),
            manage: manage.to_vec(),
        },
        audiences: ReaderAudiences,
        feeds: SourceFeeds,
        grants: PostgresGrantRepository,
        team: BellTeam,
        trail: PostgresAuditReader,
        governance: PostgresGovernanceRepository,
        viewers: ReaderViewers,
        anomalies: PostgresAnomalyRepository,
    }
}

/// Ana and Budi both manage analytics.
fn both() -> Wired {
    wired(&["sub-ana", "sub-budi"], &["sub-ana", "sub-budi"])
}

async fn tenant(slug: &str) -> Tenant {
    create!(Tenant {
        sso_tenant_id: tenant_id(slug),
        name: slug,
    })
    .await
    .unwrap()
}

async fn person(sub: &str) -> User {
    create!(User {
        sub: sub,
        name: sub,
        email: format!("{sub}@example.test"),
    })
    .await
    .unwrap()
}

async fn audited(action: &str) -> Vec<AuditEvent> {
    AuditEvent::query()
        .filter(AuditEvent::action.eq(action))
        .order_by(AuditEvent::id.asc())
        .get()
        .await
        .unwrap()
}

async fn published(name: &str) -> Vec<OutboxEvent> {
    OutboxEvent::query()
        .filter(OutboxEvent::name.eq(name))
        .order_by(OutboxEvent::id.asc())
        .get()
        .await
        .unwrap()
}

fn certify(metric: &str, note: &str) -> Certify {
    Certify {
        metric: metric.to_owned(),
        validation_note: note.to_owned(),
    }
}

fn owned_by(metric: &str, sub: &str) -> AssignOwner {
    AssignOwner {
        metric: metric.to_owned(),
        owner_sub: sub.to_owned(),
    }
}

#[laravel::test(app = create)]
async fn certifying_writes_audit_and_event(_app: Application) {
    let tenant = tenant("maju-jaya").await;
    let (ana, budi) = (person("sub-ana").await, person("sub-budi").await);
    in_tenant("maju-jaya", async || {
        let ports = both();
        manage_catalog::assign_owner(&ports, &tenant, &ana, owned_by("headcount", "sub-budi"))
            .await
            .unwrap()
            .unwrap();

        let certified = manage_catalog::certify(&ports, &tenant, &ana, certify("headcount", ""))
            .await
            .unwrap()
            .unwrap();

        assert_eq!(certified.state, CertState::Certified);
        assert_eq!(certified.version, 1);
        assert_eq!(certified.certified_by_sub.as_deref(), Some("sub-ana"));
        assert_eq!(certified.owner_sub.as_deref(), Some("sub-budi"));
        let trail = audited("analytics.metric_certified").await;
        assert_eq!(trail.len(), 1);
        assert_eq!(trail[0].subject.as_deref(), Some("analytics_metric:headcount"));
        assert_eq!(trail[0].actor_sub.as_deref(), Some("sub-ana"));
        // The key and the version; no figure and no note.
        assert_eq!(trail[0].meta.0, json!({ "metric": "headcount", "version": 1 }));
        let events = published("hrms.analytics.metric_certified.v1").await;
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].subject, "analytics_metric:headcount");
        assert_eq!(
            events[0].payload.0,
            json!({ "metric_key": "headcount", "version": 1, "class": "operational" })
        );

        // The same state again writes nothing: not a row, not an audit line, not an event.
        let again = manage_catalog::certify(&ports, &tenant, &budi, certify("headcount", "lagi"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(again.certified_by_sub.as_deref(), Some("sub-ana"));
        assert_eq!(audited("analytics.metric_certified").await.len(), 1);
        assert_eq!(published("hrms.analytics.metric_certified.v1").await.len(), 1);
    })
    .await;
}

#[laravel::test(app = create)]
async fn certifier_may_not_be_the_only_owner(_app: Application) {
    let tenant = tenant("maju-jaya").await;
    let ana = person("sub-ana").await;
    in_tenant("maju-jaya", async || {
        let ports = both();
        manage_catalog::assign_owner(&ports, &tenant, &ana, owned_by("headcount", "sub-ana"))
            .await
            .unwrap()
            .unwrap();

        // The owner is the one who certifies, and someone else could.
        let refused = manage_catalog::certify(&ports, &tenant, &ana, certify("headcount", "sudah dicek"))
            .await
            .unwrap();
        assert_eq!(refused.unwrap_err(), AnalyticsRefusal::OwnerIsCertifier);
        assert!(audited("analytics.metric_certified").await.is_empty());
        assert!(published("hrms.analytics.metric_certified.v1").await.is_empty());
        let listed = manage_catalog::catalog(&ports, TenantScope::of(&tenant)).await.unwrap();
        let entry = listed
            .iter()
            .find(|one| one.definition.key == MetricKey::Headcount)
            .unwrap();
        assert_eq!(entry.state, CertState::Draft);

        // The only one who holds the permission may, and says why in the note.
        let alone = wired(&["sub-ana"], &["sub-ana"]);
        let without_note = manage_catalog::certify(&alone, &tenant, &ana, certify("headcount", " "))
            .await
            .unwrap();
        assert_eq!(without_note.unwrap_err(), AnalyticsRefusal::OwnerIsCertifier);
        let certified = manage_catalog::certify(
            &alone,
            &tenant,
            &ana,
            certify("headcount", "Satu-satunya pemegang izin"),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(certified.state, CertState::Certified);
        assert_eq!(audited("analytics.metric_certified").await.len(), 1);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_metric_without_an_owner_is_not_certified(_app: Application) {
    let tenant = tenant("maju-jaya").await;
    let ana = person("sub-ana").await;
    in_tenant("maju-jaya", async || {
        let refused = manage_catalog::certify(&both(), &tenant, &ana, certify("headcount", ""))
            .await
            .unwrap();

        assert_eq!(refused.unwrap_err(), AnalyticsRefusal::NeedsOwner);
        assert!(audited("analytics.metric_certified").await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn payroll_and_legal_metrics_are_certified_only_with_a_note_of_what_they_were_checked_against(_app: Application) {
    let tenant = tenant("maju-jaya").await;
    let ana = person("sub-ana").await;
    in_tenant("maju-jaya", async || {
        let ports = both();
        for metric in ["payroll_gross_total", "workforce_demographics"] {
            manage_catalog::assign_owner(&ports, &tenant, &ana, owned_by(metric, "sub-budi"))
                .await
                .unwrap()
                .unwrap();

            let refused = manage_catalog::certify(&ports, &tenant, &ana, certify(metric, "  "))
                .await
                .unwrap();
            assert_eq!(refused.unwrap_err(), AnalyticsRefusal::NeedsValidationNote, "{metric}");
            let long = "x".repeat(501);
            let too_long = manage_catalog::certify(&ports, &tenant, &ana, certify(metric, &long))
                .await
                .unwrap();
            assert_eq!(too_long.unwrap_err(), AnalyticsRefusal::NoteTooLong, "{metric}");
            let certified =
                manage_catalog::certify(&ports, &tenant, &ana, certify(metric, "Cocok dengan jurnal Finance"))
                    .await
                    .unwrap()
                    .unwrap();
            assert_eq!(certified.validation_note, "Cocok dengan jurnal Finance");
        }

        let listed = manage_catalog::catalog(&ports, TenantScope::of(&tenant)).await.unwrap();
        let standing_of = |key| listed.iter().find(|one| one.definition.key == key).unwrap().standing;
        assert_eq!(standing_of(MetricKey::PayrollGrossTotal), Standing::Official);
        assert_eq!(standing_of(MetricKey::PayrollVariance), Standing::Hidden);
        assert_eq!(standing_of(MetricKey::Headcount), Standing::Unofficial);
        assert_eq!(audited("analytics.metric_certified").await.len(), 2);
        // The note is not in the trail.
        assert!(
            audited("analytics.metric_certified")
                .await
                .iter()
                .all(|one| !one.meta.0.to_string().contains("jurnal"))
        );
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_unknown_metric_is_refused_everywhere(_app: Application) {
    let tenant = tenant("maju-jaya").await;
    let ana = person("sub-ana").await;
    in_tenant("maju-jaya", async || {
        let ports = both();

        let certified = manage_catalog::certify(&ports, &tenant, &ana, certify("revenue", ""))
            .await
            .unwrap();
        let assigned = manage_catalog::assign_owner(&ports, &tenant, &ana, owned_by("revenue", "sub-budi"))
            .await
            .unwrap();
        let retired = manage_catalog::retire(&ports, &tenant, &ana, "revenue").await.unwrap();

        assert_eq!(certified.unwrap_err(), AnalyticsRefusal::UnknownMetric);
        assert_eq!(assigned.unwrap_err(), AnalyticsRefusal::UnknownMetric);
        assert_eq!(retired.unwrap_err(), AnalyticsRefusal::UnknownMetric);
    })
    .await;
}

#[laravel::test(app = create)]
async fn an_owner_is_someone_with_analytics_access_and_naming_one_is_audited_once(_app: Application) {
    let tenant = tenant("maju-jaya").await;
    let ana = person("sub-ana").await;
    in_tenant("maju-jaya", async || {
        let ports = wired(&["sub-ana", "sub-budi"], &["sub-ana"]);

        let stranger = manage_catalog::assign_owner(&ports, &tenant, &ana, owned_by("headcount", "sub-zed"))
            .await
            .unwrap();
        assert_eq!(stranger.unwrap_err(), AnalyticsRefusal::UnknownOwner);
        assert!(audited("analytics.metric_owner_assigned").await.is_empty());

        manage_catalog::assign_owner(&ports, &tenant, &ana, owned_by("headcount", "sub-budi"))
            .await
            .unwrap()
            .unwrap();
        manage_catalog::assign_owner(&ports, &tenant, &ana, owned_by("headcount", "sub-budi"))
            .await
            .unwrap()
            .unwrap();
        manage_catalog::assign_owner(&ports, &tenant, &ana, owned_by("headcount", "sub-ana"))
            .await
            .unwrap()
            .unwrap();

        let trail = audited("analytics.metric_owner_assigned").await;
        assert_eq!(trail.len(), 2);
        assert_eq!(
            trail[1].meta.0,
            json!({ "metric": "headcount", "from": "sub-budi", "to": "sub-ana" })
        );
        // Naming an owner is not a figure changing: nothing is published.
        assert!(published("hrms.analytics.metric_owner_assigned.v1").await.is_empty());
    })
    .await;
}

#[laravel::test(app = create)]
async fn retiring_hides_a_metric_and_certifying_it_again_brings_it_back(_app: Application) {
    let tenant = tenant("maju-jaya").await;
    let ana = person("sub-ana").await;
    in_tenant("maju-jaya", async || {
        let ports = both();
        let scope = TenantScope::of(&tenant);
        let state_of = async |key| {
            let listed = manage_catalog::catalog(&ports, scope).await.unwrap();
            let entry = listed.into_iter().find(|one| one.definition.key == key).unwrap();
            (entry.state, entry.standing)
        };
        assert_eq!(
            state_of(MetricKey::Leavers).await,
            (CertState::Draft, Standing::Unofficial)
        );

        // A metric nobody has touched can be retired, and says so once.
        manage_catalog::retire(&ports, &tenant, &ana, "leavers")
            .await
            .unwrap()
            .unwrap();
        manage_catalog::retire(&ports, &tenant, &ana, "leavers")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            state_of(MetricKey::Leavers).await,
            (CertState::Retired, Standing::Hidden)
        );
        let trail = audited("analytics.metric_retired").await;
        assert_eq!(trail.len(), 1);
        assert_eq!(trail[0].meta.0, json!({ "metric": "leavers", "version": 1 }));
        assert!(published("hrms.analytics.metric_retired.v1").await.is_empty());

        manage_catalog::assign_owner(&ports, &tenant, &ana, owned_by("leavers", "sub-budi"))
            .await
            .unwrap()
            .unwrap();
        manage_catalog::certify(&ports, &tenant, &ana, certify("leavers", ""))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            state_of(MetricKey::Leavers).await,
            (CertState::Certified, Standing::Official)
        );
        // Not the same state as before, so it is written down again.
        assert_eq!(audited("analytics.metric_certified").await.len(), 1);

        // Every other metric is as it was.
        assert_eq!(
            state_of(MetricKey::Joiners).await,
            (CertState::Draft, Standing::Unofficial)
        );
        let listed = manage_catalog::catalog(&ports, scope).await.unwrap();
        assert_eq!(listed.len(), 22);
    })
    .await;
}

#[laravel::test(app = create)]
async fn the_settings_are_kept_audited_without_their_values_and_not_written_twice(_app: Application) {
    let tenant = tenant("maju-jaya").await;
    let ana = person("sub-ana").await;
    in_tenant("maju-jaya", async || {
        let ports = both();
        let scope = TenantScope::of(&tenant);
        assert_eq!(
            manage_settings::settings(&ports, scope).await.unwrap(),
            Settings::default()
        );

        let changed = Settings {
            privacy_threshold: 4,
            output_retention_days: 14,
            confidential_needs_approval: true,
        };
        manage_settings::save(&ports, &tenant, &ana, changed)
            .await
            .unwrap()
            .unwrap();
        manage_settings::save(&ports, &tenant, &ana, changed)
            .await
            .unwrap()
            .unwrap();

        assert_eq!(manage_settings::settings(&ports, scope).await.unwrap(), changed);
        let trail = audited("analytics.settings_saved").await;
        assert_eq!(trail.len(), 1, "the same values were written twice");
        assert_eq!(
            trail[0].meta.0,
            json!({ "changed": ["privacy_threshold", "output_retention_days", "confidential_needs_approval"] })
        );
        let text = trail[0].meta.0.to_string();
        assert!(
            !text.contains("14") && !text.contains("true"),
            "a value is in the trail: {text}"
        );

        // One setting changes, one line names only it.
        let lower = Settings {
            privacy_threshold: 3,
            ..changed
        };
        manage_settings::save(&ports, &tenant, &ana, lower)
            .await
            .unwrap()
            .unwrap();
        let trail = audited("analytics.settings_saved").await;
        assert_eq!(trail.len(), 2);
        assert_eq!(trail[1].meta.0, json!({ "changed": ["privacy_threshold"] }));
    })
    .await;
}

#[laravel::test(app = create)]
async fn settings_out_of_range_are_refused_and_leave_what_was_kept(_app: Application) {
    let tenant = tenant("maju-jaya").await;
    let ana = person("sub-ana").await;
    in_tenant("maju-jaya", async || {
        let ports = both();
        let scope = TenantScope::of(&tenant);
        let kept = Settings {
            privacy_threshold: 6,
            ..Settings::default()
        };
        manage_settings::save(&ports, &tenant, &ana, kept)
            .await
            .unwrap()
            .unwrap();

        for (settings, refusal) in [
            (
                Settings {
                    privacy_threshold: 1,
                    ..kept
                },
                AnalyticsRefusal::BadPrivacyThreshold,
            ),
            (
                Settings {
                    privacy_threshold: 2,
                    ..kept
                },
                AnalyticsRefusal::BadPrivacyThreshold,
            ),
            (
                Settings {
                    output_retention_days: 0,
                    ..kept
                },
                AnalyticsRefusal::BadRetention,
            ),
            (
                Settings {
                    output_retention_days: 31,
                    ..kept
                },
                AnalyticsRefusal::BadRetention,
            ),
        ] {
            let refused = manage_settings::save(&ports, &tenant, &ana, settings).await.unwrap();
            assert_eq!(refused.unwrap_err(), refusal);
        }

        assert_eq!(manage_settings::settings(&ports, scope).await.unwrap(), kept);
        assert_eq!(audited("analytics.settings_saved").await.len(), 1);
    })
    .await;
}

#[laravel::test(app = create)]
async fn a_failed_write_leaves_neither_the_row_the_audit_line_nor_the_event(_app: Application) {
    let tenant = tenant("maju-jaya").await;
    let ana = person("sub-ana").await;
    in_tenant("maju-jaya", async || {
        let ports = both();
        manage_catalog::assign_owner(&ports, &tenant, &ana, owned_by("headcount", "sub-budi"))
            .await
            .unwrap()
            .unwrap();
        let before: Vec<Value> = audited("analytics.metric_owner_assigned")
            .await
            .into_iter()
            .map(|one| one.meta.0)
            .collect();

        // The trail cannot be written: the owner was not named either.
        ports.journal.audit_fails.store(true, Ordering::SeqCst);
        let failed = manage_catalog::assign_owner(&ports, &tenant, &ana, owned_by("headcount", "sub-ana")).await;
        ports.journal.audit_fails.store(false, Ordering::SeqCst);

        assert!(failed.is_err());
        let listed = manage_catalog::catalog(&ports, TenantScope::of(&tenant)).await.unwrap();
        let entry = listed
            .iter()
            .find(|one| one.definition.key == MetricKey::Headcount)
            .unwrap();
        assert_eq!(
            entry.certification.as_ref().and_then(|row| row.owner_sub.as_deref()),
            Some("sub-budi")
        );
        let after: Vec<Value> = audited("analytics.metric_owner_assigned")
            .await
            .into_iter()
            .map(|one| one.meta.0)
            .collect();
        assert_eq!(before, after);
    })
    .await;
}
