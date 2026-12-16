//! What employees and finance read of the periods: one's own breakdown, and the reports.

use std::collections::HashSet;

use laravel::time::civil::{Date, date};
use serde_json::json;

use crate::domains::organization::{People as _, Ports as _};
use crate::domains::payroll::application::ports::{Advances, CategoryUse, Claims, Journal, Ports, Statutory};
use crate::domains::payroll::application::services::run_cutoff;
use crate::domains::payroll::domain::repositories::CutoffRepository;
use crate::domains::payroll::domain::{
    AuditAction, AuditEntry, Component, Cutoff, CutoffState, Line, PayrollRefusal, Snapshot, SnapshotState,
};
use crate::domains::statutory::{Slip, Taxpayer};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, PayrollRefusal>>;

/// A period one person was paid in, as they see it.
#[derive(Debug)]
pub struct Breakdown {
    pub cutoff: Cutoff,
    pub snapshot: Snapshot,
    pub lines: Vec<Line>,
}

impl Breakdown {
    pub fn net(&self) -> i64 {
        self.lines.iter().map(|line| line.amount).sum()
    }
}

/// The periods whose breakdown a person may see: those handed to finance, the newest first.
pub async fn breakdowns_of(
    ports: &impl Ports,
    scope: TenantScope,
    employee_id: u64,
) -> laravel::Result<Vec<Breakdown>> {
    let mut seen = Vec::new();
    for cutoff in ports.cutoffs().cutoffs(scope).await? {
        if !matches!(cutoff.state, CutoffState::Exported | CutoffState::Acknowledged) {
            continue;
        }
        let Some(snapshot) = ports.cutoffs().snapshot(scope, cutoff.id, SnapshotState::Final).await? else {
            continue;
        };
        let lines: Vec<Line> = ports
            .cutoffs()
            .lines(scope, snapshot.id)
            .await?
            .into_iter()
            .filter(|line| line.employee_id == employee_id)
            .collect();
        if !lines.is_empty() {
            seen.push(Breakdown {
                cutoff,
                snapshot,
                lines,
            });
        }
    }

    Ok(seen)
}

/// Opens one's breakdown of a period, and keeps that it was opened.
pub async fn open_breakdown(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee_id: u64,
    month: &str,
) -> Done<Breakdown> {
    let scope = TenantScope::of(tenant);
    let Some(found) = breakdowns_of(ports, scope, employee_id)
        .await?
        .into_iter()
        .find(|one| one.cutoff.period == month)
    else {
        return Ok(Err(PayrollRefusal::UnknownCutoff));
    };

    laravel::db::transaction(async |_| {
        ports
            .cutoffs()
            .add_slip_view(scope, found.snapshot.id, employee_id)
            .await?;
        let entry = AuditEntry {
            action: AuditAction::PayslipViewed,
            subject: format!("payroll:{month}"),
            meta: json!({ "employee_id": employee_id, "snapshot_id": found.snapshot.id }),
        };
        ports.journal().audit(tenant, actor, entry).await?;

        Ok(())
    })
    .await?;

    Ok(Ok(found))
}

/// What a period came to, by what it is made of.
#[derive(Debug)]
pub struct PeriodFigures {
    pub cutoff: Cutoff,
    pub total: i64,
    pub employees: usize,
    pub unpaid_leave: i64,
    pub overtime: i64,
    pub reimbursement: i64,
    pub cash_advance: i64,
    /// What was taken back for wages drawn early. Negative, as in the snapshot.
    pub ewa: i64,
    /// How many times it was opened again.
    pub reopened: u32,
    pub open_exceptions: usize,
    /// What each person's lines came to, in the order of the snapshot.
    pub people: Vec<PersonFigures>,
}

/// What a period came to for one person.
#[derive(Debug, PartialEq, Eq)]
pub struct PersonFigures {
    pub number: String,
    pub name: String,
    pub unpaid_leave: i64,
    pub overtime: i64,
    pub reimbursement: i64,
    pub cash_advance: i64,
    pub ewa: i64,
    pub net: i64,
}

fn people_of(lines: &[Line]) -> Vec<PersonFigures> {
    let mut people: Vec<(u64, PersonFigures)> = Vec::new();
    for line in lines {
        let at = match people.iter().position(|(id, _)| *id == line.employee_id) {
            Some(at) => at,
            None => {
                people.push((
                    line.employee_id,
                    PersonFigures {
                        number: line.employee_number.clone(),
                        name: line.employee_name.clone(),
                        unpaid_leave: 0,
                        overtime: 0,
                        reimbursement: 0,
                        cash_advance: 0,
                        ewa: 0,
                        net: 0,
                    },
                ));
                people.len() - 1
            }
        };
        let one = &mut people[at].1;
        one.net += line.amount;
        match line.component {
            Component::UnpaidLeave => one.unpaid_leave += line.amount,
            Component::Overtime => one.overtime += line.amount,
            Component::Reimbursement => one.reimbursement += line.amount,
            Component::CashAdvance => one.cash_advance += line.amount,
            Component::Ewa => one.ewa += line.amount,
            _ => {}
        }
    }

    people.into_iter().map(|(_, one)| one).collect()
}

