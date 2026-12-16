//! What a use case is asked to do.

use laravel::time::civil::Date;

use crate::domains::statutory::domain::RateKind;

/// One plain rate, from a day.
#[derive(Clone, Debug)]
pub struct NewRate {
    pub kind: RateKind,
    pub code: String,
    pub effective_from: Date,
    /// A percentage (`4`, `0,25`) or an amount of rupiah, as the kind has it.
    pub value: String,
    pub source: String,
    pub note: String,
    pub verified: bool,
}

/// A table of rates, from a day: one row to a line, `upper limit;rate`, the last without a limit.
#[derive(Clone, Debug)]
pub struct NewTable {
    pub kind: RateKind,
    pub code: String,
    pub effective_from: Date,
    pub text: String,
    pub source: String,
    pub note: String,
    pub verified: bool,
}

/// What is kept about one employee: their tax status, whether the company pays their tax, and the
/// contributions they are left out of, each with a reason.
#[derive(Clone, Debug)]
pub struct EmployeeCommand {
    pub status: Option<String>,
    pub tax_borne: bool,
    pub gross_up: bool,
    pub foreign_national: bool,
    /// `domestic` or `foreign`.
    pub residency: String,
    pub domestic_from: Option<Date>,
    pub domestic_until: Option<Date>,
    pub left_out: Vec<(String, String)>,
}

/// A holiday THR is paid for.
#[derive(Clone, Debug)]
pub struct NewHoliday {
    pub name: String,
    pub holiday_on: Date,
    pub period: String,
}
