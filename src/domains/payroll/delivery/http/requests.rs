//! What the payroll page sends.

use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::ValidatesRequest;

use crate::domains::payroll::SalaryCommand;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::workspace::Workspace;

#[laravel::query]
pub struct MonthQuery {
    pub month: Option<String>,
}

#[laravel::input]
pub struct SalaryForm {
    #[validate(required.message("Pilih karyawan."), label = "Karyawan")]
    pub employee_id: u64,
    #[validate(required.message("Isi tanggal berlaku."), invalid = "Tanggal tidak valid.", label = "Berlaku")]
    pub effective_from: Date,
    #[validate(
        required.message("Isi gaji pokok."),
        between(0, 1_000_000_000_000_i64).message("Gaji pokok tidak wajar."),
        label = "Gaji pokok"
    )]
    pub basic: i64,
    #[validate(between(0, 1_000_000_000_000_i64).message("Tunjangan tetap tidak wajar."), label = "Tunjangan tetap")]
    pub fixed_allowance: Option<i64>,
    #[validate(
        between(0, 1_000_000_000_000_i64).message("Tunjangan tidak tetap tidak wajar."),
        label = "Tunjangan tidak tetap"
    )]
    pub variable_allowance: Option<i64>,
    #[validate(max_length(20).message("Golongan paling banyak :max karakter."), label = "Golongan")]
    pub grade: Option<String>,
}

impl ValidatesRequest for SalaryForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::PAYROLL_MANAGE).await
    }
}

impl SalaryForm {
    pub fn command(self) -> SalaryCommand {
        SalaryCommand {
            id: 0,
            employee_id: self.employee_id,
            effective_from: self.effective_from,
            basic: self.basic,
            fixed_allowance: self.fixed_allowance.unwrap_or(0),
            variable_allowance: self.variable_allowance.unwrap_or(0),
            grade: self
                .grade
                .map(|grade| grade.trim().to_owned())
                .filter(|grade| !grade.is_empty()),
        }
    }
}

#[laravel::input]
pub struct SettingsForm {
    pub cutoff_day: Option<u8>,
}

impl ValidatesRequest for SettingsForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::PAYROLL_MANAGE).await
    }
}
