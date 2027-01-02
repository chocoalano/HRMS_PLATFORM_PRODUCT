//! What the payroll page is given.

use serde::Serialize;

use std::collections::HashMap;

use crate::domains::integrations::{Delivery, DeliveryStatus};
use crate::domains::leave::Days;
use crate::domains::organization::Person;
use crate::domains::payroll::Salary;
use crate::domains::payroll::reconcile_accounting::{Reconciliation, Row as ReconciliationRow};
use crate::domains::payroll::report_payroll::{Aging, Breakdown, PeriodFigures, WithholdingRow};
use crate::domains::payroll::run_cutoff::{Overview, Readiness};
use crate::domains::payroll::run_payroll::{Row, Unsettled};
use crate::domains::payroll::{Cutoff, Exception, ExceptionKind, ExceptionStatus, Export, Line, is_statutory};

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

#[derive(Serialize)]
pub struct LineView {
    pub component: &'static str,
    pub amount: i64,
    pub taxable: bool,
    pub source_type: String,
    pub source_id: Option<u64>,
    pub detail: String,
    /// What the employer pays alongside, for a line that does not move the pay.
    pub memo: i64,
    /// The rate rows and figures the amount was worked out from.
    pub basis: Option<serde_json::Value>,
}

impl From<&Line> for LineView {
    fn from(line: &Line) -> Self {
        Self {
            component: line.component.as_str(),
            amount: line.amount,
            taxable: line.taxable,
            source_type: line.source_type.clone(),
            source_id: line.source_id,
            detail: line.detail.clone(),
            memo: line.memo,
            basis: line.basis.clone(),
        }
    }
}

/// One person's lines in a snapshot, and what they come to.
#[derive(Serialize)]
pub struct EmployeeLines {
    pub employee_id: u64,
    pub number: String,
    pub name: String,
    pub net: i64,
    pub lines: Vec<LineView>,
}

/// The lines grouped by person, in the order the snapshot has them.
pub fn by_employee(lines: &[Line]) -> Vec<EmployeeLines> {
    let mut groups: Vec<EmployeeLines> = Vec::new();
    let mut at: HashMap<u64, usize> = HashMap::new();
    for line in lines {
        let index = *at.entry(line.employee_id).or_insert_with(|| {
            groups.push(EmployeeLines {
                employee_id: line.employee_id,
                number: line.employee_number.clone(),
                name: line.employee_name.clone(),
                net: 0,
                lines: Vec::new(),
            });
            groups.len() - 1
        });
        groups[index].net += line.amount;
        groups[index].lines.push(LineView::from(line));
    }

    groups
}

#[derive(Serialize)]
pub struct ExceptionView {
    pub id: u64,
    pub kind: &'static str,
    pub employee: Option<String>,
    pub amount: i64,
    pub open: bool,
    pub note: Option<String>,
}

impl ExceptionView {
    pub fn of(one: &Exception, names: &HashMap<u64, String>) -> Self {
        Self {
            id: one.id,
            kind: kind_name(one.kind),
            employee: one.employee_id.and_then(|id| names.get(&id).cloned()),
            amount: one.amount,
            open: one.status == ExceptionStatus::Open,
            note: one.note.clone(),
        }
    }
}

#[derive(Serialize)]
pub struct ReadinessView {
    pub blockers: Vec<String>,
    pub warnings: Vec<String>,
}

impl From<Readiness> for ReadinessView {
    fn from(readiness: Readiness) -> Self {
        Self {
            blockers: readiness.blockers,
            warnings: readiness.warnings,
        }
    }
}

#[derive(Serialize)]
pub struct ExportView {
    pub idempotency_key: String,
    pub contract: String,
    pub checksum: String,
    pub acknowledged_ref: Option<String>,
    pub acknowledged_total: Option<i64>,
}

impl From<Export> for ExportView {
    fn from(export: Export) -> Self {
        Self {
            idempotency_key: export.idempotency_key,
            contract: export.contract,
            checksum: export.checksum,
            acknowledged_ref: export.acknowledged_ref,
            acknowledged_total: export.acknowledged_total,
        }
    }
}

