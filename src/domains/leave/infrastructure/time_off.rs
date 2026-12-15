//! Approved leave, as attendance asks for it.

use laravel::time::ToSpan;
use laravel::time::civil::Date;

use crate::domains::attendance::{Away, TimeOff};
use crate::domains::leave::domain::repositories::LeaveRepository;
use crate::domains::leave::domain::{LeaveStatus, Portion};
use crate::domains::leave::infrastructure::postgres_leave_repository::PostgresLeaveRepository;
use crate::domains::organization::{self, Answering, People as _, Ports as _};
use crate::shared::tenancy::TenantScope;

pub struct LeaveTimeOff;

impl TimeOff for LeaveTimeOff {
    fn away(&self, scope: TenantScope, from: Date, to: Date) -> Answering<'_, Vec<(u64, Date, Away)>> {
        Box::pin(async move {
            let mut days = Vec::new();
            for request in PostgresLeaveRepository.requests_between(scope, from, to).await? {
                if request.status != LeaveStatus::Approved {
                    continue;
                }
                let part = match request.portion {
                    None => Away::Day,
                    Some(Portion::FirstHalf) => Away::FirstHalf,
                    Some(Portion::SecondHalf) => Away::SecondHalf,
                };
                let mut day = request.starts_on.max(from);
                while day <= request.ends_on.min(to) {
                    days.push((request.employee_id, day, part));
                    day = day.checked_add(1.day())?;
                }
            }

            let collective = PostgresLeaveRepository.collective_days(scope, from, to).await?;
            if !collective.is_empty() {
                for person in organization::ports().people().all(scope).await? {
                    let theirs = collective.iter().filter(|one| one.takes(person.id));
                    days.extend(theirs.map(|one| (person.id, one.day, Away::Day)));
                }
            }

            Ok(days)
        })
    }
}
