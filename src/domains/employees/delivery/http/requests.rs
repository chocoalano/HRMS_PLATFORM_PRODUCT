//! What each request may carry, and who may send it.

use laravel::http::{Method, UploadedFile};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::{Validate, ValidatesRequest, ValidationError};
use serde_json::{Map, Value, json};

use crate::domains::employees::change_profile::Paper;
use crate::domains::employees::{
    AssetDetails, AssetKind, AssetStatus, ContractEndProblem, DocumentKind, Employed, Employee, EmployeeForm,
    EmployeeStatus, EmploymentTerms, EmploymentType, Handover, IdentityForm, Movement, Operation, ProfileChange,
    Return, Source, SupportCommand, TemplateDetails, Wanted,
};
use crate::shared::auth::access::permission;
pub use crate::shared::pagination::Paging;
use crate::shared::tenancy;
use crate::shared::tenancy::workspace::Workspace;

impl ValidatesRequest for EmployeeForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        let needed = match *request.method() {
            Method::POST => permission::EMPLOYEES_CREATE,
            _ => permission::EMPLOYEES_UPDATE,
        };

        Workspace::allows(request, needed).await
    }
}

impl ValidatesRequest for IdentityForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_SENSITIVE).await
    }
}

/// How many years records of former employees are kept. Nothing sent means for good.
#[laravel::input]
pub struct RetentionForm {
    #[validate(
        min_value(5).message("Paling sedikit :min tahun."),
        max_value(50).message("Paling lama :max tahun."),
        label = "Lama penyimpanan"
    )]
    pub years: Option<u32>,
}

impl ValidatesRequest for RetentionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::EMPLOYEES_SENSITIVE).await
    }
}

/// The request that deletes an employee: why, and (read by `Workspace::allows`) the tenant of the
/// page.
#[laravel::input]
pub struct Removal {
    #[validate(
        required.message("Tulis alasan penghapusan."),
        max_length(500).message(":Attribute paling banyak :max karakter."),
        label = "Alasan"
    )]
    pub reason: String,
}

impl ValidatesRequest for Removal {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_DELETE).await
    }
}

/// The account HR picks for an employee, and the tenant the page was opened for.
#[laravel::input]
pub struct Linking {
    #[validate(
        required.message("Pilih akun yang akan ditautkan."),
        invalid = "Akun yang dipilih tidak valid.",
        label = "Akun"
    )]
    pub user_id: u64,
}

impl ValidatesRequest for Linking {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_UPDATE).await
    }
}

/// The request that takes the account off an employee. It carries nothing but the tenant.
#[laravel::input]
pub struct Unlinking {}

impl ValidatesRequest for Unlinking {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_UPDATE).await
    }
}

/// Carries nothing but the tenant the page was opened for, which `Workspace::allows` reads.
#[laravel::input]
pub struct AccessRequest {}

impl ValidatesRequest for AccessRequest {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_INVITE).await
    }
}

#[laravel::input]
pub struct Selection {
    #[validate(max_items(500).message("Paling banyak :max karyawan sekali kirim."))]
    pub employees: Option<Vec<u64>>,
    pub all: Option<bool>,
}

impl ValidatesRequest for Selection {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_INVITE).await
    }
}

/// Carries nothing but the tenant the page was opened for, which `Workspace::allows` reads.
#[laravel::input]
pub struct Retry {}

impl ValidatesRequest for Retry {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_INVITE).await
    }
}

/// The file format asked for. It is read as text and judged here, because a query struct would
/// quietly fall back to the default for a format it does not know instead of refusing it.
#[laravel::query]
pub struct ExportOptions {
    pub format: Option<String>,
    /// The columns wanted, by name with commas between.
    pub columns: Option<String>,
    pub purpose: Option<String>,
}

/// The file to import. The tenant the page was opened for comes with it, and `Workspace::allows`
/// reads it.
#[laravel::input]
pub struct ImportFile {
    #[validate(
        required.message("Pilih file yang akan diimpor."),
        extensions("xlsx", "csv").message("Berkas harus berformat .xlsx atau .csv."),
        max_kilobytes(5120).message("Ukuran file paling besar 5 MB."),
        invalid = "Pilih file yang akan diimpor.",
        label = "Berkas"
    )]
    pub file: UploadedFile,
}

impl ValidatesRequest for ImportFile {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_IMPORT).await
    }
}

/// What a person may change of their own record. Nothing else is declared, so nothing else of what
/// a request carries can reach the record.
#[laravel::input]
pub struct ProfileForm {
    #[validate(
        max_length(32).message(":Attribute paling banyak :max karakter."),
        label = "Telepon"
    )]
    pub phone: Option<String>,
    #[validate(
        max_length(500).message(":Attribute paling banyak :max karakter."),
        label = "Alamat"
    )]
    pub address: Option<String>,
}

impl ValidatesRequest for ProfileForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::SELF_UPDATE).await
    }
}

/// The roles and direct permissions chosen for a person, and (read by `Workspace::allows`) the
/// tenant the page was opened for. A list left out is an empty one: a form with nothing ticked
/// sends nothing.
#[laravel::input]
pub struct AccessForm {
    roles: Option<Vec<String>>,
    permissions: Option<Vec<String>>,
}

