//! A period as attendance, leave and overtime have it.

use laravel::time::civil::Date;

use crate::domains::attendance::{self, DayKind, manage_calendar};
use crate::domains::leave::{self, LeaveStatus, request_leave};
use crate::domains::overtime::{self, OvertimeStatus, request_overtime};
use crate::domains::payroll::application::ports::{Overtime, Records, Worked};
use crate::domains::payroll::domain::Unpaid;
use crate::shared::tenancy::TenantScope;

pub struct DomainRecords;

impl Records for DomainRecords {
    async fn days(
        &self,
        scope: TenantScope,
        employee_id: u64,
        from: Date,
        to: Date,
    ) -> laravel::Result<Vec<(Date, DayKind)>> {
        manage_calendar::day_kinds(&attendance::ports(), scope, employee_id, from, to).await
    }

    async fn worked(&self, scope: TenantScope, from: Date, to: Date) -> laravel::Result<Worked> {
        let mut worked = Worked::default();
        let leave = leave::ports();
        for one in request_leave::book(&leave, scope, from, to).await? {
            match one.request.status {
                LeaveStatus::Pending => worked.pending_leave += 1,
                LeaveStatus::Approved if !one.request.paid => {
                    let stretch = Unpaid {
                        from: one.request.starts_on,
                        to: one.request.ends_on,
                        half: one.request.portion.is_some(),
                    };
                    worked.unpaid.push((one.request.employee_id, stretch));
                }
                LeaveStatus::Approved | LeaveStatus::Rejected | LeaveStatus::Cancelled => {}
            }
        }
        for line in request_overtime::lines(&overtime::ports(), scope, None, from, to).await? {
            match line.request.status {
                OvertimeStatus::Pending => worked.pending_overtime += 1,
                OvertimeStatus::Approved => worked.overtime.push(Overtime {
                    employee_id: line.request.employee_id,
                    day: line.request.work_date,
                    weighted: line.worth.map(|worth| worth.weighted),
                    unconfirmed: line.worth.is_some_and(|worth| worth.flag.is_some()),
                }),
                OvertimeStatus::Rejected | OvertimeStatus::Cancelled => {}
            }
        }

        Ok(worked)
    }
}
