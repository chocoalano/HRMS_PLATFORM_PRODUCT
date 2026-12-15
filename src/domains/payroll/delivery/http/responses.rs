//! What the payroll page is given.

use serde::Serialize;

use crate::domains::leave::Days;
use crate::domains::organization::Person;
use crate::domains::payroll::Salary;
use crate::domains::payroll::run_payroll::{Row, Unsettled};

#[derive(Serialize)]
pub struct RowView {
    pub employee_id: u64,
    pub name: String,
    pub number: String,
    pub grade: Option<String>,
    pub working_days: u32,
    pub paid_days: u32,
    pub unpaid_days: Days,
    pub base_pay: i64,
    pub unpaid_deduction: i64,
    pub overtime_hours: f64,
    pub overtime_pay: i64,
    pub total: i64,
}

impl From<Row> for RowView {
    fn from(row: Row) -> Self {
        Self {
            employee_id: row.person.id,
            name: row.person.name,
            number: row.person.number,
            grade: row.grade,
            working_days: row.pay.working_days,
            paid_days: row.pay.paid_days,
            unpaid_days: row.pay.unpaid_days,
            base_pay: row.pay.base_pay,
            unpaid_deduction: row.pay.unpaid_deduction,
            overtime_hours: f64::from(row.pay.weighted_overtime) / 120.0,
            overtime_pay: row.pay.overtime_pay,
            total: row.pay.total,
        }
    }
}

#[derive(Serialize)]
pub struct SalaryView {
    pub employee_id: u64,
    pub name: String,
    pub number: String,
    pub effective_from: Option<String>,
    pub basic: Option<i64>,
    pub fixed_allowance: Option<i64>,
    pub variable_allowance: Option<i64>,
    pub grade: Option<String>,
}

impl SalaryView {
    pub fn of((person, salary): (Person, Option<Salary>)) -> Self {
        Self {
            employee_id: person.id,
            name: person.name,
            number: person.number,
            effective_from: salary.as_ref().map(|one| one.effective_from.to_string()),
            basic: salary.as_ref().map(|one| one.basic),
            fixed_allowance: salary.as_ref().map(|one| one.fixed_allowance),
            variable_allowance: salary.as_ref().map(|one| one.variable_allowance),
            grade: salary.and_then(|one| one.grade),
        }
    }
}

/// What to settle first, as sentences.
pub fn warnings(unsettled: &Unsettled) -> Vec<String> {
    let mut warnings = Vec::new();
    let mut counted = |count: u32, text: &str| {
        if count > 0 {
            warnings.push(format!("{count} {text}"));
        }
    };
    counted(
        unsettled.pending_leave,
        "pengajuan cuti di periode ini belum diputuskan.",
    );
    counted(
        unsettled.pending_overtime,
        "pengajuan lembur di periode ini belum diputuskan.",
    );
    counted(
        unsettled.unconfirmed_overtime,
        "lembur disetujui tidak bisa dicocokkan dengan absensi; dipakai jam yang disetujui.",
    );
    counted(
        unsettled.coming_overtime,
        "lembur disetujui belum terjadi, jadi belum dihitung.",
    );
    for (names, text) in [
        (&unsettled.without_salary, "Belum punya gaji, tidak dihitung"),
        (
            &unsettled.partly_without_salary,
            "Sebagian hari belum ada gaji yang berlaku",
        ),
        (
            &unsettled.left_without_date,
            "Sudah keluar tanpa tanggal efektif, tidak dihitung",
        ),
    ] {
        if !names.is_empty() {
            warnings.push(format!("{text}: {}.", names.join(", ")));
        }
    }

    warnings
}