impl AccessForm {
    /// The roles and permissions chosen, sorted and each once.
    pub fn chosen(self) -> (Vec<String>, Vec<String>) {
        let sorted = |mut names: Vec<String>| {
            names.sort();
            names.dedup();
            names
        };

        (
            sorted(self.roles.unwrap_or_default()),
            sorted(self.permissions.unwrap_or_default()),
        )
    }
}

impl ValidatesRequest for AccessForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::PERMISSIONS_MANAGE).await
    }
}

/// The branches someone is limited to; none lifts the limit.
#[laravel::input]
pub struct BranchLimitForm {
    pub branch_ids: Option<Vec<u64>>,
}

impl ValidatesRequest for BranchLimitForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::PERMISSIONS_MANAGE).await
    }
}

/// A change to someone's employment, and (read by `Workspace::allows`) the tenant of the page.
#[laravel::input]
pub struct EmploymentChangeForm {
    #[validate(
        required.message("Pilih jenis perubahan."),
        one_of(
            "placement",
            "renewal",
            "permanent",
            "promotion",
            "mutation",
            "demotion",
            "termination",
            "resignation",
            "correction"
        )
        .message("Jenis perubahan tidak valid."),
        label = "Jenis perubahan"
    )]
    pub movement: String,
    #[validate(invalid = "Cabang tidak valid.", label = "Cabang")]
    pub branch_id: Option<u64>,
    #[validate(invalid = "Atasan tidak valid.", label = "Atasan")]
    pub manager_id: Option<u64>,
    #[validate(
        required.message("Pilih jenis hubungan kerja."),
        one_of("permanent", "contract", "probation", "intern", "freelance").message("Jenis hubungan kerja tidak valid."),
        label = "Jenis hubungan kerja"
    )]
    pub employment_type: String,
    #[validate(max_length(100).message(":Attribute paling banyak :max karakter."), label = "Jabatan")]
    pub position: Option<String>,
    #[validate(max_length(100).message(":Attribute paling banyak :max karakter."), label = "Departemen")]
    pub department: Option<String>,
    #[validate(invalid = "Akhir kontrak tidak valid.", label = "Akhir kontrak")]
    pub contract_end: Option<Date>,
    #[validate(
        required.message("Isi tanggal berlaku."),
        invalid = "Tanggal berlaku tidak valid.",
        label = "Tanggal berlaku"
    )]
    pub effective_date: Date,
    #[validate(
        required.message("Tulis alasan perubahan."),
        max_length(500).message(":Attribute paling banyak :max karakter."),
        label = "Alasan"
    )]
    pub reason: String,
    pub affects_salary: Option<bool>,
    #[validate(invalid = "Dokumen tidak valid.", label = "Dokumen dasar")]
    pub document_id: Option<u64>,
    /// Read only for a dismissal or a resignation.
    pub never_started: Option<bool>,
}

impl EmploymentChangeForm {
    pub fn terms(self) -> EmploymentTerms {
        // The `one_of` rule leaves only the words `parse` knows.
        let employment_type = EmploymentType::parse(&self.employment_type).unwrap_or(EmploymentType::Freelance);

        let movement = Movement::parse(&self.movement).unwrap_or(Movement::Correction);

        EmploymentTerms {
            movement,
            employment_type,
            position: self.position,
            department: self.department,
            branch_id: self.branch_id,
            branch: None,
            manager_id: self.manager_id,
            // Someone leaving has no agreement left to end.
            contract_end: self.contract_end.filter(|_| movement.ends().is_none()),
            effective_date: self.effective_date,
            reason: self.reason,
            affects_salary: self.affects_salary.unwrap_or_default(),
            document_id: self.document_id,
            // Like the end of a contract, it means nothing to a change that does not end the employment.
            never_started: self.never_started.unwrap_or_default() && movement.ends().is_some(),
        }
    }
}

impl ValidatesRequest for EmploymentChangeForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_UPDATE).await
    }
}

/// The same change asked for by another system, which names its tenant by its token.
#[laravel::input]
pub struct ApiEmploymentChangeForm {
    #[validate(
        required.message("Pilih jenis perubahan."),
        one_of(
            "placement",
            "renewal",
            "permanent",
            "promotion",
            "mutation",
            "demotion",
            "termination",
            "resignation",
            "correction"
        )
        .message("Jenis perubahan tidak valid."),
        label = "Jenis perubahan"
    )]
    pub movement: String,
    #[validate(invalid = "Cabang tidak valid.", label = "Cabang")]
    pub branch_id: Option<u64>,
    #[validate(invalid = "Atasan tidak valid.", label = "Atasan")]
    pub manager_id: Option<u64>,
    #[validate(
        required.message("Pilih jenis hubungan kerja."),
        one_of("permanent", "contract", "probation", "intern", "freelance").message("Jenis hubungan kerja tidak valid."),
        label = "Jenis hubungan kerja"
    )]
    pub employment_type: String,
    #[validate(max_length(100).message(":Attribute paling banyak :max karakter."), label = "Jabatan")]
    pub position: Option<String>,
    #[validate(max_length(100).message(":Attribute paling banyak :max karakter."), label = "Departemen")]
    pub department: Option<String>,
    #[validate(invalid = "Akhir kontrak tidak valid.", label = "Akhir kontrak")]
    pub contract_end: Option<Date>,
    #[validate(
        required.message("Isi tanggal berlaku."),
        invalid = "Tanggal berlaku tidak valid.",
        label = "Tanggal berlaku"
    )]
    pub effective_date: Date,
    #[validate(
        required.message("Tulis alasan perubahan."),
        max_length(500).message(":Attribute paling banyak :max karakter."),
        label = "Alasan"
    )]
    pub reason: String,
    pub affects_salary: Option<bool>,
    #[validate(invalid = "Dokumen tidak valid.", label = "Dokumen dasar")]
    pub document_id: Option<u64>,
    /// Read only for a dismissal or a resignation.
    pub never_started: Option<bool>,
}

