//! What `statutory` adds to a period: BPJS, THR and PPh 21, asked for the people of the simulation
//! and written as lines. The year so far comes from the periods already locked.

use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

use crate::domains::organization::Person;
use crate::domains::payroll::application::ports::{Advances, Ports, Statutory};
use crate::domains::payroll::application::services::run_payroll::Simulation;
use crate::domains::payroll::domain::repositories::CutoffRepository;
use crate::domains::payroll::domain::{Component, CutoffState, Line, Salary, SnapshotState, salary_on, spoken_date};
use crate::domains::reimbursement::Claim;
use crate::domains::reimbursement::request_reimbursement::rupiah;
use crate::domains::statutory::{Assessment, ContributionKind, Lent, Outcome, Request, Worker, Ytd};
use crate::shared::tenancy::TenantScope;

/// What the tax of the year has taken and counted so far, by employee, from the final snapshots of
/// the year's earlier periods; and the earlier months that have none.
pub async fn year_to_date(
    ports: &impl Ports,
    scope: TenantScope,
    month: &str,
) -> laravel::Result<(HashMap<u64, Ytd>, Vec<String>)> {
    let (year, number) = month.split_once('-').unwrap_or(("", "0"));
    let number: u32 = number.parse().unwrap_or(0);
    let mut found: HashMap<u64, Ytd> = HashMap::new();
    let mut seen = HashSet::new();
    for cutoff in ports.cutoffs().cutoffs(scope).await? {
        let fixed = matches!(
            cutoff.state,
            CutoffState::Locked | CutoffState::Exported | CutoffState::Acknowledged
        );
        if !fixed || !cutoff.period.starts_with(year) || cutoff.period.as_str() >= month {
            continue;
        }
        let Some(snapshot) = ports.cutoffs().snapshot(scope, cutoff.id, SnapshotState::Final).await? else {
            continue;
        };
        seen.insert(cutoff.period.clone());
        for line in ports.cutoffs().lines(scope, snapshot.id).await? {
            if line.component != Component::Pph21 {
                continue;
            }
            let theirs = found.entry(line.employee_id).or_default();
            *theirs = theirs.with_month(-line.amount, line.basis.as_ref().unwrap_or(&Value::Null));
        }
    }
    let without = (1..number)
        .map(|earlier| format!("{year}-{earlier:02}"))
        .filter(|period| !seen.contains(period))
        .collect();

    Ok((found, without))
}

/// What the people of a period come to in BPJS, THR and PPh 21; nothing when the tenant has not
/// switched them on.
pub async fn assess(
    ports: &impl Ports,
    scope: TenantScope,
    month: &str,
    simulation: &Simulation,
    salaries: &HashMap<u64, Vec<Salary>>,
    claims: &[Claim],
    taxable: &HashSet<u64>,
) -> laravel::Result<Option<Assessment>> {
    if !ports.statutory().enabled(scope).await? {
        return Ok(None);
    }
    let (before, without) = year_to_date(ports, scope, month).await?;
    let lent = ports.advances().lent(scope, month).await?;
    let workers: Vec<Worker> = simulation
        .rows
        .iter()
        .filter_map(|row| {
            let wage = salary_on(salaries.get(&row.person.id)?, simulation.to)
                .map(|salary| salary.basic + salary.fixed_allowance)?;
            let theirs = claims.iter().filter(|claim| claim.employee_id == row.person.id);

            Some(Worker {
                employee_id: row.person.id,
                joined_on: row.person.joined_on,
                left_on: row.person.left_on,
                wage,
                pay: row.pay.total,
                taxable_extra: theirs
                    .clone()
                    .filter(|claim| taxable.contains(&claim.category_id))
                    .map(Claim::worth)
                    .sum(),
                cash: row.pay.total + theirs.map(Claim::worth).sum::<i64>(),
                before: before.get(&row.person.id).copied().unwrap_or_default(),
                lent: lent
                    .get(&row.person.id)
                    .map(|&(opening, interest)| Lent { opening, interest })
                    .unwrap_or_default(),
            })
        })
        .collect();
    let request = Request {
        month: month.to_owned(),
        to: simulation.to,
        names: simulation
            .rows
            .iter()
            .map(|row| (row.person.id, row.person.name.clone()))
            .collect(),
        workers,
    };
    let mut assessment = ports.statutory().assess(scope, &request).await?;
    let settling = assessment
        .outcomes
        .values()
        .any(|outcome| outcome.tax.as_ref().is_some_and(|tax| tax.last));
    if settling && !without.is_empty() {
        assessment.warnings.push(format!(
            "PPh 21 akhir tahun dihitung dari periode yang sudah dikunci. Belum ada periode terkunci untuk: {}. Penghasilan dan pajak bulan itu tidak ikut.",
            without.join(", ")
        ));
    }

    Ok(Some(assessment))
}

fn percent(bps: i64) -> String {
    match (bps / 100, bps % 100) {
        (whole, 0) => format!("{whole}%"),
        (whole, fraction) if fraction % 10 == 0 => format!("{whole},{}%", fraction / 10),
        (whole, fraction) => format!("{whole},{fraction:02}%"),
    }
}

fn label(kind: ContributionKind) -> &'static str {
    match kind {
        ContributionKind::Health => "BPJS Kesehatan",
        ContributionKind::Jht => "BPJS JHT",
        ContributionKind::Jp => "BPJS JP",
        ContributionKind::Jkk => "BPJS JKK",
        ContributionKind::Jkm => "BPJS JKM",
    }
}

