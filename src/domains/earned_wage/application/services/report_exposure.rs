//! What the company has paid out early and not yet taken back, which is its risk: by period, by
//! person, and what failed or is not known.

use std::collections::{BTreeMap, HashMap};

use serde_json::json;

use crate::domains::earned_wage::application::ports::{Journal, Ports};
use crate::domains::earned_wage::domain::repositories::EarnedWageRepository;
use crate::domains::earned_wage::domain::{AuditAction, AuditEntry, Repayment, Withdrawal, WithdrawalStatus};
use crate::domains::organization::{People as _, Ports as _};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

/// A line of the report: what is exposed, and in how many withdrawals.
#[derive(Debug, PartialEq, Eq)]
pub struct Tally {
    pub key: String,
    pub name: String,
    pub withdrawals: usize,
    pub owed: i64,
}

#[derive(Debug)]
pub struct Exposure {
    /// Paid out and not yet taken back.
    pub outstanding: i64,
    /// Sent with no answer: the money may have gone, and is not counted above.
    pub in_doubt: i64,
    pub by_period: Vec<Tally>,
    pub by_employee: Vec<Tally>,
    /// What failed or is not known and waits for a person at finance.
    pub attention: Vec<Withdrawal>,
    /// Repayments a period could not carry.
    pub failed_repayments: usize,
    pub names: HashMap<u64, (String, String)>,
}

pub async fn report(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Exposure> {
    let all = ports.earned_wage().all(scope).await?;
    let names: HashMap<u64, (String, String)> = ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .map(|person| (person.id, (person.number, person.name)))
        .collect();
    let mut by_period: BTreeMap<String, (usize, i64)> = BTreeMap::new();
    let mut by_employee: BTreeMap<u64, (usize, i64)> = BTreeMap::new();
    let (mut outstanding, mut in_doubt, mut failed_repayments) = (0, 0, 0);
    for one in &all {
        match one.status {
            WithdrawalStatus::Paid if one.repayment.owes() => {
                outstanding += one.owed();
                let period = by_period.entry(one.period.clone()).or_default();
                *period = (period.0 + 1, period.1 + one.owed());
                let person = by_employee.entry(one.employee_id).or_default();
                *person = (person.0 + 1, person.1 + one.owed());
                if one.repayment == Repayment::Failed {
                    failed_repayments += 1;
                }
            }
            WithdrawalStatus::Unknown | WithdrawalStatus::Requested => in_doubt += one.owed(),
            _ => {}
        }
    }
    let mut by_employee: Vec<Tally> = by_employee
        .into_iter()
        .map(|(id, (withdrawals, owed))| {
            let (number, name) = names.get(&id).cloned().unwrap_or_default();
            Tally {
                key: number,
                name,
                withdrawals,
                owed,
            }
        })
        .collect();
    by_employee.sort_by(|one, other| other.owed.cmp(&one.owed).then(one.name.cmp(&other.name)));

    Ok(Exposure {
        outstanding,
        in_doubt,
        by_period: by_period
            .into_iter()
            .rev()
            .map(|(period, (withdrawals, owed))| Tally {
                name: period.clone(),
                key: period,
                withdrawals,
                owed,
            })
            .collect(),
        by_employee,
        attention: all.into_iter().filter(Withdrawal::needs_attention).collect(),
        failed_repayments,
        names,
    })
}

/// Notes that the figures left the application.
pub async fn record_export(ports: &impl Ports, tenant: &Tenant, actor: &User, rows: usize) -> laravel::Result<()> {
    let entry = AuditEntry {
        action: AuditAction::ExposureExported,
        subject: "earned_wage:exposure".to_owned(),
        meta: json!({ "rows": rows }),
    };

    ports.journal().audit(tenant, Some(actor), entry).await
}
