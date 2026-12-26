//! What a locked period gives finance and what comes back: the export, its acknowledgement and
//! reconciliation, and the exception that opens a locked period again.

use std::collections::HashMap;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::domains::payroll::application::ports::{
    Advances, Claims, Deliveries, EarnedWages, Endpoint, Journal, Ports,
};
use crate::domains::payroll::domain::repositories::CutoffRepository;
use crate::domains::payroll::domain::{
    AuditAction, AuditEntry, Component, Cutoff, CutoffState, EXPORT_CONTRACT, Exception, ExceptionKind,
    ExceptionStatus, Export, Line, PayrollRefusal, Resolution, Snapshot, SnapshotState, contract_of, idempotency_key,
};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

pub const EXPORTED: &str = "hrms.payroll.cutoff_exported.v1";
pub const ACKNOWLEDGED: &str = "hrms.payroll.cutoff_acknowledged.v1";
/// Deprecated: published beside `REOPENED_V2` until nobody names it any more.
pub const REOPENED: &str = "hrms.payroll.cutoff_reopened.v1";
pub const REOPENED_V2: &str = "hrms.payroll.cutoff_reopened.v2";
pub const DEDUCTION_RECONCILED: &str = "hrms.payroll.deduction_reconciled.v1";

type Done<T> = laravel::Result<Result<T, PayrollRefusal>>;

/// One line as finance reads it. A period that holds BPJS, PPh 21 and THR (contract v2) also says
/// what the employer pays alongside and the rate rows and figures the amount came from.
/// `Rp 1.250.000`, as people write it in a note.
fn rupiah(amount: i64) -> String {
    let digits = amount.unsigned_abs().to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(digit);
    }

    format!("{}Rp {grouped}", if amount < 0 { "-" } else { "" })
}

fn line_json(line: &Line, statutory: bool) -> Value {
    let mut value = json!({
        "component": line.component.as_str(),
        "amount": line.amount,
        "taxable": line.taxable,
        "source_type": line.source_type,
        "source_id": line.source_id,
        "detail": line.detail,
    });
    if statutory {
        value["memo"] = json!(line.memo);
        value["basis"] = line.basis.clone().unwrap_or(Value::Null);
    }

    value
}

/// The document finance receives: every person's lines, and where each came from.
fn document(tenant: &Tenant, cutoff: &Cutoff, snapshot: &Snapshot, lines: &[Line], key: &str) -> Value {
    let mut order: Vec<u64> = Vec::new();
    let mut by_employee: HashMap<u64, Vec<&Line>> = HashMap::new();
    for line in lines {
        by_employee
            .entry(line.employee_id)
            .or_insert_with(|| {
                order.push(line.employee_id);
                Vec::new()
            })
            .push(line);
    }
    let statutory = contract_of(&snapshot.rule_version) != EXPORT_CONTRACT;
    let employees: Vec<Value> = order
        .iter()
        .filter_map(|id| by_employee.get(id).map(|theirs| (id, theirs)))
        .map(|(id, theirs)| {
            json!({
                "employee_id": id,
                "number": theirs[0].employee_number,
                "name": theirs[0].employee_name,
                "net": theirs.iter().map(|line| line.amount).sum::<i64>(),
                "lines": theirs.iter().map(|line| line_json(line, statutory)).collect::<Vec<_>>(),
            })
        })
        .collect();

    json!({
        "contract": contract_of(&snapshot.rule_version),
        "idempotency_key": key,
        "tenant": tenant.sso_tenant_id,
        "period": cutoff.period,
        "version": cutoff.version,
        "from": cutoff.from.to_string(),
        "to": cutoff.to.to_string(),
        "rule_version": snapshot.rule_version,
        "total": snapshot.total,
        "employees": employees,
    })
}

/// The document with the keys of every object in order. The database keeps an object's keys in its
/// own order, so the order they were built in is not the one the file is read back in; the
/// checksum and the file are both given in this one.
pub fn canonical(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();

            Value::Object(
                keys.into_iter()
                    .map(|key| (key.clone(), canonical(&map[key])))
                    .collect(),
            )
        }
        Value::Array(items) => Value::Array(items.iter().map(canonical).collect()),
        other => other.clone(),
    }
}

