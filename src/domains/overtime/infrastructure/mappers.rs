//! Rows to what the domain works with.

use super::records;
use crate::domains::overtime::domain::OvertimeRequest;

fn minute(number: i32) -> u16 {
    u16::try_from(number).unwrap_or(0)
}

impl From<records::OvertimeRequest> for OvertimeRequest {
    fn from(row: records::OvertimeRequest) -> Self {
        Self {
            id: row.id,
            employee_id: row.employee_id,
            work_date: row.work_date,
            start_minute: minute(row.start_minute),
            end_minute: minute(row.end_minute),
            reason: row.reason,
            status: row.status,
            requested_by_sub: row.requested_by_sub,
            created_at: row.created_at,
        }
    }
}
