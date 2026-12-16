//! What the statutory pages send.

use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::ValidatesRequest;

use crate::domains::statutory::{EmployeeCommand, NewHoliday, NewRate, NewTable, RateKind, StatutoryRefusal};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::workspace::Workspace;

macro_rules! authorized {
    ($form:ty) => {
        impl ValidatesRequest for $form {
            async fn authorize(request: &Request) -> laravel::Result<bool> {
                Workspace::allows_company_wide(request, permission::STATUTORY_MANAGE).await
            }
        }
    };
}

fn kind_of(text: &str) -> Result<RateKind, StatutoryRefusal> {
    RateKind::parse(text.trim()).ok_or(StatutoryRefusal::BadRate)
}

/// One plain rate, from a day.
#[laravel::input]
pub struct RateForm {
    #[validate(required.message("Pilih jenis tarif."), max_length(24).message("Jenis tidak valid."), label = "Jenis")]
    pub kind: String,
    #[validate(required.message("Isi kode."), max_length(8).message("Kode paling banyak :max karakter."), label = "Kode")]
    pub code: String,
    #[validate(required.message("Isi tanggal berlaku."), invalid = "Tanggal tidak valid.", label = "Berlaku sejak")]
    pub effective_from: Date,
    #[validate(
        required.message("Isi nilainya."),
        max_length(20).message("Nilai paling banyak :max karakter."),
        label = "Nilai"
    )]
    pub value: String,
    #[validate(
        required.message("Tulis peraturan sumbernya."),
        max_length(300).message("Sumber paling banyak :max karakter."),
        label = "Sumber"
    )]
    pub source: String,
    #[validate(max_length(300).message("Catatan paling banyak :max karakter."), label = "Catatan")]
    pub note: Option<String>,
    pub verified: Option<bool>,
    pub tenant: Option<String>,
}

authorized!(RateForm);

impl RateForm {
    pub fn command(self) -> Result<NewRate, StatutoryRefusal> {
        Ok(NewRate {
            kind: kind_of(&self.kind)?,
            code: self.code,
            effective_from: self.effective_from,
            value: self.value,
            source: self.source,
            note: self.note.unwrap_or_default(),
            verified: self.verified.unwrap_or(false),
        })
    }
}

/// A table of rates, from a day: one row to a line.
#[laravel::input]
pub struct TableForm {
    #[validate(required.message("Pilih jenis tabel."), max_length(24).message("Jenis tidak valid."), label = "Jenis")]
    pub kind: String,
    #[validate(required.message("Isi kode."), max_length(8).message("Kode paling banyak :max karakter."), label = "Kode")]
    pub code: String,
    #[validate(required.message("Isi tanggal berlaku."), invalid = "Tanggal tidak valid.", label = "Berlaku sejak")]
    pub effective_from: Date,
    #[validate(
        required.message("Isi barisnya."),
        max_length(20000).message("Tabel terlalu panjang."),
        label = "Baris tabel"
    )]
    pub text: String,
    #[validate(
        required.message("Tulis peraturan sumbernya."),
        max_length(300).message("Sumber paling banyak :max karakter."),
        label = "Sumber"
    )]
    pub source: String,
    #[validate(max_length(300).message("Catatan paling banyak :max karakter."), label = "Catatan")]
    pub note: Option<String>,
    pub verified: Option<bool>,
    pub tenant: Option<String>,
}

authorized!(TableForm);

impl TableForm {
    pub fn command(self) -> Result<NewTable, StatutoryRefusal> {
        Ok(NewTable {
            kind: kind_of(&self.kind)?,
            code: self.code,
            effective_from: self.effective_from,
            text: self.text,
            source: self.source,
            note: self.note.unwrap_or_default(),
            verified: self.verified.unwrap_or(false),
        })
    }
}

/// The switch and the risk class of the JKK.
#[laravel::input]
pub struct SettingsForm {
    pub enabled: Option<bool>,
    #[validate(
        required.message("Pilih kelas risiko."),
        between(1, 5).message("Kelas risiko antara 1 dan 5."),
        invalid = "Kelas risiko harus angka.",
        label = "Kelas risiko JKK"
    )]
    pub risk_class: i64,
    pub tenant: Option<String>,
}

authorized!(SettingsForm);

/// Nothing to say but who asks.
#[laravel::input]
pub struct ActionForm {
    pub tenant: Option<String>,
}

authorized!(ActionForm);

/// One contribution an employee is left out of.
#[laravel::input]
pub struct LeftOutForm {
    #[validate(required.message("Pilih iuran."), max_length(8).message("Iuran tidak valid."), label = "Iuran")]
    pub kind: String,
    #[validate(
        required.message("Tulis alasannya."),
        max_length(200).message("Alasan paling banyak :max karakter."),
        label = "Alasan"
    )]
    pub reason: String,
}

/// What is kept about one employee.
#[laravel::input]
pub struct EmployeeForm {
    #[validate(max_length(8).message("Status tidak valid."), label = "Status PTKP")]
    pub status: Option<String>,
    pub tax_borne: Option<bool>,
    pub gross_up: Option<bool>,
    pub foreign_national: Option<bool>,
    #[validate(max_length(10).message("Status subjek pajak tidak valid."), label = "Subjek pajak")]
    pub residency: Option<String>,
    #[validate(invalid = "Tanggal tidak valid.", label = "Menjadi subjek pajak dalam negeri sejak")]
    pub domestic_from: Option<Date>,
    #[validate(invalid = "Tanggal tidak valid.", label = "Subjek pajak dalam negeri sampai")]
    pub domestic_until: Option<Date>,
    #[validate(max_items(5).message("Paling banyak :max iuran."), label = "Iuran")]
    pub left_out: Option<Vec<LeftOutForm>>,
    pub tenant: Option<String>,
}

authorized!(EmployeeForm);

impl EmployeeForm {
    pub fn command(self) -> EmployeeCommand {
        EmployeeCommand {
            status: self.status.filter(|status| !status.trim().is_empty()),
            tax_borne: self.tax_borne.unwrap_or(false),
            gross_up: self.gross_up.unwrap_or(false),
            foreign_national: self.foreign_national.unwrap_or(false),
            residency: self.residency.unwrap_or_else(|| "domestic".to_owned()),
            domestic_from: self.domestic_from,
            domestic_until: self.domestic_until,
            left_out: self
                .left_out
                .unwrap_or_default()
                .into_iter()
                .map(|one| (one.kind, one.reason))
                .collect(),
        }
    }
}

/// A holiday THR is paid for.
#[laravel::input]
pub struct HolidayForm {
    #[validate(
        required.message("Isi nama hari rayanya."),
        max_length(80).message("Nama paling banyak :max karakter."),
        label = "Nama"
    )]
    pub name: String,
    #[validate(required.message("Isi tanggal hari raya."), invalid = "Tanggal tidak valid.", label = "Hari raya")]
    pub holiday_on: Date,
    #[validate(
        required.message("Pilih periode pembayaran."),
        max_length(7).message("Periode berbentuk YYYY-MM."),
        label = "Dibayar di periode"
    )]
    pub period: String,
    pub tenant: Option<String>,
}

authorized!(HolidayForm);

impl HolidayForm {
    pub fn command(self) -> NewHoliday {
        NewHoliday {
            name: self.name,
            holiday_on: self.holiday_on,
            period: self.period,
        }
    }
}