/// SHA-256 of the compact JSON of the document with its keys in order (see [`canonical`]).
fn checksum(payload: &Value) -> String {
    let bytes = serde_json::to_vec(&canonical(payload)).unwrap_or_default();

    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Gives finance the period. Asking again for the same version gives the same export, and writes
/// nothing.
pub async fn export(ports: &impl Ports, tenant: &Tenant, actor: &User, month: &str) -> Done<Export> {
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        ports.cutoffs().lock_period(scope, month).await?;
        let Some(mut cutoff) = ports.cutoffs().cutoff(scope, month).await? else {
            return Ok(Err(PayrollRefusal::UnknownCutoff));
        };
        if cutoff.state == CutoffState::Preview {
            return Ok(Err(PayrollRefusal::NotLocked));
        }
        if let Some(given) = ports.cutoffs().export(scope, cutoff.id, cutoff.version).await? {
            return Ok(Ok(given));
        }
        let Some(snapshot) = ports.cutoffs().snapshot(scope, cutoff.id, SnapshotState::Final).await? else {
            return Ok(Err(PayrollRefusal::NotPrepared));
        };
        let lines = ports.cutoffs().lines(scope, snapshot.id).await?;
        let key = idempotency_key(&tenant.sso_tenant_id, month, cutoff.version);
        let payload = document(tenant, &cutoff, &snapshot, &lines, &key);
        let given = ports
            .cutoffs()
            .add_export(
                scope,
                &Export {
                    id: 0,
                    cutoff_id: cutoff.id,
                    version: cutoff.version,
                    idempotency_key: key.clone(),
                    contract: contract_of(&snapshot.rule_version).to_owned(),
                    checksum: checksum(&payload),
                    payload,
                    created_by_sub: actor.sub.clone(),
                    acknowledged_ref: None,
                    acknowledged_total: None,
                    acknowledged_by_sub: None,
                    acknowledged_at: None,
                },
            )
            .await?;
        cutoff.state = CutoffState::Exported;
        ports.cutoffs().save_cutoff(scope, &cutoff).await?;
        let entry = AuditEntry {
            action: AuditAction::CutoffExported,
            subject: format!("payroll:{month}"),
            meta: json!({ "version": cutoff.version, "idempotency_key": key, "checksum": given.checksum }),
        };
        ports.journal().audit(tenant, actor, entry).await?;
        let payload = event_payload(&given, month, snapshot.total);
        let subject = format!("payroll:{month}");
        ports
            .journal()
            .publish(tenant, actor, EXPORTED, &subject, payload.clone())
            .await?;
        // The accounting system gets the document itself, and the address to acknowledge at. Sending
        // is done later, outside this transaction: a receiver that is down cannot undo the hand-over.
        ports
            .deliveries()
            .enqueue(tenant, EXPORTED, &key, &subject, delivery_payload(&given, payload))
            .await?;

        Ok(Ok(given))
    })
    .await
}

/// What the event of a hand-over says.
fn event_payload(given: &Export, month: &str, total: i64) -> Value {
    json!({
        "idempotency_key": given.idempotency_key,
        "checksum": given.checksum,
        "period": month,
        "version": given.version,
        "total": total,
    })
}

/// What the accounting system is sent: the event, with the document itself and where to acknowledge.
fn delivery_payload(given: &Export, mut event: Value) -> Value {
    event["contract"] = json!(given.contract);
    event["acknowledgement_path"] = json!(acknowledgement_path(&given.idempotency_key));
    event["document"] = given.payload.clone();

    event
}

/// Hand-overs made before the tenant had an accounting endpoint, or while it was off, that were
/// never sent. Only periods still waiting for finance's acknowledgement count: one that finance
/// acknowledged is settled, and sending it would only reopen what is closed.
#[derive(Debug)]
pub struct Unsent {
    pub period: String,
    pub version: u32,
    pub key: String,
    pub total: i64,
}