/// A period as the page shows it. A month nobody previewed is "open".
#[derive(Serialize)]
pub struct CutoffView {
    pub state: &'static str,
    pub version: u32,
    pub prepared_at: Option<String>,
    pub locked_at: Option<String>,
    pub reopen_reason: Option<String>,
    pub total: i64,
    /// The snapshot holds BPJS, PPh 21 and THR.
    pub statutory: bool,
}

impl CutoffView {
    pub fn of(overview: &Overview) -> Self {
        let cutoff = overview.cutoff.as_ref();

        Self {
            state: cutoff.map_or("open", |cutoff| cutoff.state.as_str()),
            version: cutoff.map_or(1, |cutoff| cutoff.version),
            prepared_at: cutoff.and_then(|cutoff| cutoff.prepared_at).map(|at| at.to_string()),
            locked_at: cutoff.and_then(|cutoff| cutoff.locked_at).map(|at| at.to_string()),
            reopen_reason: cutoff.and_then(|cutoff| cutoff.reopen_reason.clone()),
            total: overview.snapshot.as_ref().map_or(0, |snapshot| snapshot.total),
            statutory: overview
                .snapshot
                .as_ref()
                .is_some_and(|snapshot| is_statutory(&snapshot.rule_version)),
        }
    }
}

/// A period in the list beside the page.
#[derive(Serialize)]
pub struct PeriodLink {
    pub period: String,
    pub state: &'static str,
    pub version: u32,
}

impl From<&Cutoff> for PeriodLink {
    fn from(cutoff: &Cutoff) -> Self {
        Self {
            period: cutoff.period.clone(),
            state: cutoff.state.as_str(),
            version: cutoff.version,
        }
    }
}

/// One period of the payroll report.
#[derive(Serialize)]
pub struct FiguresView {
    pub period: String,
    pub state: &'static str,
    pub version: u32,
    pub reopened: u32,
    pub employees: usize,
    pub total: i64,
    pub unpaid_leave: i64,
    pub overtime: i64,
    pub reimbursement: i64,
    pub cash_advance: i64,
    pub ewa: i64,
    pub open_exceptions: usize,
}

impl From<PeriodFigures> for FiguresView {
    fn from(figures: PeriodFigures) -> Self {
        Self {
            period: figures.cutoff.period,
            state: figures.cutoff.state.as_str(),
            version: figures.cutoff.version,
            reopened: figures.reopened,
            employees: figures.employees,
            total: figures.total,
            unpaid_leave: figures.unpaid_leave,
            overtime: figures.overtime,
            reimbursement: figures.reimbursement,
            cash_advance: figures.cash_advance,
            ewa: figures.ewa,
            open_exceptions: figures.open_exceptions,
        }
    }
}

#[derive(Serialize)]
pub struct AgingBucket {
    pub label: &'static str,
    pub count: usize,
    pub amount: i64,
}

pub fn aging_buckets(aging: &Aging) -> Vec<AgingBucket> {
    vec![
        AgingBucket {
            label: "Sampai 30 hari",
            count: aging.up_to_30.0,
            amount: aging.up_to_30.1,
        },
        AgingBucket {
            label: "31 sampai 60 hari",
            count: aging.up_to_60.0,
            amount: aging.up_to_60.1,
        },
        AgingBucket {
            label: "Lebih dari 60 hari",
            count: aging.older.0,
            amount: aging.older.1,
        },
    ]
}

/// One period of one person's own breakdown.
#[derive(Serialize)]
pub struct BreakdownView {
    pub period: String,
    pub from: String,
    pub to: String,
    pub state: &'static str,
    pub net: i64,
    /// The period carries BPJS, PPh 21 and THR, so that what the person reads is a payslip.
    pub payslip: bool,
    pub employee_name: String,
    pub employee_number: String,
    pub lines: Vec<LineView>,
}

