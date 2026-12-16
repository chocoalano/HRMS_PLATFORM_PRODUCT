//! Where a person's pay stands in the pay period they are in, as payroll tells it.

use laravel::time::civil::Date;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Standing {
    /// The pay period (`YYYY-MM`) that today falls in, which takes a withdrawal made now back.
    pub period: String,
    pub from: Date,
    pub to: Date,
    /// The wages earned from the first day of the period until today: working days so far over the
    /// period's working days, of the monthly wage, less approved leave without pay.
    pub earned: i64,
    /// What the whole period would pay before anything is taken out.
    pub monthly: i64,
    /// Cash advance installments that fall in the period.
    pub installments: i64,
    /// BPJS and PPh 21 the period is estimated to take, when payroll figures them. Nothing when it
    /// does not.
    pub statutory: i64,
    /// The most of a period's pay that installments and withdrawals together may take, in percent.
    pub deduction_percent: u8,
}
