//! What the module keeps about the tenant and about each employee, and what it reads of them.

use laravel::time::civil::Date;

use super::policies::ContributionKind;

/// Whether the tenant's payroll figures BPJS, PPh 21 and THR, and the risk class its JKK is by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub enabled: bool,
    pub risk_class: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            risk_class: 1,
        }
    }
}

/// A contribution an employee is left out of, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exclusion {
    pub employee_id: u64,
    pub kind: ContributionKind,
    pub reason: String,
}

/// Which tax the person's pay is under: PPh 21 of a domestic taxpayer, or PPh 26 of a foreign one.
/// Whether a foreigner is one or the other is for HR to decide (UU PPh article 2(3): lives in
/// Indonesia, or is there more than 183 days in 12 months); the module does not count days.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Residency {
    #[default]
    Domestic,
    /// A non-resident individual: PPh 26 at 20%, final (PMK 168/2023 article 14(1)).
    Foreign,
}

impl Residency {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Domestic => "domestic",
            Self::Foreign => "foreign",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "domestic" => Some(Self::Domestic),
            "foreign" => Some(Self::Foreign),
            _ => None,
        }
    }
}

/// What the module keeps of an employee besides their exclusions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    pub employee_id: u64,
    /// The company pays this person's tax. Unless `gross_up` is set the tax is not grossed up: it
    /// is taken as for anyone, and a line of the same amount gives it back.
    pub tax_borne: bool,
    /// The tax the company pays is counted as pay as well and taxed (PMK 168/2023 appendix, Tuan G
    /// and Tuan H): a line "tunjangan PPh 21" of the tax itself, so that the net is what was agreed.
    /// Only with `tax_borne`.
    pub gross_up: bool,
    /// A foreign national (for the slip, which asks WNI or WNA); not the same as `residency`.
    pub foreign_national: bool,
    pub residency: Residency,
    /// The day the person became a domestic taxpayer when that was after the start of the tax year,
    /// as a foreigner who settles in Indonesia (PMK 168/2023 appendix I.2.6.c).
    pub domestic_from: Option<Date>,
    /// The last day the person is a domestic taxpayer when that is before the end of the year, as a
    /// foreigner who leaves Indonesia.
    pub domestic_until: Option<Date>,
}

/// A holiday on which THR is paid, with the period it is paid in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThrEvent {
    pub id: u64,
    pub name: String,
    pub holiday_on: Date,
    /// `YYYY-MM`.
    pub period: String,
    pub created_by_sub: String,
}

/// What tax needs to know of a person, read from their record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Taxpayer {
    pub status: Option<String>,
    pub has_nik: bool,
    pub has_npwp: bool,
}

impl Taxpayer {
    pub const fn has_tax_id(&self) -> bool {
        self.has_nik || self.has_npwp
    }
}