/// The hand-overs of the current versions that no delivery was ever made for.
pub async fn unsent(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Unsent>> {
    let mut found = Vec::new();
    for cutoff in ports.cutoffs().cutoffs(scope).await? {
        if cutoff.state != CutoffState::Exported {
            continue;
        }
        let Some(given) = ports.cutoffs().export(scope, cutoff.id, cutoff.version).await? else {
            continue;
        };
        if ports.deliveries().of(scope, &given.idempotency_key).await?.is_some() {
            continue;
        }
        found.push(Unsent {
            period: cutoff.period.clone(),
            version: cutoff.version,
            total: given.payload["total"].as_i64().unwrap_or(0),
            key: given.idempotency_key,
        });
    }
    found.sort_by(|one, other| one.period.cmp(&other.period));

    Ok(found)
}

/// Sends what [`unsent`] lists, on a person's say: nothing is sent when the endpoint is saved, so
/// that a tenant that connects an accounting system is not handed old payroll it did not ask for.
/// Each goes out under the key it was exported with, so a second call, or a call that overlaps
/// another, sends nothing twice. Nothing is sent, and the reason is given, while there is no active
/// endpoint. Returns the periods queued.
pub async fn send_unsent(ports: &impl Ports, tenant: &Tenant, actor: &User) -> Done<Vec<String>> {
    let scope = TenantScope::of(tenant);
    if ports.deliveries().endpoint(scope).await? != Endpoint::Active {
        return Ok(Err(PayrollRefusal::NoEndpoint));
    }

    laravel::db::transaction(async |_| {
        let mut queued = Vec::new();
        for one in unsent(ports, scope).await? {
            // The period is locked for the length of its own check, so that two people pressing the
            // button do not both read it as unsent; the key makes the second of them a no-op anyway.
            ports.cutoffs().lock_period(scope, &one.period).await?;
            let Some(cutoff) = ports.cutoffs().cutoff(scope, &one.period).await? else {
                continue;
            };
            let Some(given) = ports.cutoffs().export(scope, cutoff.id, cutoff.version).await? else {
                continue;
            };
            if cutoff.state != CutoffState::Exported || given.idempotency_key != one.key {
                continue;
            }
            let subject = format!("payroll:{}", one.period);
            let event = event_payload(&given, &one.period, one.total);
            if ports
                .deliveries()
                .enqueue(tenant, EXPORTED, &one.key, &subject, delivery_payload(&given, event))
                .await?
            {
                queued.push(one.period);
            }
        }
        if !queued.is_empty() {
            let entry = AuditEntry {
                action: AuditAction::DeliveriesQueued,
                subject: "payroll:deliveries".to_owned(),
                meta: json!({ "periods": queued }),
            };
            ports.journal().audit(tenant, actor, entry).await?;
        }

        Ok(Ok(queued))
    })
    .await
}

/// Where finance acknowledges a hand-over by key, as the bearer API has it.
pub fn acknowledgement_path(key: &str) -> String {
    format!("/api/v1/hrms/payroll/exports/{key}/acknowledgement")
}

/// What an acknowledgement did: the period, and whether it had been acknowledged under the same
/// reference already, in which case nothing was written.
#[derive(Debug)]
pub struct Acknowledged {
    pub cutoff: Cutoff,
    pub replayed: bool,
}

/// Finance says what it received. The same total acknowledges the period: its claims are paid and
/// its installments taken. Another total opens an exception and acknowledges nothing, since the
/// answer to a difference is to find it, not to export again.
pub async fn acknowledge(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    month: &str,
    reference: &str,
    received_total: i64,
) -> Done<Cutoff> {
    let done = acknowledge_at(ports, tenant, actor, month, None, reference, received_total).await?;

    Ok(done.map(|done| done.cutoff))
}

/// The same acknowledgement, asked for by the key of what finance was given, as another system does.
/// A key that is not one of this tenant's is not found, whoever's it is; one of an earlier version of
/// the period is refused, since the period was opened again.
pub async fn acknowledge_by_key(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    key: &str,
    reference: &str,
    received_total: i64,
) -> Done<Acknowledged> {
    let scope = TenantScope::of(tenant);
    let Some(export) = ports.cutoffs().export_by_key(scope, key).await? else {
        return Ok(Err(PayrollRefusal::UnknownExport));
    };
    let Some(cutoff) = ports.cutoffs().cutoff_by_id(scope, export.cutoff_id).await? else {
        return Ok(Err(PayrollRefusal::UnknownExport));
    };

    acknowledge_at(
        ports,
        tenant,
        actor,
        &cutoff.period,
        Some(export.version),
        reference,
        received_total,
    )
    .await
}

async fn acknowledge_at(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    month: &str,
    version: Option<u32>,
    reference: &str,
    received_total: i64,
) -> Done<Acknowledged> {
    let reference = reference.trim();
    if reference.is_empty() {
        return Ok(Err(PayrollRefusal::NeedsReference));
    }
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        ports.cutoffs().lock_period(scope, month).await?;
        let Some(mut cutoff) = ports.cutoffs().cutoff(scope, month).await? else {
            return Ok(Err(PayrollRefusal::UnknownCutoff));
        };
        if version.is_some_and(|asked| asked != cutoff.version) {
            return Ok(Err(PayrollRefusal::Superseded));
        }
        let Some(given) = ports.cutoffs().export(scope, cutoff.id, cutoff.version).await? else {
            return Ok(Err(PayrollRefusal::NotExported));
        };
        match cutoff.state {
            CutoffState::Preview | CutoffState::Locked => return Ok(Err(PayrollRefusal::NotExported)),
            CutoffState::Exported => {}
            CutoffState::Acknowledged => {
                // Sent again it must say the same, or the answer would confirm a total never taken.
                return Ok(if given.acknowledged_ref.as_deref() != Some(reference) {
                    Err(PayrollRefusal::DuplicateAck)
                } else if given.acknowledged_total != Some(received_total) {
                    Err(PayrollRefusal::OtherTotal)
                } else {
                    Ok(Acknowledged { cutoff, replayed: true })
                });
            }
        }
        let Some(snapshot) = ports.cutoffs().snapshot(scope, cutoff.id, SnapshotState::Final).await? else {
            return Ok(Err(PayrollRefusal::NotPrepared));
        };
        if received_total != snapshot.total {
            let difference = received_total.saturating_sub(snapshot.total);
            ports
                .cutoffs()
                .clear_open(scope, cutoff.id, ExceptionKind::ExportMismatch)
                .await?;
            ports
                .cutoffs()
                .add_exception(
                    scope,
                    &Exception {
                        id: 0,
                        cutoff_id: cutoff.id,
                        kind: ExceptionKind::ExportMismatch,
                        subject_id: None,
                        employee_id: None,
                        amount: difference,
                        status: ExceptionStatus::Open,
                        note: Some(format!("Referensi {reference}: diterima {}", rupiah(received_total))),
                        resolved_by_sub: None,
                        resolved_at: None,
                        opened_at: None,
                    },
                )
                .await?;
            let entry = AuditEntry {
                action: AuditAction::ExportMismatched,
                subject: format!("payroll:{month}"),
                meta: json!({ "version": cutoff.version, "reference": reference, "difference": difference }),
            };
            ports.journal().audit(tenant, actor, entry).await?;

            return Ok(Err(PayrollRefusal::TotalMismatch));
        }

        ports
            .cutoffs()
            .acknowledge_export(scope, given.id, reference, received_total, &actor.sub)
            .await?;
        let paid = ports.claims().settle(tenant, actor, cutoff.id, reference).await?;
        let settled = ports.advances().deduct(tenant, actor, cutoff.id).await?;
        let repaid = ports.early_wages().deduct(tenant, actor, cutoff.id).await?;
        let lines = ports.cutoffs().lines(scope, snapshot.id).await?;
        let taken = lines
            .iter()
            .filter(|line| line.component == Component::CashAdvance)
            .count();
        ports
            .cutoffs()
            .resolve_open(
                scope,
                cutoff.id,
                ExceptionKind::ExportMismatch,
                &format!("Total cocok pada pengakuan {reference}"),
                &actor.sub,
            )
            .await?;
        cutoff.state = CutoffState::Acknowledged;
        ports.cutoffs().save_cutoff(scope, &cutoff).await?;
        let entry = AuditEntry {
            action: AuditAction::CutoffAcknowledged,
            subject: format!("payroll:{month}"),
            meta: json!({
                "version": cutoff.version,
                "reference": reference,
                "claims_paid": paid,
                "installments_taken": taken,
                "advances_settled": settled,
                "withdrawals_repaid": repaid,
            }),
        };
        ports.journal().audit(tenant, actor, entry).await?;
        let subject = format!("payroll:{month}");
        let payload = json!({
            "period": month,
            "version": cutoff.version,
            "reference": reference,
            "total": received_total,
        });
        ports
            .journal()
            .publish(tenant, actor, ACKNOWLEDGED, &subject, payload)
            .await?;
        if taken > 0 {
            let payload =
                json!({ "period": month, "version": cutoff.version, "installments": taken, "settled": settled });
            ports
                .journal()
                .publish(tenant, actor, DEDUCTION_RECONCILED, &subject, payload)
                .await?;
        }

        Ok(Ok(Acknowledged {
            cutoff,
            replayed: false,
        }))
    })
    .await
}