impl From<ApiEmploymentChangeForm> for EmploymentChangeForm {
    fn from(sent: ApiEmploymentChangeForm) -> Self {
        Self {
            movement: sent.movement,
            branch_id: sent.branch_id,
            manager_id: sent.manager_id,
            employment_type: sent.employment_type,
            position: sent.position,
            department: sent.department,
            contract_end: sent.contract_end,
            effective_date: sent.effective_date,
            reason: sent.reason,
            affects_salary: sent.affects_salary,
            document_id: sent.document_id,
            never_started: sent.never_started,
        }
    }
}

impl ValidatesRequest for ApiEmploymentChangeForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        let workspace = request.extension::<Workspace>().or_abort(500)?;
        workspace.authorize(permission::EMPLOYEES_UPDATE).await?;

        Ok(true)
    }
}

/// A second person's answer to a change that was asked for.
#[laravel::input]
pub struct EmploymentDecision {
    #[validate(
        required.message("Pilih setuju atau tolak."),
        one_of("approve", "reject").message("Keputusan tidak valid."),
        label = "Keputusan"
    )]
    pub decision: String,
    #[validate(max_length(500).message(":Attribute paling banyak :max karakter."), label = "Catatan")]
    pub note: Option<String>,
}

impl ValidatesRequest for EmploymentDecision {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_UPDATE).await
    }
}

/// Why a change still waiting is called off.
#[laravel::input]
pub struct Cancellation {
    #[validate(
        required.message("Tulis alasan pembatalan."),
        max_length(500).message(":Attribute paling banyak :max karakter."),
        label = "Alasan"
    )]
    pub reason: String,
}

impl ValidatesRequest for Cancellation {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_UPDATE).await
    }
}

/// Something handed over to an employee, and (read by `Workspace::allows`) the tenant of the page.
#[laravel::input]
pub struct AssetForm {
    /// The inventory code; a new one is made up when left out.
    #[validate(max_length(50).message(":Attribute paling banyak :max karakter."), label = "Kode aset")]
    pub code: Option<String>,
    #[validate(
        required.message("Pilih jenis aset."),
        one_of("laptop", "phone", "vehicle", "access_card", "other").message("Jenis aset tidak valid."),
        label = "Jenis aset"
    )]
    pub kind: String,
    #[validate(
        required.message("Isi nama aset."),
        max_length(100).message(":Attribute paling banyak :max karakter."),
        label = "Nama aset"
    )]
    pub name: String,
    #[validate(max_length(100).message(":Attribute paling banyak :max karakter."), label = "Nomor seri")]
    pub serial: Option<String>,
    #[validate(max_length(200).message(":Attribute paling banyak :max karakter."), label = "Kondisi")]
    pub condition: Option<String>,
    #[validate(
        required.message("Isi tanggal serah terima."),
        invalid = "Tanggal serah terima tidak valid.",
        label = "Tanggal serah terima"
    )]
    pub handed_over_on: Date,
}

impl AssetForm {
    pub fn handover(self) -> Handover {
        Handover {
            code: self.code,
            kind: asset_kind(&self.kind),
            name: self.name,
            serial: self.serial,
            condition: self.condition,
            handed_over_on: self.handed_over_on,
        }
    }
}

impl ValidatesRequest for AssetForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_UPDATE).await
    }
}

/// The word the `one_of` rule lets through, as the kind it names.
fn asset_kind(word: &str) -> AssetKind {
    match word {
        "laptop" => AssetKind::Laptop,
        "phone" => AssetKind::Phone,
        "vehicle" => AssetKind::Vehicle,
        "access_card" => AssetKind::AccessCard,
        _ => AssetKind::Other,
    }
}

/// A thing added to the inventory or changed there, and (read by `Workspace::allows`) the tenant.
#[laravel::input]
pub struct InventoryForm {
    #[validate(max_length(50).message(":Attribute paling banyak :max karakter."), label = "Kode aset")]
    pub code: Option<String>,
    #[validate(
        required.message("Pilih jenis aset."),
        one_of("laptop", "phone", "vehicle", "access_card", "other").message("Jenis aset tidak valid."),
        label = "Jenis aset"
    )]
    pub kind: String,
    #[validate(
        required.message("Isi nama aset."),
        max_length(100).message(":Attribute paling banyak :max karakter."),
        label = "Nama aset"
    )]
    pub name: String,
    #[validate(max_length(100).message(":Attribute paling banyak :max karakter."), label = "Nomor seri")]
    pub serial: Option<String>,
    #[validate(one_of("available", "assigned", "maintenance", "lost").message("Status tidak valid."), label = "Status")]
    pub status: Option<String>,
}

