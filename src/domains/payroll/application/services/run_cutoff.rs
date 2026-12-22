//! A period, previewed, checked, and locked. Locking fixes what the preview composed: the claims
//! and installments it carries are tied to the period, and nothing that happens later changes a
//! line.

use std::collections::{HashMap, HashSet};

use laravel::time::civil::Date;
use serde_json::json;

use crate::domains::cash_advance::deduction_cap;
use crate::domains::organization::{People as _, Person, Ports as _};
use crate::domains::payroll::application::ports::{Advances, Claims, EarnedWages, Journal, Ports, Statutory};
use crate::domains::payroll::application::services::figure_statutory;
use crate::domains::payroll::application::services::run_payroll::{self, Simulation};
use crate::domains::payroll::domain::repositories::{CutoffRepository, PayrollRepository};
use crate::domains::payroll::domain::{
    AuditAction, AuditEntry, Component, Cutoff, CutoffState, Exception, ExceptionKind, ExceptionStatus, Export, Line,
    PayrollRefusal, RULE_VERSION, RULE_VERSION_EWA, RULE_VERSION_STATUTORY, RULE_VERSION_TAX, Salary, Snapshot,
    SnapshotState, may_lock, previous_period, salary_on, spoken_date, spoken_period,
};
use crate::domains::reimbursement::request_reimbursement::rupiah;
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

pub const LOCKED: &str = "hrms.payroll.cutoff_locked.v1";

type Done<T> = laravel::Result<Result<T, PayrollRefusal>>;

/// What stands between a period and its lock, and what is only worth knowing.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Readiness {
    pub blockers: Vec<String>,
    pub warnings: Vec<String>,
}

/// A period as it stands: its row, the snapshot that counts, and what is open in it.
#[derive(Debug)]
pub struct Overview {
    pub from: Date,
    pub to: Date,
    pub cutoff: Option<Cutoff>,
    /// The draft of a preview, or the final snapshot of a locked period.
    pub snapshot: Option<Snapshot>,
    pub lines: Vec<Line>,
    pub exceptions: Vec<Exception>,
    pub readiness: Readiness,
}

