//! The rows of the payroll tables. Only the repository reads and writes them.

use laravel::model::model;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

#[model]
pub struct Salary {
    pub id: u64,
    pub tenant_id: u64,
    pub employee_id: u64,
    pub effective_from: Date,
    pub basic: i64,
    pub fixed_allowance: i64,
    pub variable_allowance: i64,
    pub grade: Option<String>,
    pub recorded_by_sub: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct PayrollSetting {
    pub id: u64,
    pub tenant_id: u64,
    pub cutoff_day: Option<i32>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