/// How long approved claims have waited to be paid.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Aging {
    pub up_to_30: (usize, i64),
    pub up_to_60: (usize, i64),
    pub older: (usize, i64),
}

#[derive(Debug)]
pub struct Report {
    pub periods: Vec<PeriodFigures>,
    pub aging: Aging,
    pub category_use: Vec<CategoryUse>,
    pub year: i32,
    /// What is still owed on advances being taken back.
    pub outstanding_advances: i64,
}

/// The periods' figures, the claims still waiting, the limits used, and what is owed on advances.
pub async fn report(ports: &impl Ports, scope: TenantScope, today: Date) -> laravel::Result<Report> {
    let mut periods = Vec::new();
    for cutoff in run_cutoff::cutoffs(ports, scope).await?.into_iter().take(12) {
        let state = if cutoff.state == CutoffState::Preview {
            SnapshotState::Draft
        } else {
            SnapshotState::Final
        };
        let lines = match ports.cutoffs().snapshot(scope, cutoff.id, state).await? {
            Some(snapshot) => ports.cutoffs().lines(scope, snapshot.id).await?,
            None => Vec::new(),
        };
        let sum = |component: Component| -> i64 {
            lines
                .iter()
                .filter(|line| line.component == component)
                .map(|line| line.amount)
                .sum()
        };
        let open_exceptions = ports
            .cutoffs()
            .exceptions(scope, cutoff.id)
            .await?
            .iter()
            .filter(|one| one.status == crate::domains::payroll::domain::ExceptionStatus::Open)
            .count();
        periods.push(PeriodFigures {
            total: lines.iter().map(|line| line.amount).sum(),
            employees: lines.iter().map(|line| line.employee_id).collect::<HashSet<_>>().len(),
            unpaid_leave: sum(Component::UnpaidLeave),
            overtime: sum(Component::Overtime),
            reimbursement: sum(Component::Reimbursement),
            cash_advance: sum(Component::CashAdvance),
            ewa: sum(Component::Ewa),
            people: people_of(&lines),
            reopened: cutoff.version.saturating_sub(1),
            open_exceptions,
            cutoff,
        });
    }

    let mut aging = Aging::default();
    for claim in ports.claims().payable(scope, today).await? {
        let waited = (today - claim.expense_date).get_days();
        let bucket = if waited <= 30 {
            &mut aging.up_to_30
        } else if waited <= 60 {
            &mut aging.up_to_60
        } else {
            &mut aging.older
        };
        bucket.0 += 1;
        bucket.1 += claim.worth();
    }
    let year = i32::from(today.year());
    let category_use = ports
        .claims()
        .category_use(scope, date(today.year(), 1, 1), date(today.year(), 12, 31))
        .await?;

    Ok(Report {
        periods,
        aging,
        category_use,
        year,
        outstanding_advances: ports.advances().outstanding(scope).await?,
    })
}

/// What a person's locked periods of a year add up to, split the way the template of the withholding
/// slip (BPA1) asks for it. Everything is read from the lines of the snapshots; nothing is figured.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filing {
    /// The first and the last month of the year they were taxed PPh 21 in, 1 to 12.
    pub first_month: Option<u32>,
    pub last_month: Option<u32>,
    /// Base pay less unpaid leave.
    pub salary: i64,
    /// The tax allowance of a gross up, which the template has the tax office figure itself.
    pub allowance: i64,
    /// Overtime and the claims that are taxed.
    pub other: i64,
    /// What the employer pays for BPJS Kesehatan, JKK and JKM, which is income.
    pub insurance: i64,
    /// The benefit of loans below the company's cost.
    pub natura: i64,
    /// THR.
    pub bonus: i64,
    /// What the employee paid to JHT and JP.
    pub pension: i64,
    /// What the lines took as PPh 21 over the year.
    pub withheld: i64,
    /// The gross the tax was figured on, as the lines kept it.
    pub counted_gross: i64,
    /// Months a domestic taxpayer, when the year was figured as a part of one.
    pub subject_months: Option<u32>,
    pub position: Option<String>,
    pub foreign_national: bool,
    pub gross_up: bool,
}

impl Filing {
    /// What the template's gross columns add up to.
    pub fn columns_total(&self) -> i64 {
        self.salary + self.other + self.insurance + self.natura + self.bonus
    }

    /// What the gross of the lines has that the columns do not: nothing, when it is all explained.
    pub fn unexplained(&self) -> i64 {
        self.counted_gross - self.allowance - self.columns_total()
    }

