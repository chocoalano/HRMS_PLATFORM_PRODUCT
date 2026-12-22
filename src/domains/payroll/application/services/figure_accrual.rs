//! Where one person's pay stands today: what they have earned in the period they are in, what the
//! whole period would pay, and what is certain to be taken from it. Earned wage access draws on
//! this; nothing is written.

use std::collections::{HashMap, HashSet};

use laravel::time::ToSpan;
use laravel::time::civil::Date;

use crate::domains::earned_wage::Standing;
use crate::domains::organization::{People as _, Ports as _};
use crate::domains::payroll::application::ports::{Advances, Claims, Ports, Records};
use crate::domains::payroll::application::services::figure_statutory;
use crate::domains::payroll::application::services::run_payroll::{self, Row, Simulation, Unsettled};
use crate::domains::payroll::domain::repositories::{CutoffRepository, PayrollRepository};
use crate::domains::payroll::domain::{Cutoff, Inputs, Unpaid, compute, salary_on, window};
use crate::shared::tenancy::TenantScope;

/// The pay period `day` falls in, as `YYYY-MM`, with its days.
fn period_of(day: Date, cutoff: Option<u8>, kept: &[Cutoff]) -> Option<(String, Date, Date)> {
    let first = Date::new(day.year(), day.month(), 1).ok()?;
    [
        first,
        first.checked_add(1.month()).ok()?,
        first.checked_sub(1.month()).ok()?,
    ]
    .into_iter()
    .map(|month| format!("{:04}-{:02}", month.year(), month.month()))
    .find_map(|key| {
        let (from, to) = window(&key, cutoff, kept)?;

        (from <= day && day <= to).then_some((key, from, to))
    })
}

/// `None` when they are not employed, have no salary in force, or the period cannot be worked out.
pub async fn standing(
    ports: &impl Ports,
    scope: TenantScope,
    employee_id: u64,
    today: Date,
) -> laravel::Result<Option<Standing>> {
    let cutoff = run_payroll::cutoff(ports, scope).await?;
    let kept = ports.cutoffs().cutoffs(scope).await?;
    let Some((month, from, to)) = period_of(today, cutoff, &kept) else {
        return Ok(None);
    };
    let Some(person) = ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .find(|person| person.id == employee_id && person.here())
    else {
        return Ok(None);
    };
    let salaries: Vec<_> = ports
        .payroll()
        .salaries(scope)
        .await?
        .into_iter()
        .filter(|one| one.employee_id == employee_id)
        .collect();
    if salary_on(&salaries, to).is_none() && salary_on(&salaries, today).is_none() {
        return Ok(None);
    }
    let days = ports.records().days(scope, employee_id, from, to).await?;
    let unpaid: Vec<Unpaid> = ports
        .records()
        .worked(scope, from, to)
        .await?
        .unpaid
        .into_iter()
        .filter(|(employee, _)| *employee == employee_id)
        .map(|(_, one)| one)
        .collect();
    let whole = compute(&Inputs {
        days: &days,
        joined_on: person.joined_on,
        left_on: person.left_on,
        salaries: &salaries,
        unpaid: &unpaid,
        overtime: &[],
    });
    // Only the days up to today were worked: the first day not yet worked is where employment stops.
    let tomorrow = today.tomorrow().unwrap_or(today);
    let so_far = compute(&Inputs {
        left_on: Some(person.left_on.map_or(tomorrow, |left| left.min(tomorrow))),
        days: &days,
        joined_on: person.joined_on,
        salaries: &salaries,
        unpaid: &unpaid,
        overtime: &[],
    });

    let installments: i64 = ports
        .advances()
        .due(scope, &month)
        .await?
        .into_iter()
        .filter(|(employee, _)| *employee == employee_id)
        .map(|(_, installment)| installment.amount)
        .sum();
    let deduction_percent = ports.advances().deduction_percent(scope).await?;
    let statutory = {
        let simulation = Simulation {
            from,
            to,
            rows: vec![Row {
                person: person.clone(),
                grade: None,
                pay: whole,
            }],
            unsettled: Unsettled::default(),
        };
        let by_person: HashMap<u64, Vec<_>> = HashMap::from([(employee_id, salaries.clone())]);
        let claims: Vec<_> = ports
            .claims()
            .payable(scope, to)
            .await?
            .into_iter()
            .filter(|claim| claim.employee_id == employee_id)
            .collect();
        let taxable: HashSet<u64> = ports.claims().taxable(scope).await?;
        figure_statutory::assess(ports, scope, &month, &simulation, &by_person, &claims, &taxable)
            .await?
            .and_then(|assessed| assessed.outcomes.get(&employee_id).map(|one| one.thr() - one.effect()))
            .unwrap_or(0)
            .max(0)
    };

    Ok(Some(Standing {
        period: month,
        from,
        to,
        earned: (so_far.base_pay - so_far.unpaid_deduction).max(0),
        monthly: whole.total.max(0),
        installments,
        statutory,
        deduction_percent,
    }))
}
