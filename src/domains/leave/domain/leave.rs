//! The kinds of leave a tenant gives, what was asked, and the days it moved.

use std::fmt;
use std::iter::Sum;
use std::ops::{Add, AddAssign, Neg, Sub};

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize, Serializer};

/// A day the whole company takes off.
#[derive(Clone, Debug)]
pub struct CollectiveDay {
    pub id: u64,
    pub day: Date,
    pub name: String,
    /// The balance it is taken from, when it is taken from any.
    pub leave_type_id: Option<u64>,
    /// Who works that day anyway.
    pub working_ids: Vec<u64>,
}

impl CollectiveDay {
    /// Whether this person has the day off.
    pub fn takes(&self, employee_id: u64) -> bool {
        !self.working_ids.contains(&employee_id)
    }
}

/// A number of days, counted in halves so that half a day is a number like any other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Days(i64);

impl Days {
    pub const fn halves(count: i64) -> Self {
        Self(count)
    }

    pub const fn whole(days: i64) -> Self {
        Self(days * 2)
    }

    /// `None` unless it is a whole number of days or of half days.
    pub fn of(days: f64) -> Option<Self> {
        let halves = days * 2.0;

        (halves.fract() == 0.0 && halves.abs() <= f64::from(i32::MAX)).then_some(Self(halves as i64))
    }

    pub const fn in_halves(self) -> i64 {
        self.0
    }
}

impl Add for Days {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0)
    }
}

impl AddAssign for Days {
    fn add_assign(&mut self, other: Self) {
        self.0 += other.0;
    }
}

impl Sub for Days {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self(self.0 - other.0)
    }
}

impl Neg for Days {
    type Output = Self;

    fn neg(self) -> Self {
        Self(-self.0)
    }
}

impl Sum for Days {
    fn sum<I: Iterator<Item = Self>>(days: I) -> Self {
        days.fold(Self::default(), Add::add)
    }
}

/// As people write it: "2", "1,5", "-0,5".
impl fmt::Display for Days {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let (whole, half) = (self.0.unsigned_abs() / 2, self.0 % 2 != 0);

        write!(f, "{sign}{whole}{}", if half { ",5" } else { "" })
    }
}

/// A whole number where it is one, so that twelve days are 12 and not 12.0.
impl Serialize for Days {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0 % 2 == 0 {
            serializer.serialize_i64(self.0 / 2)
        } else {
            serializer.serialize_f64(self.0 as f64 / 2.0)
        }
    }
}

/// How a type's days reach a balance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Accrual {
    /// HR grants them.
    #[default]
    Manual,
    /// The whole quota once a calendar year.
    Yearly,
    /// A twelfth of it each month.
    Monthly,
}

/// Which half of a day a half-day request is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Portion {
    FirstHalf,
    SecondHalf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeDetails {
    pub name: String,
    /// Whether the days are paid; payroll takes the others out.
    pub paid: bool,
    /// Whether days are taken from what was granted.
    pub has_balance: bool,
    /// Whether one half of a day may be asked.
    pub half_day: bool,
    /// What one request may ask at most, in working days.
    pub max_days: Option<u16>,
    /// What a grant gives unless HR says otherwise.
    pub default_days: u16,
    /// `default_days` is the quota of a year when it is not manual.
    pub accrual: Accrual,
    /// Periods ending before this are not given automatically.
    pub accrues_from: Option<Date>,
    /// How many unused days may go into a new year; none means all.
    pub carry_max: Option<u16>,
    /// Carried days not used by the end of this month are gone; none means they stay.
    pub carry_expiry_month: Option<u8>,
    /// Since when the two rules above hold. A year that had already begun is left as it was.
    pub carry_since: Option<Date>,
    pub min_service_months: u16,
    pub needs_attachment: bool,
    /// The kinds of agreement it is for; none means all.
    pub employment_types: Vec<String>,
}

impl TypeDetails {
    /// Whether the calendar ever writes to balances of this type.
    pub fn moves_by_itself(&self) -> bool {
        self.has_balance
            && (self.accrual != Accrual::Manual || self.carry_max.is_some() || self.carry_expiry_month.is_some())
    }
}

#[derive(Clone, Debug)]
pub struct LeaveType {
    pub id: u64,
    pub details: TypeDetails,
    pub archived: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum LeaveStatus {
    Pending,
    Approved,
    Rejected,
    Cancelled,
}

#[derive(Clone, Debug)]
pub struct LeaveRequest {
    pub id: u64,
    pub employee_id: u64,
    pub leave_type_id: u64,
    pub starts_on: Date,
    pub ends_on: Date,
    /// Working days, as counted when it was asked.
    pub days: Days,
    /// Set when it is for one half of its only day.
    pub portion: Option<Portion>,
    /// The type's terms as they stood when it was asked.
    pub paid: bool,
    pub has_balance: bool,
    pub reason: String,
    pub attachment_name: Option<String>,
    pub attachment_path: Option<String>,
    pub status: LeaveStatus,
    pub requested_by_sub: String,
    pub created_at: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    Grant,
    Used,
    Adjustment,
    /// Days given back when approved leave is voided.
    Reversal,
    /// Days that did not survive the year, or their time in the new one.
    Expiry,
}

/// One movement of a balance. A balance is their sum, and none is ever changed.
#[derive(Clone, Debug)]
pub struct LedgerEntry {
    pub employee_id: u64,
    pub leave_type_id: u64,
    pub kind: EntryKind,
    pub days: Days,
    /// The day the movement counts from.
    pub effective_on: Date,
    /// What the calendar made it for, so that it is never made twice.
    pub period: Option<String>,
    pub request_id: Option<u64>,
    pub note: Option<String>,
    pub recorded_by_sub: String,
}