impl From<&Breakdown> for BreakdownView {
    fn from(one: &Breakdown) -> Self {
        Self {
            employee_name: one
                .lines
                .first()
                .map(|line| line.employee_name.clone())
                .unwrap_or_default(),
            employee_number: one
                .lines
                .first()
                .map(|line| line.employee_number.clone())
                .unwrap_or_default(),
            payslip: is_statutory(&one.snapshot.rule_version),
            period: one.cutoff.period.clone(),
            from: one.cutoff.from.to_string(),
            to: one.cutoff.to.to_string(),
            state: one.cutoff.state.as_str(),
            net: one.net(),
            lines: one.lines.iter().map(LineView::from).collect(),
        }
    }
}

/// How the delivery of a hand-over stands. Taken by the receiver is not acknowledged by finance.
#[derive(Serialize)]
pub struct DeliveryState {
    pub status: &'static str,
    pub attempts: u32,
    pub resends: u32,
    pub last_status: Option<i32>,
    pub last_error: Option<String>,
    pub last_attempt_at: Option<String>,
    pub accepted_at: Option<String>,
}

impl From<&Delivery> for DeliveryState {
    fn from(delivery: &Delivery) -> Self {
        Self {
            status: match delivery.status {
                DeliveryStatus::Pending => "pending",
                DeliveryStatus::Accepted => "accepted",
                DeliveryStatus::Failed => "failed",
                DeliveryStatus::Cancelled => "cancelled",
                DeliveryStatus::Discarded => "discarded",
            },
            attempts: delivery.attempts,
            resends: delivery.resends,
            last_status: delivery.last_status,
            last_error: delivery.last_error.clone(),
            last_attempt_at: delivery.last_attempt_at.map(|at| at.to_string()),
            accepted_at: delivery.accepted_at.map(|at| at.to_string()),
        }
    }
}

#[derive(Serialize)]
pub struct OpenView {
    pub kind: &'static str,
    pub amount: i64,
    pub days: i64,
}

/// One period of the accounting reconciliation.
#[derive(Serialize)]
pub struct ReconciliationRowView {
    pub period: String,
    pub state: &'static str,
    pub version: u32,
    pub exported: bool,
    pub snapshot_total: Option<i64>,
    pub acknowledged_total: Option<i64>,
    pub acknowledged_ref: Option<String>,
    pub difference: Option<i64>,
    pub open: Vec<OpenView>,
    pub oldest_days: Option<i64>,
    pub delivery: Option<DeliveryState>,
}

impl From<&ReconciliationRow> for ReconciliationRowView {
    fn from(row: &ReconciliationRow) -> Self {
        Self {
            period: row.cutoff.period.clone(),
            state: row.cutoff.state.as_str(),
            version: row.cutoff.version,
            exported: row.exported,
            snapshot_total: row.snapshot_total,
            acknowledged_total: row.acknowledged_total,
            acknowledged_ref: row.acknowledged_ref.clone(),
            difference: row.difference,
            open: row
                .open
                .iter()
                .map(|one| OpenView {
                    kind: kind_name(one.kind),
                    amount: one.amount,
                    days: one.days,
                })
                .collect(),
            oldest_days: row.oldest_days(),
            delivery: row.delivery.as_ref().map(DeliveryState::from),
        }
    }
}

pub const fn kind_name(kind: ExceptionKind) -> &'static str {
    match kind {
        ExceptionKind::DeductionFailed => "deduction_failed",
        ExceptionKind::ExportMismatch => "export_mismatch",
        ExceptionKind::DeliveryFailed => "delivery_failed",
        ExceptionKind::EwaDeductionFailed => "ewa_deduction_failed",
    }
}

#[derive(Serialize)]
pub struct ReconciliationView {
    pub rows: Vec<ReconciliationRowView>,
    pub open_mismatches: usize,
    pub open_failed_deliveries: usize,
    pub open_difference: i64,
    pub unsent: Vec<UnsentView>,
    /// `missing`, `inactive` or `active`.
    pub endpoint: &'static str,
}

/// A hand-over that was never sent to the accounting system.
#[derive(Serialize)]
pub struct UnsentView {
    pub period: String,
    pub version: u32,
    pub total: i64,
}