fn at(person: &Person, component: Component, amount: i64) -> Line {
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

/// The lines of one person: what they pay to BPJS, what the employer pays, THR and PPh 21.
pub fn lines(person: &Person, outcome: &Outcome) -> Vec<Line> {
    let mut lines = Vec::new();
    for holiday in &outcome.holidays {
        lines.push(Line {
            source_type: "thr_event".to_owned(),
            source_id: Some(holiday.event_id),
            taxable: true,
            detail: format!("THR {} ({})", holiday.name, spoken_date(holiday.holiday_on)),
            basis: Some(json!({ "event": holiday.name, "holiday_on": holiday.holiday_on.to_string() })),
            ..at(person, Component::Thr, holiday.amount)
        });
    }
    for one in &outcome.contributions {
        let rate = |index: usize| one.rates.get(index).and_then(|row| row["value"].as_i64()).unwrap_or(0);
        let basis = Some(json!({
            "kind": one.kind.as_str(),
            "base": one.base,
            "employee": one.employee,
            "employer": one.employer,
            "rates": one.rates,
        }));
        if one.employee > 0 {
            lines.push(Line {
                source_type: "bpjs".to_owned(),
                detail: format!("{} {} dari {}", label(one.kind), percent(rate(0)), rupiah(one.base)),
                basis: basis.clone(),
                ..at(person, Component::Bpjs, -one.employee)
            });
        }
        if one.employer > 0 {
            let employer = match one.kind {
                ContributionKind::Jkk | ContributionKind::Jkm => rate(0),
                _ => rate(1),
            };
            lines.push(Line {
                source_type: "bpjs".to_owned(),
                detail: format!(
                    "{} pemberi kerja {} dari {}",
                    label(one.kind),
                    percent(employer),
                    rupiah(one.base)
                ),
                memo: one.employer,
                basis,
                ..at(person, Component::EmployerContribution, 0)
            });
        }
    }
    if let Some(one) = &outcome.loan_benefit {
        lines.push(Line {
            source_type: "loan_benefit".to_owned(),
            taxable: true,
            detail: format!(
                "Manfaat pinjaman bunga rendah: biaya dana {} ({}) dikurangi bunga dibayar {}",
                rupiah(one.cost),
                percent(one.rate["value"].as_i64().unwrap_or(0)),
                rupiah(one.paid)
            ),
            memo: one.benefit,
            basis: Some(json!({
                "cost": one.cost,
                "interest_paid": one.paid,
                "benefit": one.benefit,
                "rates": [one.rate],
            })),
            ..at(person, Component::LoanBenefit, 0)
        });
    }
    if let Some(tax) = &outcome.tax {
        if tax.art26 {
            lines.push(Line {
                source_type: "pph26".to_owned(),
                detail: format!(
                    "PPh Pasal 26 final {} dari bruto {}",
                    percent(tax.working["bps"].as_i64().unwrap_or(0)),
                    rupiah(tax.gross)
                ),
                basis: Some(tax.working.clone()),
                ..at(person, Component::Pph26, -tax.amount)
            });
            if outcome.tax_borne && tax.amount != 0 {
                lines.push(Line {
                    source_type: "pph26".to_owned(),
                    detail: "PPh Pasal 26 ditanggung perusahaan, tidak digross-up".to_owned(),
                    ..at(person, Component::TaxBorne, tax.amount)
                });
            }

            return lines;
        }
        if outcome.allowance != 0 {
            lines.push(Line {
                source_type: "pph21".to_owned(),
                taxable: true,
                detail: format!(
                    "Tunjangan PPh 21 (gross-up): sama dengan pajak {}; pajak ini ikut menjadi penghasilan bruto",
                    rupiah(outcome.allowance)
                ),
                basis: Some(json!({ "allowance": outcome.allowance, "gross_before_allowance": tax.working["gross_before_allowance"] })),
                ..at(person, Component::TaxAllowance, outcome.allowance)
            });
        }
        let detail = match tax.working["method"].as_str() {
            Some("ter") => format!(
                "PPh 21 tarif efektif kategori {} {} dari bruto {}",
                tax.working["category"].as_str().unwrap_or("-"),
                percent(tax.working["bps"].as_i64().unwrap_or(0)),
                rupiah(tax.gross)
            ),
            _ => format!(
                "PPh 21 akhir tahun: terutang setahun {} dikurangi yang sudah dipotong {}",
                rupiah(tax.working["annual_tax"].as_i64().unwrap_or(0)),
                rupiah(tax.working["withheld_before"].as_i64().unwrap_or(0))
            ),
        };
        lines.push(Line {
            source_type: "pph21".to_owned(),
            detail,
            basis: Some(tax.working.clone()),
            ..at(person, Component::Pph21, -tax.amount)
        });
        if tax.surcharge != 0 {
            lines.push(Line {
                source_type: "pph21".to_owned(),
                detail: format!(
                    "Tambahan 20% PPh 21 karena belum punya NPWP maupun NIK (UU PPh Pasal 21 ayat 5a): {} dari {}",
                    percent(
                        tax.surcharge_rate
                            .as_ref()
                            .and_then(|row| row["value"].as_i64())
                            .unwrap_or(0)
                    ),
                    rupiah(tax.amount)
                ),
                basis: Some(json!({ "tax": tax.amount, "rates": tax.surcharge_rate.iter().collect::<Vec<_>>() })),
                ..at(person, Component::Pph21Surcharge, -tax.surcharge)
            });
        }
        let borne = tax.amount + tax.surcharge;
        if outcome.tax_borne && outcome.allowance == 0 && !outcome.gross_up && borne != 0 {
            lines.push(Line {
                source_type: "pph21".to_owned(),
                detail: "PPh 21 ditanggung perusahaan, tidak digross-up".to_owned(),
                ..at(person, Component::TaxBorne, borne)
            });
        }
    }

    lines
}
