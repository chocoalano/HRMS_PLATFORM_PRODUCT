//! What the reimbursement pages send.

use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::ValidatesRequest;

use crate::domains::reimbursement::application::commands::{Asking, Receipt};
use crate::domains::reimbursement::domain::CategoryDetails;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::workspace::Workspace;

#[laravel::input]
pub struct ClaimForm {
    #[validate(required.message("Pilih kategorinya."), invalid = "Kategori tidak valid.",
        label = "Kategori")]
    pub category_id: u64,
    #[validate(
        required.message("Isi jumlahnya."),
        between(1, 1_000_000_000_000).message("Jumlah harus lebih dari nol."),
        invalid = "Jumlah harus berupa angka bulat.",
        label = "Jumlah"
    )]
    pub amount: i64,
    #[validate(required.message("Isi tanggal pengeluarannya."), invalid = "Tanggal tidak valid.", label = "Tanggal")]
    pub expense_date: Date,
    #[validate(
        required.message("Isi keterangannya."),
        max_length(500).message("Keterangan paling banyak :max karakter."),
        label = "Keterangan"
    )]
    pub description: String,
    #[validate(
        mimes("pdf", "jpg", "png").message("Struk harus PDF, JPG, atau PNG."),
        max_kilobytes(5120).message("Ukuran struk paling besar 5 MB."),
        invalid = "Struk tidak bisa dibaca.",
        label = "Struk"
    )]
    pub receipt: Option<UploadedFile>,
}

impl ValidatesRequest for ClaimForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::SELF_VIEW).await
    }
}

impl ClaimForm {
    pub async fn command(self) -> laravel::Result<Asking> {
        let receipt = match self.receipt {
            Some(file) => Some(Receipt {
                name: file.client_name().to_owned(),
                contents: file.bytes().await?.to_vec(),
            }),
            None => None,
        };

        Ok(Asking {
            category_id: self.category_id,
            amount: self.amount,
            expense_date: self.expense_date,
            description: self.description,
            receipt,
        })
    }
}

/// A receipt to be read before the claim is made. The same file rules as the claim's own.
#[laravel::input]
pub struct ReadingForm {
    #[validate(
        required.message("Pilih struknya."),
        mimes("pdf", "jpg", "png").message("Struk harus PDF, JPG, atau PNG."),
        max_kilobytes(5120).message("Ukuran struk paling besar 5 MB."),
        invalid = "Struk tidak bisa dibaca.",
        label = "Struk"
    )]
    pub receipt: UploadedFile,
    pub tenant: Option<String>,
}

impl ValidatesRequest for ReadingForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::SELF_VIEW).await
    }
}

impl ReadingForm {
    pub async fn receipt(self) -> laravel::Result<Receipt> {
        Ok(Receipt {
            name: self.receipt.client_name().to_owned(),
            contents: self.receipt.bytes().await?.to_vec(),
        })
    }
}

/// An answer to a claim, from the inbox.
#[laravel::input]
pub struct DecisionForm {
    #[validate(required.message("Pilih setuju atau tolak."), label = "Keputusan")]
    pub approved: bool,
    /// The turn the answer is for, as the inbox showed it.
    #[validate(required.message("Muat ulang halaman, lalu putuskan lagi."), label = "Tingkat")]
    pub level: u8,
    #[validate(max_length(300).message("Catatan paling banyak :max karakter."), invalid = "Catatan harus berupa angka bulat.",
        label = "Catatan")]
    pub note: Option<String>,
    /// What is agreed to, when less than was asked. Without it the claim is agreed to as it stands.
    #[validate(between(1, 1_000_000_000_000).message("Jumlah harus lebih dari nol."), label = "Jumlah disetujui")]
    pub approved_amount: Option<i64>,
}

impl ValidatesRequest for DecisionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        // Who may answer depends on the claim, which the use case checks.
        Workspace::allows(request, permission::SELF_VIEW).await
    }
}

#[laravel::input]
pub struct Removal {
    pub tenant: Option<String>,
}

impl ValidatesRequest for Removal {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::SELF_VIEW).await
    }
}

#[laravel::input]
pub struct CategoryForm {
    #[validate(
        required.message("Isi nama kategorinya."),
        max_length(80).message("Nama paling banyak :max karakter."),
        invalid = "Nama harus berupa angka bulat.",
        label = "Nama"
    )]
    pub name: String,
    #[validate(between(1, 1_000_000_000_000).message("Batas harus lebih dari nol."), label = "Batas per klaim")]
    pub per_claim: Option<i64>,
    #[validate(between(1, 1_000_000_000_000).message("Batas harus lebih dari nol."), invalid = "Batas per bulan harus berupa angka bulat.",
        label = "Batas per bulan")]
    pub per_month: Option<i64>,
    #[validate(between(1, 1_000_000_000_000).message("Batas harus lebih dari nol."), invalid = "Batas per tahun harus berupa angka bulat.",
        label = "Batas per tahun")]
    pub per_year: Option<i64>,
    pub needs_receipt: Option<bool>,
    pub taxable: Option<bool>,
    #[validate(between(0, 120).message("Masa kerja antara 0 dan 120 bulan."), invalid = "Masa kerja harus berupa angka bulat.",
        label = "Masa kerja")]
    pub min_service_months: Option<i32>,
}

impl ValidatesRequest for CategoryForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::REIMBURSEMENT_MANAGE).await
    }
}

impl CategoryForm {
    pub fn details(self) -> CategoryDetails {
        CategoryDetails {
            name: self.name,
            per_claim: self.per_claim,
            per_month: self.per_month,
            per_year: self.per_year,
            needs_receipt: self.needs_receipt.unwrap_or(false),
            taxable: self.taxable.unwrap_or(false),
            min_service_months: self.min_service_months.unwrap_or(0),
        }
    }
}

/// A claim paid outside payroll.
#[laravel::input]
pub struct PaymentForm {
    #[validate(
        required.message("Isi nomor referensi pembayarannya."),
        max_length(100).message("Referensi paling banyak :max karakter."),
        label = "Referensi"
    )]
    pub reference: String,
}

impl ValidatesRequest for PaymentForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::REIMBURSEMENT_MANAGE).await
    }
}