impl InventoryForm {
    pub fn details(&self) -> AssetDetails {
        AssetDetails {
            kind: asset_kind(&self.kind),
            name: self.name.clone(),
            serial: self.serial.clone(),
        }
    }

    pub fn status(&self) -> AssetStatus {
        asset_status(self.status.as_deref())
    }
}

impl ValidatesRequest for InventoryForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::EMPLOYEES_UPDATE).await
    }
}

fn asset_status(word: Option<&str>) -> AssetStatus {
    match word {
        Some("assigned") => AssetStatus::Assigned,
        Some("maintenance") => AssetStatus::Maintenance,
        Some("lost") => AssetStatus::Lost,
        _ => AssetStatus::Available,
    }
}

/// Something taken back from an employee.
#[laravel::input]
pub struct AssetReturnForm {
    #[validate(
        required.message("Isi tanggal kembali."),
        invalid = "Tanggal kembali tidak valid.",
        label = "Tanggal kembali"
    )]
    pub returned_on: Date,
    #[validate(max_length(200).message(":Attribute paling banyak :max karakter."), label = "Kondisi")]
    pub return_condition: Option<String>,
    /// Where the thing stands once it is back.
    #[validate(one_of("available", "maintenance", "lost").message("Keadaan tidak valid."), label = "Keadaan")]
    pub outcome: Option<String>,
}

impl AssetReturnForm {
    pub fn returned(self) -> Return {
        Return {
            on: self.returned_on,
            state: asset_status(self.outcome.as_deref()),
            condition: self.return_condition,
        }
    }
}

impl ValidatesRequest for AssetReturnForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_UPDATE).await
    }
}

/// A paper added to an employee's record. What the file is comes from its content, not its name.
#[laravel::input]
pub struct DocumentUpload {
    #[validate(
        required.message("Pilih berkas yang akan diunggah."),
        mimes("pdf", "jpg", "png").message("Berkas harus PDF, JPG, atau PNG."),
        max_kilobytes(5120).message("Ukuran berkas paling besar 5 MB."),
        invalid = "Pilih berkas yang akan diunggah.",
        label = "Berkas"
    )]
    pub file: UploadedFile,
    #[validate(
        required.message("Pilih jenis dokumen."),
        one_of("ktp", "npwp", "kk", "contract", "sp1", "sp2", "sp3", "kitas", "passport", "cv")
            .message("Jenis dokumen tidak valid."),
        label = "Jenis dokumen"
    )]
    pub kind: String,
    #[validate(invalid = "Tanggal tidak valid.", label = "Berlaku sampai")]
    pub expires_on: Option<Date>,
}

impl DocumentUpload {
    pub fn kind(&self) -> DocumentKind {
        match self.kind.as_str() {
            "ktp" => DocumentKind::Ktp,
            "npwp" => DocumentKind::Npwp,
            "kk" => DocumentKind::Kk,
            "contract" => DocumentKind::Contract,
            "sp1" => DocumentKind::Sp1,
            "sp2" => DocumentKind::Sp2,
            "sp3" => DocumentKind::Sp3,
            "kitas" => DocumentKind::Kitas,
            "cv" => DocumentKind::Cv,
            _ => DocumentKind::Passport,
        }
    }
}

impl ValidatesRequest for DocumentUpload {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_SENSITIVE).await
    }
}

/// Carries nothing but the tenant the page was opened for.
#[laravel::input]
pub struct DocumentRemoval {}

impl ValidatesRequest for DocumentRemoval {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_SENSITIVE).await
    }
}

/// What the identity file is asked for, and which employees go in it.
#[laravel::input]
pub struct IdentityExportForm {
    #[validate(
        required.message("Tulis keperluannya."),
        min_length(10).message("Tulis keperluan paling sedikit 10 karakter."),
        max_length(200).message(":Attribute paling banyak :max karakter."),
        label = "Keperluan"
    )]
    pub purpose: String,
    #[validate(one_of("xlsx", "csv").message("Format harus xlsx atau csv."), label = "Format")]
    pub format: Option<String>,
    #[validate(
        one_of("active", "inactive", "terminated", "resigned", "incoming").message("Status tidak valid."),
        label = "Status"
    )]
    pub status: Option<String>,
}

impl IdentityExportForm {
    pub fn wanted(&self) -> Wanted {
        let status = self.status.as_deref().and_then(|status| match status {
            "active" => Some(EmployeeStatus::Active),
            "inactive" => Some(EmployeeStatus::Inactive),
            "terminated" => Some(EmployeeStatus::Terminated),
            "resigned" => Some(EmployeeStatus::Resigned),
            "incoming" => Some(EmployeeStatus::Incoming),
            _ => None,
        });

        Wanted {
            purpose: self.purpose.trim().to_owned(),
            format: self.format.clone().unwrap_or_else(|| "xlsx".to_owned()),
            status,
        }
    }
}