impl From<&Reconciliation> for ReconciliationView {
    fn from(report: &Reconciliation) -> Self {
        Self {
            rows: report.rows.iter().map(ReconciliationRowView::from).collect(),
            open_mismatches: report.open_mismatches,
            open_failed_deliveries: report.open_failed_deliveries,
            open_difference: report.open_difference,
            unsent: report
                .unsent
                .iter()
                .map(|one| UnsentView {
                    period: one.period.clone(),
                    version: one.version,
                    total: one.total,
                })
                .collect(),
            endpoint: match report.endpoint {
                crate::domains::payroll::Endpoint::Missing => "missing",
                crate::domains::payroll::Endpoint::Inactive => "inactive",
                crate::domains::payroll::Endpoint::Active => "active",
            },
        }
    }
}

/// One person's year of PPh 21, without the numbers they are taxed by.
#[derive(Serialize)]
pub struct WithholdingRowView {
    pub number: String,
    pub name: String,
    pub status: Option<String>,
    pub has_tax_id: bool,
    /// The last period of their year is locked, so that the figures are final.
    pub settled: bool,
    pub gross: Option<i64>,
    pub position_cost: Option<i64>,
    pub pension: Option<i64>,
    pub net: Option<i64>,
    pub ptkp: Option<i64>,
    pub taxable: Option<i64>,
    pub owed: Option<i64>,
    pub withheld: Option<i64>,
}

impl From<&WithholdingRow> for WithholdingRowView {
    fn from(row: &WithholdingRow) -> Self {
        let slip = row.slip.as_ref();

        Self {
            number: row.employee_number.clone(),
            name: row.employee_name.clone(),
            status: row.taxpayer.status.clone(),
            has_tax_id: row.taxpayer.has_tax_id(),
            settled: slip.is_some(),
            gross: slip.map(|slip| slip.gross),
            position_cost: slip.map(|slip| slip.position_cost),
            pension: slip.map(|slip| slip.pension),
            net: slip.map(|slip| slip.net),
            ptkp: slip.map(|slip| slip.ptkp),
            taxable: slip.map(|slip| slip.taxable),
            owed: slip.map(|slip| slip.owed),
            withheld: slip.map(|slip| slip.withheld),
        }
    }
}

/// One row of the yearly file of withholding data, in the order of its columns, for a person whose
/// year is settled. Text that a spreadsheet would read as a formula is made harmless.
pub fn withholding_cells(year: i32, row: &WithholdingRow, app: &str) -> Option<Vec<String>> {
    use crate::domains::statutory::slip_note;
    use crate::shared::files::spreadsheet::safe_cell;

    let slip = row.slip.as_ref()?;
    let mut cells = vec![
        year.to_string(),
        safe_cell(&row.employee_number),
        safe_cell(&row.employee_name),
        safe_cell(&row.npwp),
        safe_cell(&row.nik),
        safe_cell(&slip.status),
    ];
    cells.extend(slip.figures().map(|figure| figure.to_string()));
    cells.push(slip_note(app));

    Some(cells)
}

/// The columns of the sheet DATA of the DJP template for the withholding slip of employees (BPA1,
/// the Excel-to-XML converter updated 7 November 2024), in its order; then the columns that are
/// only here, to tell the rows apart and what to check. The last four are not in the template and
/// are taken out before it is filled. `{app}` stands for the application's name: see [`bpa1_columns`].
pub const BPA1_COLUMNS: [&str; 31] = [
    "Pemberi Kerja Selanjutnya",
    "Masa Pajak Awal",
    "Masa Pajak Akhir",
    "Tahun Pajak",
    "WNI/WNA",
    "No. Paspor",
    "NPWP/NIK",
    "Status PTKP",
    "Posisi",
    "Kode Objek Pajak",
    "Status Bukti Potong",
    "Jumlah Bulan Bekerja",
    "Gaji/Pensiun/JHT/THT",
    "Opsi Gross Up",
    "Tunjangan PPh",
    "Tunjangan Lainnya, Uang Lembur",
    "Honorarium",
    "Asuransi yang Dibayar Pemberi Kerja",
    "Natura dan Kenikmatan",
    "Tantiem, Bonus, Gratifikasi, THR",
    "Iuran Pensiun atau Biaya THT/JHT",
    "Zakat/Sumbangan Keagamaan",
    "Nomor Bukti Potong Sebelumnya",
    "Fasilitas Pajak",
    "PPh Pasal 21",
    "ID TKU Pemotong",
    "Tanggal Pemotongan",
    "(Bukan kolom templat) Nomor karyawan",
    "(Bukan kolom templat) Nama",
    "(Bukan kolom templat) PPh 21 yang dipotong menurut {app}",
    "(Bukan kolom templat) Yang harus diperiksa",
];