/// Decides what becomes of an exception: an installment the pay could not carry is moved to the
/// end of its schedule or forgiven, and a difference in totals is noted as explained.
pub async fn resolve_exception(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: u64,
    decision: Resolution,
    note: &str,
) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let note = note.trim();

    laravel::db::transaction(async |_| {
        let Some(found) = ports.cutoffs().exception(scope, id).await? else {
            return Ok(Err(PayrollRefusal::UnknownException));
        };
        let Some(cutoff) = ports.cutoffs().cutoff_by_id(scope, found.cutoff_id).await? else {
            return Ok(Err(PayrollRefusal::UnknownCutoff));
        };
        ports.cutoffs().lock_period(scope, &cutoff.period).await?;
        let Some(found) = ports
            .cutoffs()
            .exception(scope, id)
            .await?
            .filter(|one| one.status == ExceptionStatus::Open)
        else {
            return Ok(Err(PayrollRefusal::AlreadyResolved));
        };
        match (found.kind, decision) {
            (ExceptionKind::DeductionFailed, Resolution::Postpone | Resolution::Waive) => {
                if !cutoff.state.is_fixed() {
                    return Ok(Err(PayrollRefusal::NotLocked));
                }
                let Some(installment) = found.subject_id else {
                    return Ok(Err(PayrollRefusal::Unresolvable));
                };
                if decision == Resolution::Waive && note.is_empty() {
                    return Ok(Err(PayrollRefusal::NeedsReason));
                }
                let done = if decision == Resolution::Postpone {
                    ports.advances().postpone(tenant, actor, installment).await?
                } else {
                    ports.advances().waive(tenant, actor, installment, note).await?
                };
                if !done {
                    return Ok(Err(PayrollRefusal::Unresolvable));
                }
            }
            (ExceptionKind::EwaDeductionFailed, Resolution::Postpone | Resolution::Waive) => {
                if !cutoff.state.is_fixed() {
                    return Ok(Err(PayrollRefusal::NotLocked));
                }
                let Some(withdrawal) = found.subject_id else {
                    return Ok(Err(PayrollRefusal::Unresolvable));
                };
                if decision == Resolution::Waive && note.is_empty() {
                    return Ok(Err(PayrollRefusal::NeedsReason));
                }
                let done = if decision == Resolution::Postpone {
                    ports
                        .early_wages()
                        .postpone(tenant, actor, withdrawal, &cutoff.period)
                        .await?
                } else {
                    ports.early_wages().waive(tenant, actor, withdrawal, note).await?
                };
                if !done {
                    return Ok(Err(PayrollRefusal::Unresolvable));
                }
            }
            (ExceptionKind::ExportMismatch | ExceptionKind::DeliveryFailed, Resolution::Dismiss) => {
                if note.is_empty() {
                    return Ok(Err(PayrollRefusal::NeedsReason));
                }
            }
            _ => return Ok(Err(PayrollRefusal::BadResolution)),
        }
        ports
            .cutoffs()
            .resolve_exception(scope, id, (!note.is_empty()).then_some(note), &actor.sub)
            .await?;
        let entry = AuditEntry {
            action: AuditAction::ExceptionResolved,
            subject: format!("payroll:{}", cutoff.period),
            meta: json!({
                "exception_id": id,
                "kind": found.kind,
                "decision": format!("{decision:?}").to_lowercase(),
                "subject_id": found.subject_id,
            }),
        };
        ports.journal().audit(tenant, actor, entry).await?;
        if found.kind == ExceptionKind::DeductionFailed {
            let payload = json!({
                "period": cutoff.period,
                "installment_id": found.subject_id,
                "amount": found.amount,
                "decision": format!("{decision:?}").to_lowercase(),
            });
            ports
                .journal()
                .publish(
                    tenant,
                    actor,
                    DEDUCTION_RECONCILED,
                    &format!("payroll:{}", cutoff.period),
                    payload,
                )
                .await?;
        }

        Ok(Ok(()))
    })
    .await
}