impl ValidatesRequest for IdentityExportForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_EXPORT).await?;
        Workspace::allows(request, permission::EMPLOYEES_SENSITIVE).await
    }
}

/// A list of employees kept elsewhere, to compare with.
#[laravel::input]
pub struct ComparisonFile {
    #[validate(
        required.message("Pilih asal daftar."),
        one_of("finance", "branch").message("Asal daftar tidak valid."),
        label = "Asal daftar"
    )]
    pub source: String,
    #[validate(
        required.message("Pilih file yang akan dibandingkan."),
        extensions("xlsx", "csv").message("Berkas harus berformat .xlsx atau .csv."),
        max_kilobytes(5120).message("Ukuran file paling besar 5 MB."),
        invalid = "Pilih file yang akan dibandingkan.",
        label = "Berkas"
    )]
    pub file: UploadedFile,
}

impl ComparisonFile {
    pub fn source(&self) -> Source {
        match self.source.as_str() {
            "branch" => Source::Branch,
            _ => Source::Finance,
        }
    }
}

impl ValidatesRequest for ComparisonFile {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::EMPLOYEES_UPDATE).await
    }
}

/// What is done with a difference: settled with a note, or else given to someone (or to nobody).
#[laravel::input]
pub struct IssueChange {
    #[validate(max_length(500).message(":Attribute paling banyak :max karakter."), label = "Penyelesaian")]
    pub resolution: Option<String>,
    pub owner: Option<String>,
}

impl ValidatesRequest for IssueChange {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::EMPLOYEES_UPDATE).await
    }
}

/// Approving or refusing someone else's request for the identity file.
#[laravel::input]
pub struct IdentityDecision {
    #[validate(required.message("Pilih keputusan."), label = "Keputusan")]
    pub approve: bool,
}

impl ValidatesRequest for IdentityDecision {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_SENSITIVE).await
    }
}

/// The fields that are wrong, by the names of the API contract.
pub type Fields = Map<String, Value>;

pub fn wrong(fields: &mut Fields, field: &str, message: &str) {
    if let Some(messages) = fields.entry(field).or_insert_with(|| json!([])).as_array_mut() {
        messages.push(json!(message));
    }
}

pub use crate::shared::events::idempotency::key_of as idempotency_key;

/// The record a change is laid over.
pub struct Current {
    pub employee: Employee,
    pub employed: Option<Employed>,
}

/// A text value of the body, trimmed; `None` when it is empty or `null`. A value that is not text
/// is a problem with that field.
pub fn text<'a>(sent: &'a Fields, name: &str, fields: &mut Fields) -> Option<&'a str> {
    match sent.get(name)? {
        Value::Null => None,
        Value::String(value) => Some(value.trim()).filter(|value| !value.is_empty()),
        _ => {
            wrong(fields, name, "Isi dengan teks.");
            None
        }
    }
}

