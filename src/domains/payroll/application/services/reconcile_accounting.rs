//! What the accounting system was given for each period, and what it says it received: the snapshot's
//! total, the acknowledged total, the difference, how long exceptions have been open, and whether
//! the delivery was taken. A delivery taken is received, not acknowledged.

use crate::domains::integrations::Delivery;
use crate::domains::payroll::application::ports::{Deliveries, Endpoint, Ports};
use crate::domains::payroll::application::services::bridge_export::{self, Unsent};
use crate::domains::payroll::application::services::run_cutoff;
use crate::domains::payroll::domain::repositories::CutoffRepository;
use crate::domains::payroll::domain::{Cutoff, ExceptionKind, ExceptionStatus, SnapshotState};
use crate::shared::tenancy::TenantScope;

/// Periods the report goes back over.
const PERIODS: usize = 24;
const DAY: i64 = 86_400;

/// An exception that is still open, and for how long.
#[derive(Debug)]
pub struct Open {
    pub kind: ExceptionKind,
    pub amount: i64,
    pub days: i64,
}

#[derive(Debug)]
pub struct Row {
    pub cutoff: Cutoff,
    /// What the period came to once its figures were fixed.
    pub snapshot_total: Option<i64>,
    pub acknowledged_total: Option<i64>,
    pub acknowledged_ref: Option<String>,
    /// What finance received less what the snapshot says: nothing when it was acknowledged, the
    /// difference it reported when it was not. `None` while nothing was reported.
    pub difference: Option<i64>,
    pub exported: bool,
    pub open: Vec<Open>,
    pub delivery: Option<Delivery>,
}

impl Row {
    pub fn oldest_days(&self) -> Option<i64> {
        self.open.iter().map(|one| one.days).max()
    }
}

#[derive(Debug)]
pub struct Reconciliation {
    pub rows: Vec<Row>,
    pub open_mismatches: usize,
    pub open_failed_deliveries: usize,
    /// The sum of the differences that are open, in rupiah.
    pub open_difference: i64,
    /// Hand-overs that were never sent, as when the endpoint was connected after they were made.
    pub unsent: Vec<Unsent>,
    pub endpoint: Endpoint,
}

pub async fn report(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Reconciliation> {
    let now = laravel::now().timestamp().as_second();
    let mut rows = Vec::new();
    for cutoff in run_cutoff::cutoffs(ports, scope).await?.into_iter().take(PERIODS) {
        let snapshot_total = ports
            .cutoffs()
            .snapshot(scope, cutoff.id, SnapshotState::Final)
            .await?
            .map(|snapshot| snapshot.total);
        let export = ports.cutoffs().export(scope, cutoff.id, cutoff.version).await?;
        let delivery = match &export {
            Some(export) => ports.deliveries().of(scope, &export.idempotency_key).await?,
            None => None,
        };
        let open: Vec<Open> = ports
            .cutoffs()
            .exceptions(scope, cutoff.id)
            .await?
            .into_iter()
            .filter(|one| {
                one.status == ExceptionStatus::Open
                    && matches!(one.kind, ExceptionKind::ExportMismatch | ExceptionKind::DeliveryFailed)
            })
            .map(|one| Open {
                kind: one.kind,
                amount: one.amount,
                days: one.opened_at.map_or(0, |at| ((now - at.as_second()) / DAY).max(0)),
            })
            .collect();
        let acknowledged_total = export.as_ref().and_then(|export| export.acknowledged_total);
        let difference = match (acknowledged_total, snapshot_total) {
            (Some(received), Some(total)) => Some(received - total),
            _ => open
                .iter()
                .find(|one| one.kind == ExceptionKind::ExportMismatch)
                .map(|one| one.amount),
        };
        rows.push(Row {
            snapshot_total,
            acknowledged_ref: export.as_ref().and_then(|export| export.acknowledged_ref.clone()),
            exported: export.is_some(),
            acknowledged_total,
            difference,
            open,
            delivery,
            cutoff,
        });
    }
    let open_of = |kind: ExceptionKind| {
        rows.iter()
            .flat_map(|row| &row.open)
            .filter(|one| one.kind == kind)
            .count()
    };

    Ok(Reconciliation {
        unsent: bridge_export::unsent(ports, scope).await?,
        endpoint: ports.deliveries().endpoint(scope).await?,
        open_mismatches: open_of(ExceptionKind::ExportMismatch),
        open_failed_deliveries: open_of(ExceptionKind::DeliveryFailed),
        open_difference: rows
            .iter()
            .flat_map(|row| &row.open)
            .filter(|one| one.kind == ExceptionKind::ExportMismatch)
            .map(|one| one.amount.abs())
            .sum(),
        rows,
    })
}