/// Opens a locked period again, with a reason. The snapshot it had is kept as it was, superseded;
/// what the period carried is let go, and what it had paid or taken is put back; the version goes
/// up, and the period is a preview that is composed and locked anew.
pub async fn reopen(ports: &impl Ports, tenant: &Tenant, actor: &User, month: &str, reason: &str) -> Done<Cutoff> {
    let reason = reason.trim();
    if reason.is_empty() {
        return Ok(Err(PayrollRefusal::NeedsReason));
    }
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        ports.cutoffs().lock_period(scope, month).await?;
        let Some(mut cutoff) = ports.cutoffs().cutoff(scope, month).await? else {
            return Ok(Err(PayrollRefusal::UnknownCutoff));
        };
        if !cutoff.state.may_reopen() {
            return Ok(Err(PayrollRefusal::NotLocked));
        }
        let was = cutoff.state;
        let (mut paid_back, mut taken_back, mut repaid_back) = (0, 0, 0);
        if was == CutoffState::Acknowledged {
            paid_back = ports.claims().reverse(tenant, actor, cutoff.id).await?;
            taken_back = ports.advances().reverse(tenant, actor, cutoff.id).await?;
            repaid_back = ports.early_wages().reverse(tenant, actor, cutoff.id).await?;
        }
        // What was on its way to the accounting system is no longer what finance should have.
        let sent = idempotency_key(&tenant.sso_tenant_id, month, cutoff.version);
        let called_off = ports.deliveries().cancel(scope, &sent).await?;
        let claims = ports.claims().detach(scope, cutoff.id).await?;
        let installments = ports.advances().detach(scope, cutoff.id).await?;
        let withdrawals = ports.early_wages().detach(scope, cutoff.id).await?;
        ports
            .cutoffs()
            .set_snapshot_state(scope, cutoff.id, SnapshotState::Final, SnapshotState::Superseded)
            .await?;
        let note = "Periode dibuka kembali";
        for kind in [
            ExceptionKind::DeductionFailed,
            ExceptionKind::EwaDeductionFailed,
            ExceptionKind::ExportMismatch,
            ExceptionKind::DeliveryFailed,
        ] {
            ports
                .cutoffs()
                .resolve_open(scope, cutoff.id, kind, note, &actor.sub)
                .await?;
        }
        let from_version = cutoff.version;
        cutoff.version += 1;
        cutoff.state = CutoffState::Preview;
        cutoff.prepared_by_sub = None;
        cutoff.prepared_at = None;
        cutoff.locked_by_sub = None;
        cutoff.locked_at = None;
        cutoff.reopen_reason = Some(reason.to_owned());
        cutoff.reopened_by_sub = Some(actor.sub.clone());
        ports.cutoffs().save_cutoff(scope, &cutoff).await?;
        let entry = AuditEntry {
            action: AuditAction::CutoffReopened,
            subject: format!("payroll:{month}"),
            meta: json!({
                "from_state": was.as_str(),
                "from_version": from_version,
                "to_version": cutoff.version,
                "reason": reason,
                "claims_released": claims,
                "installments_released": installments,
                "withdrawals_released": withdrawals,
                "payments_reversed": paid_back,
                "deductions_reversed": taken_back,
                "repayments_reversed": repaid_back,
                "delivery_called_off": called_off,
            }),
        };
        ports.journal().audit(tenant, actor, entry).await?;
        // Both in this transaction: the old one carries what the new one does not.
        let payload = json!({
            "period": month,
            "from_state": was.as_str(),
            "from_version": from_version,
            "to_version": cutoff.version,
        });
        let mut with_reason = payload.clone();
        with_reason["reason"] = json!(reason);
        let subject = format!("payroll:{month}");
        ports
            .journal()
            .publish(tenant, actor, REOPENED, &subject, with_reason)
            .await?;
        ports
            .journal()
            .publish(tenant, actor, REOPENED_V2, &subject, payload)
            .await?;

        Ok(Ok(cutoff))
    })
    .await
}