/// An employee as another system sends one, in the names of the API contract, laid over the record
/// being changed (none for a new one) and held to the rules of the employee form. A field not sent
/// is kept; one sent empty is cleared. The second value is the agreement asked for, when it is new
/// or differs from the one in force.
pub async fn employee_form(
    sent: &Fields,
    current: Option<&Current>,
) -> laravel::Result<Result<(EmployeeForm, Option<Employed>), Fields>> {
    let mut fields = Fields::new();
    let kept = current.map(|current| &current.employee);
    let pick = |fields: &mut Fields, name: &str, kept: Option<&String>| {
        if !sent.contains_key(name) {
            return kept.cloned();
        }
        text(sent, name, fields).map(str::to_owned)
    };
    let day = |fields: &mut Fields, name: &str, kept: Option<Date>| {
        if !sent.contains_key(name) {
            return kept;
        }
        let date = text(sent, name, fields)?.parse::<Date>().ok();
        if date.is_none() {
            wrong(fields, name, "Tanggal harus berformat YYYY-MM-DD.");
        }
        date
    };

    let status = match pick(&mut fields, "status", None) {
        None => kept.map_or(EmployeeStatus::Active, |employee| employee.status),
        Some(word) => api_status(&word).unwrap_or_else(|| {
            wrong(
                &mut fields,
                "status",
                "Status harus ACTIVE, INACTIVE, RESIGNED, TERMINATED, atau INCOMING.",
            );
            EmployeeStatus::Active
        }),
    };
    let kind = pick(&mut fields, "employment_status", None).and_then(|word| {
        let kind = match word.as_str() {
            "PKWTT" => Some(EmploymentType::Permanent),
            "PKWT" => Some(EmploymentType::Contract),
            "PROBATION" => Some(EmploymentType::Probation),
            "INTERN" => Some(EmploymentType::Intern),
            "FREELANCE" => Some(EmploymentType::Freelance),
            _ => None,
        };
        if kind.is_none() {
            wrong(
                &mut fields,
                "employment_status",
                "Isi dengan PROBATION, PKWT, PKWTT, INTERN, atau FREELANCE.",
            );
        }
        kind
    });
    let held = current.and_then(|current| current.employed);
    let kind = kind.or(held.map(|(kind, _)| kind));
    // A new kind of agreement does not inherit the end of the old one.
    let inherited = held
        .filter(|(before, _)| Some(*before) == kind)
        .and_then(|(_, end)| end);
    let contract_end = day(&mut fields, "contract_end_date", inherited);
    let hire_date = day(&mut fields, "join_date", kept.and_then(|employee| employee.hire_date));
    let effective_date = day(&mut fields, "effective_date", None);

    let form = EmployeeForm {
        employee_number: pick(
            &mut fields,
            "employee_code",
            kept.map(|employee| &employee.employee_number),
        )
        .unwrap_or_default(),
        full_name: pick(&mut fields, "full_name", kept.map(|employee| &employee.full_name)).unwrap_or_default(),
        email: pick(&mut fields, "email", kept.and_then(|employee| employee.email.as_ref()))
            .map(|email| email.to_lowercase()),
        phone: pick(&mut fields, "phone", kept.and_then(|employee| employee.phone.as_ref())),
        birth_date: day(&mut fields, "birth_date", kept.and_then(|employee| employee.birth_date)),
        gender: pick(
            &mut fields,
            "gender",
            kept.and_then(|employee| employee.gender.as_ref()),
        ),
        department: pick(
            &mut fields,
            "department",
            kept.and_then(|employee| employee.department.as_ref()),
        ),
        position: pick(
            &mut fields,
            "position",
            kept.and_then(|employee| employee.position.as_ref()),
        ),
        hire_date,
        status,
        address: pick(
            &mut fields,
            "address",
            kept.and_then(|employee| employee.address.as_ref()),
        ),
        reason: pick(&mut fields, "reason", None),
        effective_date,
        employment_type: kind.map(|kind| kind.as_str().to_owned()),
        contract_end,
    };
    match form.validate().await {
        Ok(()) => {}
        Err(ValidationError::Invalid(invalid)) => {
            for (field, messages) in invalid.errors() {
                let name = match field.as_ref() {
                    "employee_number" => "employee_code",
                    "hire_date" => "join_date",
                    "contract_end" => "contract_end_date",
                    "employment_type" => "employment_status",
                    other => other,
                };
                for message in messages {
                    wrong(&mut fields, name, message);
                }
            }
        }
        Err(ValidationError::Failed(failure)) => return Err(failure),
    }

    if current.is_none() {
        if form.hire_date.is_none() && !fields.contains_key("join_date") {
            wrong(&mut fields, "join_date", "Tanggal masuk wajib diisi.");
        }
        if kind.is_none() && !fields.contains_key("employment_status") {
            wrong(&mut fields, "employment_status", "Jenis hubungan kerja wajib diisi.");
        }
    }
    let asked = kind
        .map(|kind| (kind, contract_end))
        .filter(|asked| held != Some(*asked));
    if let Some((kind, end)) = asked {
        let today = tenancy::today();
        let starts = effective_date
            .or(current.is_none().then_some(hire_date).flatten())
            .unwrap_or(today);
        let problem = kind.contract_end_problem(starts, end).map(|problem| match problem {
            ContractEndProblem::Missing => "Isi akhir kontrak untuk jenis ini.",
            ContractEndProblem::NotAllowed => "Karyawan tetap tidak punya akhir kontrak.",
            ContractEndProblem::BeforeItStarts => "Akhir kontrak tidak boleh sebelum tanggal berlaku.",
        });
        if let Some(problem) = problem {
            wrong(&mut fields, "contract_end_date", problem);
        }
    }
    if current.is_some() {
        if form.reason.is_none() {
            wrong(&mut fields, "reason", "Tulis alasan perubahan.");
        }
        if effective_date.is_some_and(|date| date > tenancy::today()) {
            wrong(
                &mut fields,
                "effective_date",
                "Tanggal berlaku tidak boleh di masa depan.",
            );
        }
    }

    Ok(if fields.is_empty() {
        Ok((form, asked))
    } else {
        Err(fields)
    })
}

/// Why another system deletes an employee.
pub fn removal_reason(sent: &Fields) -> Result<String, Fields> {
    let mut fields = Fields::new();
    let reason = text(sent, "reason", &mut fields).unwrap_or_default();
    if (1..=500).contains(&reason.chars().count()) {
        return Ok(reason.to_owned());
    }
    wrong(
        &mut fields,
        "reason",
        "Tulis alasan penghapusan, paling banyak 500 karakter.",
    );

    Err(fields)
}

/// What narrows the API's list.
#[laravel::query]
pub struct ApiEmployeeQuery {
    pub search: Option<String>,
    pub status: Option<String>,
    pub branch_id: Option<String>,
    pub page: Option<String>,
    pub per_page: Option<String>,
}

/// The status a word of the contract names.
pub fn api_status(word: &str) -> Option<EmployeeStatus> {
    match word {
        "ACTIVE" => Some(EmployeeStatus::Active),
        "INACTIVE" => Some(EmployeeStatus::Inactive),
        "RESIGNED" => Some(EmployeeStatus::Resigned),
        "TERMINATED" => Some(EmployeeStatus::Terminated),
        "INCOMING" => Some(EmployeeStatus::Incoming),
        _ => None,
    }
}