/// The header of the file, with the application's name in the one column that names it.
pub fn bpa1_columns(app: &str) -> Vec<String> {
    BPA1_COLUMNS.map(|column| column.replace("{app}", app)).to_vec()
}

/// One row of the data for the BPA1 template, for a person whose year is settled. What the
/// application (`app`) cannot know is left empty and named in the last column. Text that a
/// spreadsheet would read as a formula is made harmless.
pub fn bpa1_cells(year: i32, row: &WithholdingRow, app: &str) -> Option<Vec<String>> {
    use crate::domains::statutory::slip_note;
    use crate::shared::files::spreadsheet::safe_cell;

    let slip = row.slip.as_ref()?;
    let filing = &row.filing;
    let (first, last) = (filing.first_month?, filing.last_month?);
    let mut checks: Vec<String> = Vec::new();
    let (state, months, start, end) = match filing.subject_months {
        Some(months) if months < 12 => {
            checks.push(format!(
                "Dihitung ulang setahun karena subjek pajak dalam negeri {months} bulan (PMK 168/2023 Lampiran I.2.6.c)."
            ));
            ("Annualized", months, first, last)
        }
        _ if first == 1 && last == 12 => ("FullYear", 0, 1, 12),
        _ => ("PartialYear", 0, first, last),
    };
    let id = if row.nik.is_empty() { &row.npwp } else { &row.nik };
    if id.is_empty() {
        checks.push("NPWP/NIK kosong: wajib valid di templat.".to_owned());
    }
    checks.push(format!("Zakat tidak dicatat di {app}: isi bila ada."));
    checks.push("Kode objek pajak 21-100-01 untuk pegawai tetap: ganti bila bukan.".to_owned());
    checks.push("No. paspor, ID TKU, tanggal pemotongan, dan nomor bukti potong sebelumnya diisi manusia.".to_owned());
    if filing.foreign_national {
        checks.push("WNA: isi nomor paspor.".to_owned());
    }
    if filing.gross_up {
        checks.push("Gross-up: tunjangan PPh tidak diisi karena templat menghitungnya sendiri.".to_owned());
    }
    if filing.natura > 0 {
        checks.push("Natura berisi manfaat pinjaman bunga rendah (nota dinas ND-14/PJ/PJ.02/2024).".to_owned());
    }
    if filing.unexplained() != 0 {
        checks.push(format!(
            "Rincian penghasilan berbeda {} dari bruto yang dipakai menghitung pajak.",
            filing.unexplained()
        ));
    }
    let money = |amount: i64| amount.to_string();
    let cells = vec![
        String::new(),
        start.to_string(),
        end.to_string(),
        year.to_string(),
        (if filing.foreign_national { "Foreign" } else { "Resident" }).to_owned(),
        String::new(),
        safe_cell(id),
        safe_cell(&slip.status),
        safe_cell(filing.position.as_deref().unwrap_or("")),
        "21-100-01".to_owned(),
        state.to_owned(),
        months.to_string(),
        money(filing.salary),
        (if filing.gross_up { "Yes" } else { "No" }).to_owned(),
        "0".to_owned(),
        money(filing.other),
        "0".to_owned(),
        money(filing.insurance),
        money(filing.natura),
        money(filing.bonus),
        money(filing.pension),
        String::new(),
        String::new(),
        "N/A".to_owned(),
        "0".to_owned(),
        String::new(),
        String::new(),
        safe_cell(&row.employee_number),
        safe_cell(&row.employee_name),
        money(filing.withheld),
        safe_cell(&format!("{} {}", slip_note(app), checks.join(" "))),
    ];

    Some(cells)
}
