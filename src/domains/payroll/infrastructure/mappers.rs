//! Rows to what the domain works with.

use super::records;
use crate::domains::payroll::domain::Salary;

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