/// The file another system imports.
#[laravel::input]
pub struct ApiImport {
    #[validate(
        required.message("Kirim file di field `file`."),
        extensions("xlsx", "csv").message("Berkas harus berformat .xlsx atau .csv."),
        max_kilobytes(5120).message("Ukuran file paling besar 5 MB."),
        label = "Berkas"
    )]
    pub file: UploadedFile,
    /// Check the file without writing anything.
    pub dry_run: Option<bool>,
}

impl ValidatesRequest for ApiImport {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        let workspace = request.extension::<Workspace>().or_abort(500)?;
        workspace.authorize(permission::EMPLOYEES_IMPORT).await?;

        Ok(true)
    }
}

/// A letter HR writes once, with `{{…}}` where a value goes.
#[laravel::input]
pub struct TemplateForm {
    #[validate(
        required.message(":Attribute wajib diisi."),
        max_length(120).message(":Attribute paling banyak :max karakter."),
        label = "Nama templat"
    )]
    pub name: String,
    #[validate(
        required.message("Pilih jenis dokumen."),
        one_of("contract", "sp1", "sp2", "sp3").message("Jenis dokumen tidak valid.")
    )]
    pub kind: String,
    #[validate(
        required.message(":Attribute wajib diisi."),
        max_length(10000).message(":Attribute paling banyak :max karakter."),
        label = "Isi dokumen"
    )]
    pub body: String,
}

impl TemplateForm {
    pub fn details(&self) -> TemplateDetails {
        TemplateDetails {
            name: self.name.trim().to_owned(),
            kind: match self.kind.as_str() {
                "sp1" => DocumentKind::Sp1,
                "sp2" => DocumentKind::Sp2,
                "sp3" => DocumentKind::Sp3,
                _ => DocumentKind::Contract,
            },
            body: self.body.clone(),
        }
    }
}

impl ValidatesRequest for TemplateForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows_company_wide(request, permission::EMPLOYEES_SENSITIVE).await
    }
}

/// The letter to make for one employee.
#[laravel::input]
pub struct DraftForm {
    #[validate(required.message("Pilih templat dokumen."), invalid = "Templat tidak valid.")]
    pub template: u64,
    #[validate(invalid = "Tanggal mulai tidak valid.", label = "Tanggal mulai")]
    pub start_date: Option<Date>,
    #[validate(invalid = "Tanggal berakhir tidak valid.", label = "Tanggal berakhir")]
    pub end_date: Option<Date>,
}

impl ValidatesRequest for DraftForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_SENSITIVE).await
    }
}

/// Carries nothing but the tenant the page was opened for, for what only `employees.sensitive` may
/// press.
#[laravel::input]
pub struct SensitiveAction {}

impl ValidatesRequest for SensitiveAction {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_SENSITIVE).await
    }
}

/// The employee's signature: that they have read the letter and agree to it.
#[laravel::input]
pub struct OwnSignature {
    #[validate(accepted.message("Centang bahwa Anda sudah membaca dan menyetujui dokumen ini."))]
    pub agreed: Option<bool>,
}

impl ValidatesRequest for OwnSignature {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::SELF_VIEW).await
    }
}

/// Why the employee will not sign.
#[laravel::input]
pub struct LetterRefusal {
    #[validate(
        required.message("Tulis alasan penolakan."),
        max_length(500).message(":Attribute paling banyak :max karakter."),
        label = "Alasan"
    )]
    pub reason: String,
}

impl ValidatesRequest for LetterRefusal {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::SELF_VIEW).await
    }
}

/// What a person asks to have changed on their record. A field left empty stays as it is.
#[laravel::input]
pub struct ProfileChangeForm {
    #[validate(
        max_length(160).message(":Attribute paling banyak :max karakter."),
        label = "Nama lengkap"
    )]
    pub full_name: Option<String>,
    #[validate(invalid = "Tanggal lahir tidak valid.", label = "Tanggal lahir")]
    pub birth_date: Option<Date>,
    #[validate(one_of("male", "female").message("Jenis kelamin tidak valid."), label = "Jenis kelamin")]
    pub gender: Option<String>,
    #[validate(digits(16).message("NIK harus 16 angka."), label = "NIK")]
    pub nik: Option<String>,
    #[validate(
        digits_between(15, 16).message("NPWP harus 15 atau 16 angka, tanpa titik dan strip."),
        label = "NPWP"
    )]
    pub npwp: Option<String>,
    #[validate(
        digits_between(8, 16).message("Nomor BPJS Kesehatan harus 8 sampai 16 angka."),
        label = "BPJS Kesehatan"
    )]
    pub bpjs_health: Option<String>,
    #[validate(
        digits_between(8, 16).message("Nomor BPJS Ketenagakerjaan harus 8 sampai 16 angka."),
        label = "BPJS Ketenagakerjaan"
    )]
    pub bpjs_employment: Option<String>,
    #[validate(
        one_of("TK/0", "TK/1", "TK/2", "TK/3", "K/0", "K/1", "K/2", "K/3").message("Status PTKP tidak valid."),
        label = "Status PTKP"
    )]
    pub ptkp_status: Option<String>,
    #[validate(
        max_length(100).message(":Attribute paling banyak :max karakter."),
        label = "Nama bank"
    )]
    pub bank_name: Option<String>,
    #[validate(
        digits_between(5, 30).message("Nomor rekening harus 5 sampai 30 angka, tanpa spasi dan strip."),
        label = "Nomor rekening"
    )]
    pub bank_account: Option<String>,
    #[validate(
        max_length(160).message(":Attribute paling banyak :max karakter."),
        label = "Nama pemilik rekening"
    )]
    pub bank_holder: Option<String>,
    #[validate(
        mimes("pdf", "jpg", "png").message("Bukti harus PDF, JPG, atau PNG."),
        max_kilobytes(5120).message("Ukuran bukti paling besar 5 MB."),
        invalid = "Bukti tidak bisa dibaca.",
        label = "Bukti"
    )]
    pub proof: Option<UploadedFile>,
}

