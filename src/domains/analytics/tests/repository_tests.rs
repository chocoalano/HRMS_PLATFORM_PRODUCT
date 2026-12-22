//! The repositories and the platform adapters against a tenant database.

use laravel::model::create;
use laravel::testing::prelude::*;

use crate::domains::analytics::application::ports::Holders as _;
use crate::domains::analytics::infrastructure::permission_holders::PermissionHolders;
use crate::domains::analytics::infrastructure::postgres_certification_repository::PostgresCertificationRepository;
use crate::domains::analytics::infrastructure::postgres_settings_repository::PostgresSettingsRepository;
use crate::domains::analytics::{
    CertState, Certification, CertificationRepository as _, MetricKey, Settings, SettingsRepository as _,
};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::fixtures::workforce::{Person, joins};
use crate::testing::fixtures::{self, create, platform, tenant_id};

fn row(key: MetricKey, version: u32, state: CertState, note: &str) -> Certification {
    Certification {
        key,
        version,
        state,
        owner_sub: Some("sub-ana".to_owned()),
        certified_by_sub: (state == CertState::Certified).then(|| "sub-budi".to_owned()),
        certified_at: None,
        validation_note: note.to_owned(),
    }
}

#[laravel::test(app = create)]
async fn another_tenant_sees_no_certification(_app: Application) -> laravel::Result<()> {
    let mut scopes = Vec::new();
    for slug in ["maju-jaya", "sentosa"] {
        let tenant = create!(Tenant {
            sso_tenant_id: tenant_id(slug),
            name: slug,
        })
        .await?;
        scopes.push(TenantScope::of(&tenant));
    }
    let (scope, other) = (scopes[0], scopes[1]);

    fixtures::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let certifications = PostgresCertificationRepository;
        let settings = PostgresSettingsRepository;

        certifications
            .save(scope, &row(MetricKey::Headcount, 1, CertState::Certified, "Cocok"))
            .await?;
        settings
            .save(
                scope,
                &Settings {
                    privacy_threshold: 9,
                    ..Settings::default()
                },
            )
            .await?;

        assert!(certifications.all(other).await?.is_empty());
        assert!(certifications.find(other, MetricKey::Headcount).await?.is_none());
        assert_eq!(settings.get(other).await?, Settings::default());
        assert_eq!(certifications.all(scope).await?.len(), 1);
        assert_eq!(settings.get(scope).await?.privacy_threshold, 9);

        // The other one keeps its own, under the same key.
        certifications
            .save(other, &row(MetricKey::Headcount, 1, CertState::Retired, ""))
            .await?;
        assert_eq!(
            certifications.find(scope, MetricKey::Headcount).await?.unwrap().state,
            CertState::Certified
        );
        assert_eq!(
            certifications.find(other, MetricKey::Headcount).await?.unwrap().state,
            CertState::Retired
        );

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn saving_twice_leaves_one_row_that_holds_the_latest(_app: Application) -> laravel::Result<()> {
    let tenant = create!(Tenant {
        sso_tenant_id: tenant_id("maju-jaya"),
        name: "maju-jaya",
    })
    .await?;
    let scope = TenantScope::of(&tenant);

    fixtures::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        let certifications = PostgresCertificationRepository;
        let settings = PostgresSettingsRepository;

        certifications
            .save(scope, &row(MetricKey::LateRate, 1, CertState::Draft, ""))
            .await?;
        certifications
            .save(
                scope,
                &row(
                    MetricKey::LateRate,
                    2,
                    CertState::Certified,
                    "Cocok dengan laporan absensi",
                ),
            )
            .await?;
        certifications
            .save(scope, &row(MetricKey::Leavers, 1, CertState::Draft, ""))
            .await?;
        settings.save(scope, &Settings::default()).await?;
        settings
            .save(
                scope,
                &Settings {
                    output_retention_days: 30,
                    confidential_needs_approval: true,
                    ..Settings::default()
                },
            )
            .await?;

        let all = certifications.all(scope).await?;
        assert_eq!(all.len(), 2);
        let late = certifications.find(scope, MetricKey::LateRate).await?.unwrap();
        assert_eq!((late.version, late.state), (2, CertState::Certified));
        assert_eq!(late.validation_note, "Cocok dengan laporan absensi");
        assert_eq!(late.owner_sub.as_deref(), Some("sub-ana"));
        assert_eq!(late.certified_by_sub.as_deref(), Some("sub-budi"));
        let kept = settings.get(scope).await?;
        assert_eq!(kept.output_retention_days, 30);
        assert!(kept.confidential_needs_approval);
        assert_eq!(kept.privacy_threshold, 5);
        let rows = crate::domains::analytics::infrastructure::records::AnalyticsSetting::query()
            .get()
            .await?;
        assert_eq!(rows.len(), 1);

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn a_row_of_a_metric_the_code_no_longer_has_is_left_alone(_app: Application) -> laravel::Result<()> {
    let tenant = create!(Tenant {
        sso_tenant_id: tenant_id("maju-jaya"),
        name: "maju-jaya",
    })
    .await?;
    let scope = TenantScope::of(&tenant);

    fixtures::in_tenant("maju-jaya", async || -> laravel::Result<()> {
        create!(
            crate::domains::analytics::infrastructure::records::AnalyticsMetricCertification {
                tenant_id: scope.id(),
                metric_key: "removed_in_a_later_release",
                version: 3,
                state: "certified",
                validation_note: "",
            }
        )
        .await?;

        assert!(PostgresCertificationRepository.all(scope).await?.is_empty());

        Ok(())
    })
    .await
}

#[laravel::test(app = create)]
async fn holders_are_those_who_hold_the_permission_in_this_tenant(app: Application) {
    let platform = platform();
    let _fake = platform.serve();
    joins(&platform, "sub-tina", "Tina Wulan");
    let _manager = Person::with(&app, &platform, "sub-tina", &[permission::ANALYTICS_MANAGE]).await;
    let _viewer = Person::with(&app, &platform, "sub-budi", &[permission::ANALYTICS_VIEW]).await;

    fixtures::in_tenant("maju-jaya", async || {
        let tenant = crate::testing::fixtures::workforce::tenant().await;

        let mut managers = PermissionHolders
            .holding(&tenant, permission::ANALYTICS_MANAGE)
            .await
            .unwrap();
        managers.sort();
        let mut viewers = PermissionHolders
            .holding(&tenant, permission::ANALYTICS_VIEW)
            .await
            .unwrap();
        viewers.sort();
        let auditors = PermissionHolders
            .holding(&tenant, permission::AUDIT_VIEW)
            .await
            .unwrap();

        assert_eq!(managers, ["sub-tina"]);
        assert_eq!(viewers, ["sub-budi"]);
        assert!(auditors.is_empty());
    })
    .await;
}
