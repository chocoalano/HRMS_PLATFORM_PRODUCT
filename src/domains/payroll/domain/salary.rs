//! What someone is paid from a day on. Nothing is written over: a correction is a new row.

use laravel::time::civil::Date;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Salary {
    pub id: u64,
    pub employee_id: u64,
    pub effective_from: Date,
    /// Whole rupiah a month.
    pub basic: i64,
    pub fixed_allowance: i64,
    pub variable_allowance: i64,
    /// The pay grade (golongan), apart from the level of the position.
    pub grade: Option<String>,
}

impl Salary {
    pub const fn monthly(&self) -> i64 {
        self.basic + self.fixed_allowance + self.variable_allowance
    }
}
