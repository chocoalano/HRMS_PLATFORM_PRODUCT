//! What a use case is given. The same rules hold for the form and for each row of a file.

use laravel::time::civil::Date;
use serde::Serialize;

use crate::domains::employees::domain::{
    EmployeeCriteria, EmployeeDetails, EmployeeIdentity, EmployeeStatus, EmploymentType,
};

/// What a new record starts with besides its details: why it was added, from which day that holds,
/// and how the person is employed, when the caller says.
#[derive(Default)]
pub struct Starting {
    pub reason: Option<String>,
    pub effective_date: Option<Date>,
    pub employment: Option<(EmploymentType, Option<Date>)>,
}

/// The columns of an import and an export file, in order. The first row of every file.
pub const COLUMNS: [&str; 13] = [
    "employee_number",
    "full_name",
    "email",
    "phone",
    "birth_date",
    "gender",
    "department",
    "position",
    "hire_date",
    "status",
    "address",
    "employment_type",
    "contract_end",
];

/// How many of [`COLUMNS`], from the start, a file must have. The rest may be left out.
pub const REQUIRED_COLUMNS: usize = 11;

/// What the form for a new employee and for a changed one submit, and what each row of an imported
/// file becomes, so both are held to the same rules. `tenant_id`, `user_id` and `deleted_at` are not
/// here, so neither a request nor a file can set them.
#[laravel::input]
pub struct EmployeeForm {
    #[validate(
        required.message(":Attribute wajib diisi."),
        max_length(32).message(":Attribute paling banyak :max karakter."),
        label = "Nomor karyawan"
    )]
    pub employee_number: String,
    #[validate(
        required.message(":Attribute wajib diisi."),
        max_length(160).message(":Attribute paling banyak :max karakter."),
        label = "Nama lengkap"
    )]
    pub full_name: String,
    #[transform(lowercase)]
    #[validate(
        required.message(":Attribute wajib diisi."),
        email.message("Masukkan alamat email yang valid."),
        max_length(160).message(":Attribute paling banyak :max karakter."),
        label = "Email"
    )]
    pub email: Option<String>,
    #[validate(
        max_length(32).message(":Attribute paling banyak :max karakter."),
        label = "Telepon"
    )]
    pub phone: Option<String>,
    #[validate(invalid = "Tanggal lahir tidak valid.", label = "Tanggal lahir")]
    pub birth_date: Option<Date>,
    #[validate(
        one_of("male", "female").message("Jenis kelamin tidak valid."),
        label = "Jenis kelamin"
    )]
    pub gender: Option<String>,
    #[validate(
        max_length(120).message(":Attribute paling banyak :max karakter."),
        label = "Departemen"
    )]
    pub department: Option<String>,
    #[validate(
        max_length(120).message(":Attribute paling banyak :max karakter."),
        label = "Jabatan"
    )]
    pub position: Option<String>,
    #[validate(invalid = "Tanggal masuk tidak valid.", label = "Tanggal masuk")]
    pub hire_date: Option<Date>,
    #[validate(
        required.message(":Attribute wajib diisi."),
        invalid = "Status tidak valid.",
        label = "Status"
    )]
    pub status: EmployeeStatus,
    #[validate(
        max_length(500).message(":Attribute paling banyak :max karakter."),
        label = "Alamat"
    )]
    pub address: Option<String>,
    /// Why the record changes. A change to a kept record cannot do without it.
    #[validate(
        max_length(500).message(":Attribute paling banyak :max karakter."),
        label = "Alasan"
    )]
    pub reason: Option<String>,
    /// The day the change holds from; today when left out.
    #[validate(invalid = "Tanggal berlaku tidak valid.", label = "Berlaku mulai")]
    pub effective_date: Option<Date>,
    /// Only a new record takes these two; later ones are recorded as employment changes.
    #[validate(
        one_of("permanent", "contract", "probation", "intern", "freelance").message("Jenis hubungan kerja tidak valid."),
        label = "Jenis hubungan kerja"
    )]
    pub employment_type: Option<String>,
    #[validate(invalid = "Akhir kontrak tidak valid.", label = "Akhir kontrak")]
    pub contract_end: Option<Date>,
}

impl EmployeeForm {
    pub fn details(&self) -> EmployeeDetails {
        EmployeeDetails {
            employee_number: self.employee_number.clone(),
            full_name: self.full_name.clone(),
            email: self.email.clone(),
            phone: self.phone.clone(),
            birth_date: self.birth_date,
            gender: self.gender.clone(),
            department: self.department.clone(),
            position: self.position.clone(),
            hire_date: self.hire_date,
            status: self.status,
            address: self.address.clone(),
        }
    }
}

/// The tax-free income statuses of PPh 21: not married or married, with up to three dependants.
pub const PTKP_STATUSES: [&str; 8] = ["TK/0", "TK/1", "TK/2", "TK/3", "K/0", "K/1", "K/2", "K/3"];

/// The fields of [`IdentityForm`]. A refused form must not leave them in the session.
pub const IDENTITY_FIELDS: [&str; 8] = [
    "nik",
    "npwp",
    "bpjs_health",
    "bpjs_employment",
    "ptkp_status",
    "bank_name",
    "bank_account",
    "bank_holder",
];

/// What the form of an employee's identity and pay numbers submits. A field left empty is cleared.
#[laravel::input]
pub struct IdentityForm {
    #[validate(
        max_length(500).message(":Attribute paling banyak :max karakter."),
        label = "Alasan"
    )]
    pub reason: Option<String>,
    #[validate(invalid = "Tanggal berlaku tidak valid.", label = "Berlaku mulai")]
    pub effective_date: Option<Date>,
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
}

impl IdentityForm {
    pub fn identity(&self) -> EmployeeIdentity {
        EmployeeIdentity {
            nik: self.nik.clone(),
            npwp: self.npwp.clone(),
            bpjs_health: self.bpjs_health.clone(),
            bpjs_employment: self.bpjs_employment.clone(),
            ptkp_status: self.ptkp_status.clone(),
            bank_name: self.bank_name.clone(),
            bank_account: self.bank_account.clone(),
            bank_holder: self.bank_holder.clone(),
        }
    }
}

/// What the employee list is narrowed by. `q` looks in the number, name and email, and `department`
/// is the whole name, in any case. A bookmark that makes no sense falls back to showing everything.
#[laravel::query]
#[derive(Serialize)]
pub struct EmployeeFilters {
    #[validate(max_length(100))]
    pub q: Option<String>,
    pub status: Option<EmployeeStatus>,
    #[validate(max_length(120))]
    pub department: Option<String>,
    #[validate(min_value(1))]
    pub page: Option<u32>,
}

impl EmployeeFilters {
    pub fn criteria(&self) -> EmployeeCriteria {
        EmployeeCriteria {
            q: self.q.clone(),
            status: self.status,
            department: self.department.clone(),
        }
    }
}

/// One named operation of the platform's support staff, with what it is done to. The employee is
/// named by number, as the platform knows nobody by the local id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SupportCommand {
    AddRole {
        employee_number: String,
        role: String,
    },
    RemoveRole {
        employee_number: String,
        role: String,
    },
    GrantPermission {
        employee_number: String,
        permission: String,
    },
    RevokePermission {
        employee_number: String,
        permission: String,
    },
    RevokeAccess {
        employee_number: String,
    },
}
