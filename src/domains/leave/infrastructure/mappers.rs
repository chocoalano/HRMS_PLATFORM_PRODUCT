//! Rows to what the domain works with.

use super::records;
use crate::domains::leave::domain::{CollectiveDay, Days, LeaveRequest, LeaveType, LedgerEntry, TypeDetails};

fn whole(number: i32) -> u16 {
    u16::try_from(number).unwrap_or(0)
}

impl From<records::LeaveType> for LeaveType {
    fn from(row: records::LeaveType) -> Self {
        Self {
            id: row.id,
            details: TypeDetails {
                name: row.name,
                paid: row.paid,
                has_balance: row.has_balance,
                half_day: row.half_day,
                max_days: row.max_days.map(whole),
                default_days: whole(row.default_days),
                accrual: row.accrual,
                accrues_from: row.accrues_from,
                carry_max: row.carry_max.map(whole),
                carry_expiry_month: row.carry_expiry_month.and_then(|month| u8::try_from(month).ok()),
                carry_since: row.carry_since,
                min_service_months: whole(row.min_service_months),
                needs_attachment: row.needs_attachment,
                employment_types: row
                    .employment_types
                    .split(',')
                    .filter(|word| !word.is_empty())
                    .map(str::to_owned)
                    .collect(),
            },
            archived: row.archived_at.is_some(),
        }
    }
}

impl From<records::LeaveRequest> for LeaveRequest {
    fn from(row: records::LeaveRequest) -> Self {
        Self {
            id: row.id,
            employee_id: row.employee_id,
            leave_type_id: row.leave_type_id,
            starts_on: row.starts_on,
            ends_on: row.ends_on,
            days: Days::halves(i64::from(row.half_days)),
            portion: row.portion,
            paid: row.paid,
            has_balance: row.has_balance,
            reason: row.reason,
            attachment_name: row.attachment_name,
            attachment_path: row.attachment_path,
            status: row.status,
            requested_by_sub: row.requested_by_sub,
            created_at: row.created_at,
        }
    }
}

impl From<records::CollectiveLeaveDay> for CollectiveDay {
    fn from(row: records::CollectiveLeaveDay) -> Self {
        Self {
            id: row.id,
            day: row.day,
            name: row.name,
            leave_type_id: row.leave_type_id,
            working_ids: row.working_ids.split(',').filter_map(|id| id.parse().ok()).collect(),
        }
    }
}

impl From<records::LeaveLedger> for LedgerEntry {
    fn from(row: records::LeaveLedger) -> Self {
        Self {
            employee_id: row.employee_id,
            leave_type_id: row.leave_type_id,
            kind: row.kind,
            days: Days::halves(i64::from(row.half_days)),
            effective_on: row.effective_on,
            period: row.period,
            request_id: row.request_id,
            note: row.note,
            recorded_by_sub: row.recorded_by_sub,
        }
    }
}