impl ProfileChangeForm {
    pub fn change(&self) -> ProfileChange {
        let text = |value: &Option<String>| {
            value
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        };

        ProfileChange {
            full_name: text(&self.full_name),
            birth_date: self.birth_date,
            gender: text(&self.gender),
            nik: text(&self.nik),
            npwp: text(&self.npwp),
            bpjs_health: text(&self.bpjs_health),
            bpjs_employment: text(&self.bpjs_employment),
            ptkp_status: text(&self.ptkp_status),
            bank_name: text(&self.bank_name),
            bank_account: text(&self.bank_account),
            bank_holder: text(&self.bank_holder),
        }
    }

    /// The proof as it came in, if one did.
    pub async fn paper(&self) -> laravel::Result<Option<Paper>> {
        let Some(file) = &self.proof else {
            return Ok(None);
        };
        let name = file.client_name().rsplit(['/', '\\']).next().unwrap_or_default();

        Ok(Some(Paper {
            name: name.chars().take(160).collect(),
            // The `mimes` rule read it from the content, so there is one.
            mime: file.content_type().or_abort(422)?.to_owned(),
            contents: file.bytes().await?.to_vec(),
        }))
    }
}

impl ValidatesRequest for ProfileChangeForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::SELF_UPDATE).await
    }
}

/// Agreeing to a change of profile, or turning it down with the reason.
#[laravel::input]
pub struct ProfileDecisionForm {
    pub approve: bool,
    #[validate(
        max_length(300).message(":Attribute paling banyak :max karakter."),
        label = "Alasan"
    )]
    pub note: Option<String>,
}

impl ValidatesRequest for ProfileDecisionForm {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Workspace::allows(request, permission::EMPLOYEES_SENSITIVE).await
    }
}

/// What a call of the platform's support staff carries: the tenant, which the order already named and
/// which is only compared, and the parameters. Nothing else is taken.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SupportBody {
    #[allow(dead_code)]
    pub tenant: String,
    pub params: Value,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct OfEmployeeRole {
    employee_number: String,
    role: String,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct OfEmployeePermission {
    employee_number: String,
    permission: String,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct OfEmployee {
    employee_number: String,
}

/// The longest number of an employee the platform's catalog lets through.
const LONGEST_EMPLOYEE_NUMBER: usize = 64;

/// What `params` come to for this operation, or why they are not its own: a key it does not take, a
/// missing or mistyped one, a number that is not a plain one.
pub fn support_command(operation: Operation, params: Value) -> Result<SupportCommand, &'static str> {
    const REFUSED: &str = "Parameter tidak sesuai dengan operasi ini.";
    let number = |number: String| {
        let length = number.chars().count();
        let plain = number == number.trim() && !number.chars().any(char::is_control);

        ((1..=LONGEST_EMPLOYEE_NUMBER).contains(&length) && plain)
            .then_some(number)
            .ok_or(REFUSED)
    };

    match operation {
        Operation::AddRole | Operation::RemoveRole => {
            let given: OfEmployeeRole = serde_json::from_value(params).map_err(|_| REFUSED)?;
            let (employee_number, role) = (number(given.employee_number)?, given.role);

            Ok(match operation {
                Operation::AddRole => SupportCommand::AddRole { employee_number, role },
                _ => SupportCommand::RemoveRole { employee_number, role },
            })
        }
        Operation::GrantPermission | Operation::RevokePermission => {
            let given: OfEmployeePermission = serde_json::from_value(params).map_err(|_| REFUSED)?;
            let (employee_number, permission) = (number(given.employee_number)?, given.permission);

            Ok(match operation {
                Operation::GrantPermission => SupportCommand::GrantPermission {
                    employee_number,
                    permission,
                },
                _ => SupportCommand::RevokePermission {
                    employee_number,
                    permission,
                },
            })
        }
        Operation::RevokeAccess => {
            let given: OfEmployee = serde_json::from_value(params).map_err(|_| REFUSED)?;

            Ok(SupportCommand::RevokeAccess {
                employee_number: number(given.employee_number)?,
            })
        }
    }
}
