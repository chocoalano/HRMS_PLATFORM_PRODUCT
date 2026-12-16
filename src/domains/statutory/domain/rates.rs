//! The rates the law sets, each valid from a day. A row is never changed: a new rule is a new row
//! with a later day, and what was computed with an old row keeps pointing at it.

use std::collections::BTreeMap;

use laravel::prelude::Enum;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The statuses PMK 101/PMK.010/2016 sets a non-taxable income for, and that PP 58/2023 sorts into
/// the monthly tables. A spouse's income combined with the husband's (`K/I`) and the statuses of
/// those who live apart (`HB`) are not: PP 58/2023 article 2(4) sorts only the eight below into the
/// monthly categories, and the DJP template of the withholding slip (BPA1, 7 Nov 2024) has no `K/I`.
pub const PTKP_STATUSES: [&str; 8] = ["TK/0", "TK/1", "TK/2", "TK/3", "K/0", "K/1", "K/2", "K/3"];

/// What a rate row sets. Percentages are in basis points (1% is 100), amounts in rupiah.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RateKind {
    /// BPJS Kesehatan, the employee's share.
    HealthEmployee,
    HealthEmployer,
    /// The monthly wage above which BPJS Kesehatan is not figured.
    HealthCap,
    JhtEmployee,
    JhtEmployer,
    JpEmployee,
    JpEmployer,
    /// The monthly wage above which Jaminan Pensiun is not figured.
    JpCap,
    /// JKK, by risk class 1 to 5 (the code).
    Jkk,
    Jkm,
    /// Non-taxable income a year, by status (the code, `TK/0` to `K/3`).
    Ptkp,
    /// A layer of the yearly tax scale: from `lower` up to `upper`, at `value`.
    TaxLayer,
    /// A row of a monthly effective-rate table (the code, `A`, `B` or `C`).
    Ter,
    /// The share of gross that is the position cost.
    PositionCost,
    /// The most the position cost is a month.
    PositionCostCap,
    /// The extra share of PPh 21 for someone with neither NPWP nor NIK, in basis points of the tax
    /// (UU PPh article 21(5a): the rate is 20% higher, so the tax is 120%).
    NoTaxIdSurcharge,
    /// The rate of PPh 26 on pay to a non-resident individual, final (PMK 168/2023 article 14(1)).
    Art26,
    /// What it costs the employer a year, in basis points, to raise the money it lends to employees
    /// (DJP memo ND-14/PJ/PJ.02/2024). The employer says it; no row means a loan is not valued.
    LoanCostOfFund,
}

impl RateKind {
    pub const ALL: [Self; 18] = [
        Self::HealthEmployee,
        Self::HealthEmployer,
        Self::HealthCap,
        Self::JhtEmployee,
        Self::JhtEmployer,
        Self::JpEmployee,
        Self::JpEmployer,
        Self::JpCap,
        Self::Jkk,
        Self::Jkm,
        Self::Ptkp,
        Self::TaxLayer,
        Self::Ter,
        Self::PositionCost,
        Self::PositionCostCap,
        Self::NoTaxIdSurcharge,
        Self::Art26,
        Self::LoanCostOfFund,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HealthEmployee => "health_employee",
            Self::HealthEmployer => "health_employer",
            Self::HealthCap => "health_cap",
            Self::JhtEmployee => "jht_employee",
            Self::JhtEmployer => "jht_employer",
            Self::JpEmployee => "jp_employee",
            Self::JpEmployer => "jp_employer",
            Self::JpCap => "jp_cap",
            Self::Jkk => "jkk",
            Self::Jkm => "jkm",
            Self::Ptkp => "ptkp",
            Self::TaxLayer => "tax_layer",
            Self::Ter => "ter",
            Self::PositionCost => "position_cost",
            Self::PositionCostCap => "position_cost_cap",
            Self::NoTaxIdSurcharge => "no_tax_id_surcharge",
            Self::Art26 => "art26",
            Self::LoanCostOfFund => "loan_cost_of_fund",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == text)
    }

    /// Rows that come as a table, entered together.
    pub const fn is_table(self) -> bool {
        matches!(self, Self::TaxLayer | Self::Ter)
    }

    /// Whether `value` is a percentage in basis points; otherwise it is rupiah.
    pub const fn is_percent(self) -> bool {
        !matches!(self, Self::HealthCap | Self::JpCap | Self::Ptkp | Self::PositionCostCap)
    }

    /// The codes a row of this kind may have.
    pub fn code_allowed(self, code: &str) -> bool {
        match self {
            Self::Jkk => matches!(code, "1" | "2" | "3" | "4" | "5"),
            Self::Ptkp => PTKP_STATUSES.contains(&code),
            Self::Ter => matches!(code, "A" | "B" | "C"),
            _ => code == "-",
        }
    }
}