    fn take(&mut self, month: u32, line: &Line) {
        let basis = line.basis.as_ref();
        let number = |name: &str| basis.and_then(|basis| basis[name].as_i64()).unwrap_or(0);
        match line.component {
            Component::BasePay | Component::UnpaidLeave => self.salary += line.amount,
            Component::Overtime => self.other += line.amount,
            Component::Reimbursement if line.taxable => self.other += line.amount,
            Component::Thr => self.bonus += line.amount,
            Component::TaxAllowance => self.allowance += line.amount,
            Component::LoanBenefit => self.natura += line.memo,
            Component::EmployerContribution => {
                if basis
                    .and_then(|basis| basis["kind"].as_str())
                    .is_some_and(|kind| matches!(kind, "health" | "jkk" | "jkm"))
                {
                    self.insurance += line.memo;
                }
            }
            Component::Pph21 => {
                self.first_month = Some(self.first_month.map_or(month, |first| first.min(month)));
                self.last_month = Some(self.last_month.map_or(month, |last| last.max(month)));
                self.pension += number("pension");
                self.withheld -= line.amount;
                self.counted_gross += number("gross");
                if let Some(months) = basis.and_then(|basis| basis["subject_months"].as_u64()) {
                    self.subject_months = u32::try_from(months).ok();
                }
            }
            _ => {}
        }
    }
}

/// One person's year of PPh 21, for the file of withholding data.
#[derive(Debug)]
pub struct WithholdingRow {
    pub employee_number: String,
    pub employee_name: String,
    pub taxpayer: Taxpayer,
    pub nik: String,
    pub npwp: String,
    /// The year's figures, once the person's last period of the year is locked.
    pub slip: Option<Slip>,
    pub filing: Filing,
}

#[derive(Debug)]
pub struct Withholding {
    pub year: i32,
    /// The locked periods of the year.
    pub periods: Vec<String>,
    pub rows: Vec<WithholdingRow>,
}

/// The year's PPh 21 of everyone taxed in its locked periods, from what the snapshots kept. A
/// person whose year is not settled yet has no figures. NIK and NPWP are in full: whoever opens
/// this has it on the record.
pub async fn withholding(ports: &impl Ports, scope: TenantScope, year: i32) -> laravel::Result<Withholding> {
    let prefix = format!("{year}-");
    let mut periods = Vec::new();
    let mut found: Vec<(u64, String, String, Option<Slip>, Filing)> = Vec::new();
    let mut at: std::collections::HashMap<u64, usize> = std::collections::HashMap::new();
    let mut cutoffs = ports.cutoffs().cutoffs(scope).await?;
    cutoffs.sort_by(|one, other| one.period.cmp(&other.period));
    for cutoff in cutoffs {
        let fixed = matches!(
            cutoff.state,
            CutoffState::Locked | CutoffState::Exported | CutoffState::Acknowledged
        );
        if !fixed || !cutoff.period.starts_with(&prefix) {
            continue;
        }
        let Some(snapshot) = ports.cutoffs().snapshot(scope, cutoff.id, SnapshotState::Final).await? else {
            continue;
        };
        periods.push(cutoff.period.clone());
        let month: u32 = cutoff.period.get(5..7).and_then(|text| text.parse().ok()).unwrap_or(0);
        let lines = ports.cutoffs().lines(scope, snapshot.id).await?;
        for line in lines.iter().filter(|line| line.component == Component::Pph21) {
            let slip = line
                .basis
                .as_ref()
                .and_then(|basis| Slip::of_last_period(basis, -line.amount));
            match at.get(&line.employee_id).copied() {
                Some(index) if slip.is_some() => found[index].3 = slip,
                Some(_) => {}
                None => {
                    at.insert(line.employee_id, found.len());
                    found.push((
                        line.employee_id,
                        line.employee_number.clone(),
                        line.employee_name.clone(),
                        slip,
                        Filing::default(),
                    ));
                }
            }
        }
        // Everything else the period paid them, for the people who were taxed in it.
        let taxed: HashSet<u64> = lines
            .iter()
            .filter(|line| line.component == Component::Pph21)
            .map(|line| line.employee_id)
            .collect();
        for line in lines.iter().filter(|line| taxed.contains(&line.employee_id)) {
            if let Some(&index) = at.get(&line.employee_id) {
                found[index].4.take(month, line);
            }
        }
    }
    let identities = ports.statutory().identities(scope).await?;
    let profiles = ports.statutory().profiles(scope).await?;
    let positions: std::collections::HashMap<u64, Option<String>> = ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .map(|person| (person.id, person.position))
        .collect();
    let rows = found
        .into_iter()
        .map(|(id, number, name, slip, mut filing)| {
            let (taxpayer, ids) = identities.get(&id).cloned().unwrap_or_default();
            let profile = profiles.get(&id).copied().unwrap_or_default();
            filing.position = positions.get(&id).cloned().flatten();
            filing.foreign_national = profile.foreign_national;
            filing.gross_up = profile.tax_borne && profile.gross_up;

            WithholdingRow {
                employee_number: number,
                employee_name: name,
                taxpayer,
                nik: ids.nik.unwrap_or_default(),
                npwp: ids.npwp.unwrap_or_default(),
                slip,
                filing,
            }
        })
        .collect();

    Ok(Withholding { year, periods, rows })
}

/// Records that the withholding data of a year was given out: it holds NIK and NPWP in full.
pub async fn record_withholding_export(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    year: i32,
    rows: usize,
) -> laravel::Result<()> {
    let entry = AuditEntry {
        action: AuditAction::WithholdingExported,
        subject: format!("payroll:withholding:{year}"),
        meta: json!({ "year": year, "rows": rows }),
    };

    ports.journal().audit(tenant, actor, entry).await
}
