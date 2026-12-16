//! Rows to what the domain works with.

use super::records;
use crate::domains::payroll::domain::{Cutoff, Exception, Export, Line, Salary, Snapshot};

impl From<records::Salary> for Salary {
    fn from(row: records::Salary) -> Self {
        Self {
            id: row.id,
            employee_id: row.employee_id,
            effective_from: row.effective_from,
            basic: row.basic,
            fixed_allowance: row.fixed_allowance,
            variable_allowance: row.variable_allowance,
            grade: row.grade,
        }
    }
}

impl From<records::PayrollCutoff> for Cutoff {
    fn from(row: records::PayrollCutoff) -> Self {
        Self {
            id: row.id,
            period: row.period,
            version: u32::try_from(row.version).unwrap_or(1),
            state: row.state,
            from: row.from_date,
            to: row.to_date,
            prepared_by_sub: row.prepared_by_sub,
            prepared_at: row.prepared_at,
            locked_by_sub: row.locked_by_sub,
            locked_at: row.locked_at,
            reopen_reason: row.reopen_reason,
            reopened_by_sub: row.reopened_by_sub,
        }
    }
}

impl From<records::PayrollSnapshot> for Snapshot {
    fn from(row: records::PayrollSnapshot) -> Self {
        Self {
            id: row.id,
            cutoff_id: row.cutoff_id,
            version: u32::try_from(row.version).unwrap_or(1),
            state: row.state,
            rule_version: row.rule_version,
            total: row.total,
        }
    }
}

impl From<records::PayrollSnapshotLine> for Line {
    fn from(row: records::PayrollSnapshotLine) -> Self {
        Self {
            id: row.id,
            employee_id: row.employee_id,
            employee_number: row.employee_number,
            employee_name: row.employee_name,
            component: row.component,
            amount: row.amount,
            source_type: row.source_type,
            source_id: row.source_id,
            taxable: row.taxable,
            detail: row.detail,
            memo: row.memo,
            basis: row.basis.map(|basis| basis.0),
        }
    }
}

impl From<records::PayrollExport> for Export {
    fn from(row: records::PayrollExport) -> Self {
        Self {
            id: row.id,
            cutoff_id: row.cutoff_id,
            version: u32::try_from(row.version).unwrap_or(1),
            idempotency_key: row.idempotency_key,
            contract: row.contract,
            checksum: row.checksum,
            payload: row.payload.0,
            created_by_sub: row.created_by_sub,
            acknowledged_ref: row.acknowledged_ref,
            acknowledged_total: row.acknowledged_total,
            acknowledged_by_sub: row.acknowledged_by_sub,
            acknowledged_at: row.acknowledged_at,
        }
    }
}

impl From<records::PayrollException> for Exception {
    fn from(row: records::PayrollException) -> Self {
        Self {
            id: row.id,
            cutoff_id: row.cutoff_id,
            kind: row.kind,
            subject_id: row.subject_id,
            employee_id: row.employee_id,
            amount: row.amount,
            status: row.status,
            note: row.note,
            resolved_by_sub: row.resolved_by_sub,
            resolved_at: row.resolved_at,
            opened_at: Some(row.created_at),
        }
    }
}
