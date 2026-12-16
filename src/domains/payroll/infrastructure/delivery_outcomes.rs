//! What the end of a delivery means to a payroll period: one that was not taken opens an exception
//! for finance, and one that is taken after that closes it. Neither acknowledges the period.

use serde_json::json;

use crate::domains::integrations::{Answering, Outcomes};
use crate::domains::payroll::domain::repositories::CutoffRepository;
use crate::domains::payroll::domain::{Exception, ExceptionKind, ExceptionStatus};
use crate::domains::payroll::infrastructure::postgres_cutoff_repository::PostgresCutoffRepository;
use crate::shared::audit;
use crate::shared::tenancy::{Tenant, TenantScope};

pub struct PayrollOutcomes;

/// The period a key was given for, while that key is still the period's current version.
async fn current(scope: TenantScope, key: &str) -> laravel::Result<Option<(u64, String, i64)>> {
    let Some(export) = PostgresCutoffRepository.export_by_key(scope, key).await? else {
        return Ok(None);
    };
    let Some(cutoff) = PostgresCutoffRepository.cutoff_by_id(scope, export.cutoff_id).await? else {
        return Ok(None);
    };
    let total = export.payload["total"].as_i64().unwrap_or(0);

    Ok((cutoff.version == export.version).then_some((cutoff.id, cutoff.period, total)))
}

impl Outcomes for PayrollOutcomes {
    fn gave_up<'a>(&'a self, tenant: &'a Tenant, key: &'a str) -> Answering<'a, ()> {
        Box::pin(async move {
            let scope = TenantScope::of(tenant);
            let Some((cutoff_id, period, total)) = current(scope, key).await? else {
                return Ok(());
            };
            let cutoffs = PostgresCutoffRepository;
            cutoffs
                .clear_open(scope, cutoff_id, ExceptionKind::DeliveryFailed)
                .await?;
            cutoffs
                .add_exception(
                    scope,
                    &Exception {
                        id: 0,
                        cutoff_id,
                        kind: ExceptionKind::DeliveryFailed,
                        subject_id: None,
                        employee_id: None,
                        amount: total,
                        status: ExceptionStatus::Open,
                        note: Some("Pengiriman ke sistem akuntansi gagal setelah semua percobaan.".to_owned()),
                        resolved_by_sub: None,
                        resolved_at: None,
                        opened_at: None,
                    },
                )
                .await?;
            audit::record(
                tenant,
                None,
                "payroll.delivery_failed",
                &format!("payroll:{period}"),
                json!({ "idempotency_key": key }),
            )
            .await
        })
    }

    fn accepted<'a>(&'a self, tenant: &'a Tenant, key: &'a str) -> Answering<'a, ()> {
        Box::pin(async move {
            let scope = TenantScope::of(tenant);
            let Some((cutoff_id, _, _)) = current(scope, key).await? else {
                return Ok(());
            };
            PostgresCutoffRepository
                .resolve_open(
                    scope,
                    cutoff_id,
                    ExceptionKind::DeliveryFailed,
                    "Terkirim ulang dan diterima penerima",
                    "system",
                )
                .await?;

            Ok(())
        })
    }
}