/// One row of the table of rates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rate {
    pub id: u64,
    pub kind: RateKind,
    pub code: String,
    pub effective_from: Date,
    /// For a table, where the row starts; zero otherwise.
    pub lower: i64,
    /// For a table, where the row ends (included); none for the last row and for a plain rate.
    pub upper: Option<i64>,
    pub value: i64,
    /// The regulation it comes from, with its number and where it was read.
    pub source: String,
    /// Checked against the official text. A rate that is not checked is shown as such.
    pub verified: bool,
    pub note: String,
}

impl Rate {
    /// What a snapshot line keeps of the row it was figured with.
    pub fn reference(&self) -> Value {
        json!({
            "kind": self.kind.as_str(),
            "code": self.code,
            "effective_from": self.effective_from.to_string(),
            "lower": self.lower,
            "upper": self.upper,
            "value": self.value,
            "source": self.source,
            "verified": self.verified,
        })
    }
}

/// A rate the period needs and no row gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missing {
    pub kind: RateKind,
    pub code: String,
}

impl std::fmt::Display for Missing {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} ({})", self.kind.as_str(), self.code)
    }
}

/// The rows in force on one day: for each kind and code, the rows of the latest start not after it.
#[derive(Clone, Debug, Default)]
pub struct RateSet {
    groups: BTreeMap<(RateKind, String), Vec<Rate>>,
}

impl RateSet {
    pub fn on(rows: &[Rate], day: Date) -> Self {
        let mut latest: BTreeMap<(RateKind, String), Date> = BTreeMap::new();
        for row in rows.iter().filter(|row| row.effective_from <= day) {
            let key = (row.kind, row.code.clone());
            let start = latest.entry(key).or_insert(row.effective_from);
            *start = (*start).max(row.effective_from);
        }
        let mut groups: BTreeMap<(RateKind, String), Vec<Rate>> = BTreeMap::new();
        for row in rows {
            let key = (row.kind, row.code.clone());
            if latest.get(&key) == Some(&row.effective_from) {
                groups.entry(key).or_default().push(row.clone());
            }
        }
        for group in groups.values_mut() {
            group.sort_by_key(|row| (row.lower, row.id));
        }

        Self { groups }
    }

    /// The one row of a plain rate.
    pub fn plain(&self, kind: RateKind, code: &str) -> Result<&Rate, Missing> {
        self.groups
            .get(&(kind, code.to_owned()))
            .and_then(|rows| rows.first())
            .ok_or_else(|| Missing {
                kind,
                code: code.to_owned(),
            })
    }

    /// The rows of a table, from the lowest.
    pub fn table(&self, kind: RateKind, code: &str) -> Result<&[Rate], Missing> {
        self.groups
            .get(&(kind, code.to_owned()))
            .map(Vec::as_slice)
            .filter(|rows| !rows.is_empty())
            .ok_or_else(|| Missing {
                kind,
                code: code.to_owned(),
            })
    }

    /// Every row in force.
    pub fn rows(&self) -> impl Iterator<Item = &Rate> {
        self.groups.values().flatten()
    }
}