/// Every period that has a row, the newest first.
pub async fn cutoffs(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Cutoff>> {
    ports.cutoffs().cutoffs(scope).await
}

/// What finance was given for the version a period is at, once it has been given.
pub async fn export_of(ports: &impl Ports, scope: TenantScope, cutoff: &Cutoff) -> laravel::Result<Option<Export>> {
    ports.cutoffs().export(scope, cutoff.id, cutoff.version).await
}

/// The days of a period: those it was locked with, or those the tenant's cut-off draws.
pub async fn window(ports: &impl Ports, scope: TenantScope, month: &str) -> laravel::Result<Option<(Date, Date)>> {
    run_payroll::days_of(ports, scope, month).await
}

pub async fn overview(ports: &impl Ports, scope: TenantScope, month: &str) -> Done<Overview> {
    let Some((from, to)) = window(ports, scope, month).await? else {
        return Ok(Err(PayrollRefusal::BadMonth));
    };
    let cutoff = ports.cutoffs().cutoff(scope, month).await?;
    let (snapshot, lines, exceptions) = match &cutoff {
        Some(cutoff) => {
            let state = if cutoff.state == CutoffState::Preview {
                SnapshotState::Draft
            } else {
                SnapshotState::Final
            };
            let snapshot = ports.cutoffs().snapshot(scope, cutoff.id, state).await?;
            let lines = match &snapshot {
                Some(snapshot) => ports.cutoffs().lines(scope, snapshot.id).await?,
                None => Vec::new(),
            };

            (snapshot, lines, ports.cutoffs().exceptions(scope, cutoff.id).await?)
        }
        None => (None, Vec::new(), Vec::new()),
    };
    let readiness = match readiness(ports, scope, month).await? {
        Ok(readiness) => readiness,
        Err(refusal) => return Ok(Err(refusal)),
    };

    Ok(Ok(Overview {
        from,
        to,
        cutoff,
        snapshot,
        lines,
        exceptions,
        readiness,
    }))
}

/// What has to be settled before a period may be locked, and what is only worth a look.
pub async fn readiness(ports: &impl Ports, scope: TenantScope, month: &str) -> Done<Readiness> {
    let simulation = match run_payroll::simulate(ports, scope, month).await? {
        Ok(simulation) => simulation,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let unsettled = &simulation.unsettled;
    let mut readiness = Readiness::default();
    let mut blocker = |count: u32, what: &str| {
        if count > 0 {
            readiness.blockers.push(format!("{count} {what}"));
        }
    };
    blocker(
        unsettled.pending_leave,
        "pengajuan cuti di periode ini belum diputuskan.",
    );
    blocker(
        unsettled.pending_overtime,
        "pengajuan lembur di periode ini belum diputuskan.",
    );
    blocker(
        unsettled.unconfirmed_overtime,
        "lembur disetujui tanpa absen pulang yang bisa dipastikan.",
    );
    blocker(
        unsettled.coming_overtime,
        "lembur disetujui untuk hari yang belum tiba.",
    );
    if !unsettled.without_salary.is_empty() {
        readiness.blockers.push(format!(
            "Karyawan aktif belum punya gaji: {}.",
            unsettled.without_salary.join(", ")
        ));
    }
    if !unsettled.left_without_date.is_empty() {
        readiness.blockers.push(format!(
            "Karyawan berhenti tanpa tanggal berhenti: {}.",
            unsettled.left_without_date.join(", ")
        ));
    }
    // The month before, and any earlier one opened again: what such a period carried is free until
    // it is locked once more, and a later lock would take it a second time.
    let before = previous_period(month);
    let mut drafts: Vec<String> = ports
        .cutoffs()
        .cutoffs(scope)
        .await?
        .into_iter()
        .filter(|one| one.state == CutoffState::Preview && one.period.as_str() < month)
        .filter(|one| one.version > 1 || Some(&one.period) == before.as_ref())
        .map(|one| one.period)
        .collect();
    drafts.sort();
    for draft in drafts {
        readiness.blockers.push(format!(
            "Periode {draft} masih berupa draf. Kunci atau selesaikan dulu."
        ));
    }

    if simulation.to >= tenancy::today() {
        readiness.warnings.push(format!(
            "Periode ini baru berakhir pada {}. Setelah dikunci, lembur dan cuti tanpa upah untuk hari di periode ini tidak bisa diajukan atau disetujui lagi.",
            spoken_date(simulation.to)
        ));
    }
    if !unsettled.partly_without_salary.is_empty() {
        readiness.warnings.push(format!(
            "Sebagian hari tanpa gaji: {}.",
            unsettled.partly_without_salary.join(", ")
        ));
    }
    let mut owing = ports.advances().owing(scope).await?;
    owing.extend(ports.early_wages().owing(scope).await?);
    let leaving: Vec<String> = ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .filter(|person| person.has_left && owing.contains(&person.id))
        .map(|person| person.name)
        .collect();
    if !leaving.is_empty() {
        readiness.warnings.push(format!(
            "Berhenti dengan sisa kasbon atau penarikan upah lebih awal, yang diselesaikan di luar sistem: {}.",
            leaving.join(", ")
        ));
    }
    let (from, to) = (simulation.from, simulation.to);
    if ports.statutory().enabled(scope).await? {
        let mut salaries: HashMap<u64, Vec<Salary>> = HashMap::new();
        for salary in ports.payroll().salaries(scope).await? {
            salaries.entry(salary.employee_id).or_default().push(salary);
        }
        let claims = ports.claims().payable(scope, to).await?;
        let taxable = ports.claims().taxable(scope).await?;
        if let Some(figured) =
            figure_statutory::assess(ports, scope, month, &simulation, &salaries, &claims, &taxable).await?
        {
            readiness.blockers.extend(figured.blockers);
            readiness.warnings.extend(figured.warnings);
        }
    }
    let unanswered = ports.early_wages().unsettled(scope).await?;
    if unanswered > 0 {
        readiness.warnings.push(format!(
            "{unanswered} penarikan upah lebih awal belum diketahui hasilnya di penyedia. Yang belum dibayar tidak dipotong."
        ));
    }
    let waiting = ports.claims().pending_between(scope, from, to).await?;
    if waiting > 0 {
        readiness
            .warnings
            .push(format!("{waiting} klaim reimbursement menunggu keputusan."));
    }

    Ok(Ok(readiness))
}

/// What one preview is made of.
struct Composed {
    lines: Vec<Line>,
    /// Installments the pay could not carry, with the employee they are of.
    failed: Vec<(u64, u64, i64)>,
    /// The same for withdrawals of earned wage: employee, withdrawal and what it takes.
    failed_ewa: Vec<(u64, u64, i64)>,
    /// BPJS, PPh 21 and THR are in the lines.
    statutory: bool,
}

fn line(person: &Person, component: Component, amount: i64) -> Line {
    Line {
        id: 0,
        employee_id: person.id,
        employee_number: person.number.clone(),
        employee_name: person.name.clone(),
        component,
        amount,
        source_type: String::new(),
        source_id: None,
        taxable: false,
        detail: String::new(),
        memo: 0,
        basis: None,
    }
}

async fn compose(
    ports: &impl Ports,
    scope: TenantScope,
    month: &str,
    simulation: &Simulation,
) -> laravel::Result<Composed> {
    let to = simulation.to;
    let mut salaries: HashMap<u64, Vec<Salary>> = HashMap::new();
    for salary in ports.payroll().salaries(scope).await? {
        salaries.entry(salary.employee_id).or_default().push(salary);
    }
    let people: HashMap<u64, Person> = ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .map(|person| (person.id, person))
        .collect();
    let claims = ports.claims().payable(scope, to).await?;
    let taxable = ports.claims().taxable(scope).await?;
    let assessed = figure_statutory::assess(ports, scope, month, simulation, &salaries, &claims, &taxable).await?;
    let mut lines = Vec::new();
    let mut pay_of: HashMap<u64, i64> = HashMap::new();
    for row in &simulation.rows {
        let pay = &row.pay;
        // What an installment may take is figured on what is left after BPJS and PPh 21.
        let statutory = assessed
            .as_ref()
            .and_then(|assessed| assessed.outcomes.get(&row.person.id));
        pay_of.insert(
            row.person.id,
            pay.total + statutory.map_or(0, |outcome| outcome.effect()),
        );
        if let Some(outcome) = statutory {
            lines.extend(figure_statutory::lines(&row.person, outcome));
        }
        lines.push(Line {
            source_type: "salary".to_owned(),
            source_id: salaries
                .get(&row.person.id)
                .and_then(|theirs| salary_on(theirs, to))
                .map(|salary| salary.id),
            taxable: true,
            detail: format!("{} dari {} hari kerja", pay.paid_days, pay.working_days),
            ..line(&row.person, Component::BasePay, pay.base_pay)
        });
        if pay.unpaid_deduction != 0 {
            lines.push(Line {
                source_type: "leave".to_owned(),
                taxable: true,
                detail: format!("{} hari cuti tanpa upah", pay.unpaid_days),
                ..line(&row.person, Component::UnpaidLeave, -pay.unpaid_deduction)
            });
        }
        if pay.overtime_pay != 0 {
            lines.push(Line {
                source_type: "overtime".to_owned(),
                taxable: true,
                detail: format!("{:.2} jam lembur setara", f64::from(pay.weighted_overtime) / 120.0),
                ..line(&row.person, Component::Overtime, pay.overtime_pay)
            });
        }
    }

    for claim in claims {
        let Some(person) = people.get(&claim.employee_id) else {
            continue;
        };
        let agreed = (claim.worth() != claim.amount)
            .then(|| format!(" · disetujui {} dari {}", rupiah(claim.worth()), rupiah(claim.amount)));
        let room = if agreed.is_some() { 100 } else { 150 };
        let description: String = claim.description.chars().take(room).collect();
        lines.push(Line {
            source_type: "reimbursement_claim".to_owned(),
            source_id: Some(claim.id),
            taxable: taxable.contains(&claim.category_id),
            detail: format!(
                "{description} ({}){}",
                spoken_date(claim.expense_date),
                agreed.unwrap_or_default()
            ),
            ..line(person, Component::Reimbursement, claim.worth())
        });
    }

    let percent = ports.advances().deduction_percent(scope).await?;
    let mut room: HashMap<u64, i64> = HashMap::new();
    let mut failed = Vec::new();
    for (employee_id, installment) in ports.advances().due(scope, month).await? {
        let Some(person) = people.get(&employee_id) else {
            continue;
        };
        let left = room
            .entry(employee_id)
            .or_insert_with(|| deduction_cap(pay_of.get(&employee_id).copied().unwrap_or(0), percent));
        if installment.amount <= *left {
            *left -= installment.amount;
            lines.push(Line {
                source_type: "cash_advance_installment".to_owned(),
                source_id: Some(installment.id),
                detail: if installment.interest > 0 {
                    format!(
                        "Cicilan ke-{} kasbon, bulan {} (pokok {} + bunga {})",
                        installment.number,
                        spoken_period(&installment.period),
                        rupiah(installment.principal),
                        rupiah(installment.interest)
                    )
                } else {
                    format!(
                        "Cicilan ke-{} kasbon, bulan {}",
                        installment.number,
                        spoken_period(&installment.period)
                    )
                },
                ..line(person, Component::CashAdvance, -installment.amount)
            });
        } else {
            failed.push((employee_id, installment.id, installment.amount));
        }
    }
    // Withdrawals of earned wage come after installments, from what is left of the same room.
    let mut failed_ewa = Vec::new();
    for withdrawal in ports.early_wages().due(scope, month).await? {
        let Some(person) = people.get(&withdrawal.employee_id) else {
            continue;
        };
        let owed = withdrawal.owed();
        let left = room
            .entry(withdrawal.employee_id)
            .or_insert_with(|| deduction_cap(pay_of.get(&withdrawal.employee_id).copied().unwrap_or(0), percent));
        if owed <= *left {
            *left -= owed;
            lines.push(Line {
                source_type: "earned_wage_withdrawal".to_owned(),
                source_id: Some(withdrawal.id),
                detail: format!(
                    "Penarikan upah {} (pokok {} + biaya {})",
                    spoken_date(withdrawal.requested_on),
                    rupiah(withdrawal.amount),
                    rupiah(withdrawal.owed() - withdrawal.amount)
                ),
                basis: Some(json!({
                    "withdrawal_id": withdrawal.id,
                    "period": withdrawal.period,
                    "requested_on": withdrawal.requested_on.to_string(),
                    "amount": withdrawal.amount,
                    "fee": withdrawal.fee,
                    "fee_bearer": withdrawal.fee_bearer.as_str(),
                })),
                ..line(person, Component::Ewa, -owed)
            });
        } else {
            failed_ewa.push((withdrawal.employee_id, withdrawal.id, owed));
        }
    }
    lines.sort_by(|one, other| {
        (&one.employee_name, one.employee_id, one.component.as_str()).cmp(&(
            &other.employee_name,
            other.employee_id,
            other.component.as_str(),
        ))
    });

    Ok(Composed {
        lines,
        failed,
        failed_ewa,
        statutory: assessed.is_some(),
    })
}

/// Composes what the period would pay, and keeps it as the draft of the period. Composing again
/// writes over the draft; a period that is locked is never touched.
pub async fn prepare(ports: &impl Ports, tenant: &Tenant, actor: &User, month: &str) -> Done<Cutoff> {
    let scope = TenantScope::of(tenant);
    let simulation = match run_payroll::simulate(ports, scope, month).await? {
        Ok(simulation) => simulation,
        Err(refusal) => return Ok(Err(refusal)),
    };

    laravel::db::transaction(async |_| {
        ports.cutoffs().lock_period(scope, month).await?;
        let mut cutoff = match ports.cutoffs().cutoff(scope, month).await? {
            Some(held) if held.state.is_fixed() => return Ok(Err(PayrollRefusal::AlreadyFinal)),
            Some(held) => held,
            None => {
                ports
                    .cutoffs()
                    .add_cutoff(scope, month, simulation.from, simulation.to, &actor.sub)
                    .await?
            }
        };
        let composed = compose(ports, scope, month, &simulation).await?;
        let has_ewa = composed.lines.iter().any(|line| line.component == Component::Ewa);
        let has_tax = composed.lines.iter().any(|line| {
            matches!(
                line.component,
                Component::TaxAllowance | Component::Pph21Surcharge | Component::Pph26 | Component::LoanBenefit
            )
        });
        let rule_version = if has_tax {
            RULE_VERSION_TAX
        } else if has_ewa {
            RULE_VERSION_EWA
        } else if composed.statutory {
            RULE_VERSION_STATUTORY
        } else {
            RULE_VERSION
        };
        let snapshot = ports
            .cutoffs()
            .replace_draft(scope, cutoff.id, cutoff.version, rule_version, &composed.lines)
            .await?;
        for kind in [ExceptionKind::DeductionFailed, ExceptionKind::EwaDeductionFailed] {
            ports.cutoffs().clear_open(scope, cutoff.id, kind).await?;
        }
        let failures = composed
            .failed
            .iter()
            .map(|one| (ExceptionKind::DeductionFailed, one))
            .chain(
                composed
                    .failed_ewa
                    .iter()
                    .map(|one| (ExceptionKind::EwaDeductionFailed, one)),
            );
        for (kind, (employee_id, subject_id, amount)) in failures {
            ports
                .cutoffs()
                .add_exception(
                    scope,
                    &Exception {
                        id: 0,
                        cutoff_id: cutoff.id,
                        kind,
                        subject_id: Some(*subject_id),
                        employee_id: Some(*employee_id),
                        amount: *amount,
                        status: ExceptionStatus::Open,
                        note: None,
                        resolved_by_sub: None,
                        resolved_at: None,
                        opened_at: None,
                    },
                )
                .await?;
        }
        cutoff.from = simulation.from;
        cutoff.to = simulation.to;
        cutoff.prepared_by_sub = Some(actor.sub.clone());
        cutoff.prepared_at = Some(laravel::now().timestamp());
        ports.cutoffs().save_cutoff(scope, &cutoff).await?;
        let entry = AuditEntry {
            action: AuditAction::CutoffPrepared,
            subject: format!("payroll:{month}"),
            meta: json!({
                "version": cutoff.version,
                "snapshot_id": snapshot.id,
                "lines": composed.lines.len(),
                "total": snapshot.total,
                "failed_deductions": composed.failed.len(),
                "failed_ewa_deductions": composed.failed_ewa.len(),
            }),
        };
        ports.journal().audit(tenant, actor, entry).await?;

        Ok(Ok(cutoff))
    })
    .await
}

/// Two compositions of a period are the same when their lines are, whatever their ids and order.
fn comparable(lines: &[Line]) -> Vec<Line> {
    let mut lines: Vec<Line> = lines.iter().map(|line| Line { id: 0, ..line.clone() }).collect();
    lines.sort_by_cached_key(|line| {
        (
            line.employee_id,
            line.component.as_str(),
            line.source_type.clone(),
            line.source_id,
            line.amount,
            line.memo,
            line.detail.clone(),
        )
    });

    lines
}

/// Fixes the preview: the period carries what the draft says, and nothing else moves it. It takes
/// someone other than whoever composed the preview, and nothing unsettled in the period.
pub async fn lock(ports: &impl Ports, tenant: &Tenant, actor: &User, month: &str) -> Done<Cutoff> {
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        ports.cutoffs().lock_period(scope, month).await?;
        let Some(mut cutoff) = ports.cutoffs().cutoff(scope, month).await? else {
            return Ok(Err(PayrollRefusal::UnknownCutoff));
        };
        if cutoff.state != CutoffState::Preview {
            return Ok(Err(PayrollRefusal::NotPreview));
        }
        let Some(snapshot) = ports
            .cutoffs()
            .snapshot(scope, cutoff.id, SnapshotState::Draft)
            .await?
            .filter(|snapshot| snapshot.version == cutoff.version)
        else {
            return Ok(Err(PayrollRefusal::NotPrepared));
        };
        ports.cutoffs().hold_inputs(scope).await?;
        let blockers = match readiness(ports, scope, month).await? {
            Ok(readiness) => readiness.blockers.len(),
            Err(refusal) => return Ok(Err(refusal)),
        };
        let prepared_by = cutoff.prepared_by_sub.clone().unwrap_or_default();
        if let Err(refusal) = may_lock(&prepared_by, &actor.sub, blockers) {
            return Ok(Err(refusal));
        }

        let lines = ports.cutoffs().lines(scope, snapshot.id).await?;
        let carried = |component: Component| -> Vec<u64> {
            lines
                .iter()
                .filter(|line| line.component == component)
                .filter_map(|line| line.source_id)
                .collect()
        };
        let claims = carried(Component::Reimbursement);
        let installments = carried(Component::CashAdvance);
        let withdrawals = carried(Component::Ewa);
        let open = ports.cutoffs().exceptions(scope, cutoff.id).await?;
        let failed_of = |kind: ExceptionKind| -> Vec<u64> {
            open.iter()
                .filter(|one| one.kind == kind && one.status == ExceptionStatus::Open)
                .filter_map(|one| one.subject_id)
                .collect()
        };
        let failed = failed_of(ExceptionKind::DeductionFailed);
        let failed_ewa = failed_of(ExceptionKind::EwaDeductionFailed);

        // Composed again from what holds now: anything agreed to, taken back or recorded since the
        // preview stops the lock, before anything is tied.
        let simulation = match run_payroll::simulate(ports, scope, month).await? {
            Ok(simulation) => simulation,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let now = compose(ports, scope, month, &simulation).await?;
        let shown = |kind: ExceptionKind| {
            let mut shown: Vec<(u64, u64, i64)> = open
                .iter()
                .filter(|one| one.kind == kind && one.status == ExceptionStatus::Open)
                .filter_map(|one| Some((one.employee_id?, one.subject_id?, one.amount)))
                .collect();
            shown.sort_unstable();

            shown
        };
        let sorted = |mut failures: Vec<(u64, u64, i64)>| {
            failures.sort_unstable();

            failures
        };
        if (simulation.from, simulation.to) != (cutoff.from, cutoff.to)
            || comparable(&lines) != comparable(&now.lines)
            || shown(ExceptionKind::DeductionFailed) != sorted(now.failed)
            || shown(ExceptionKind::EwaDeductionFailed) != sorted(now.failed_ewa)
        {
            return Ok(Err(PayrollRefusal::Stale));
        }
        let tied = ports.claims().attach(scope, &claims, cutoff.id).await?;
        let taken = ports.advances().attach(scope, &installments, cutoff.id).await?;
        let marked = ports.advances().fail(scope, &failed, cutoff.id).await?;
        let repaid = ports.early_wages().attach(scope, &withdrawals, cutoff.id).await?;
        let unrepaid = ports.early_wages().fail(scope, &failed_ewa, cutoff.id).await?;
        laravel::abort_unless(
            tied == claims.len() as u64
                && taken == installments.len() as u64
                && marked == failed.len() as u64
                && repaid == withdrawals.len() as u64
                && unrepaid == failed_ewa.len() as u64,
            409,
        )?;

        ports
            .cutoffs()
            .set_snapshot_state(scope, cutoff.id, SnapshotState::Draft, SnapshotState::Final)
            .await?;
        cutoff.state = CutoffState::Locked;
        cutoff.locked_by_sub = Some(actor.sub.clone());
        cutoff.locked_at = Some(laravel::now().timestamp());
        ports.cutoffs().save_cutoff(scope, &cutoff).await?;
        let employees = lines.iter().map(|line| line.employee_id).collect::<HashSet<_>>().len();
        let entry = AuditEntry {
            action: AuditAction::CutoffLocked,
            subject: format!("payroll:{month}"),
            meta: json!({
                "version": cutoff.version,
                "snapshot_id": snapshot.id,
                "total": snapshot.total,
                "claims": claims.len(),
                "installments": installments.len(),
                "failed_deductions": failed.len(),
                "withdrawals": withdrawals.len(),
                "failed_ewa_deductions": failed_ewa.len(),
            }),
        };
        ports.journal().audit(tenant, actor, entry).await?;
        let payload = json!({
            "period": month,
            "version": cutoff.version,
            "rule_version": snapshot.rule_version,
            "total": snapshot.total,
            "employees": employees,
            "lines": lines.len(),
        });
        ports
            .journal()
            .publish(tenant, actor, LOCKED, &format!("payroll:{month}"), payload)
            .await?;

        Ok(Ok(cutoff))
    })
    .await
}
