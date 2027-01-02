//! What BPJS, THR and PPh 21 come to for everyone in a period, with what stands in the way. Payroll
//! asks it while previewing and while checking a period; it writes nothing.

use std::collections::HashMap;

use laravel::time::civil::Date;

use crate::domains::statutory::application::ports::{Ports, Taxpayers};
use crate::domains::statutory::domain::repositories::StatutoryRepository;
use crate::domains::statutory::domain::{Blocked, Kept, Month, Note, Outcome, Profile, RateSet, Worker, assess};
use crate::shared::tenancy::TenantScope;

/// The people of a period, as payroll knows them.
#[derive(Debug)]
pub struct Request {
    /// `YYYY-MM`.
    pub month: String,
    /// The last day of the period.
    pub to: Date,
    pub workers: Vec<Worker>,
    pub names: HashMap<u64, String>,
}

#[derive(Debug, Default)]
pub struct Assessment {
    pub outcomes: HashMap<u64, Outcome>,
    /// What keeps the period from being locked.
    pub blockers: Vec<String>,
    pub warnings: Vec<String>,
}

fn listed(mut names: Vec<String>) -> String {
    names.sort();
    names.dedup();
    let more = names.len().saturating_sub(8);
    names.truncate(8);
    let mut text = names.join(", ");
    if more > 0 {
        text.push_str(&format!(" dan {more} lainnya"));
    }

    text
}

pub fn month_of(text: &str, to: Date) -> Option<Month> {
    let (year, number) = text.split_once('-')?;

    Some(Month {
        year: year.parse().ok()?,
        number: number.parse().ok()?,
        to,
    })
}

/// Whether the tenant's payroll figures these at all.
pub async fn enabled(ports: &impl Ports, scope: TenantScope) -> laravel::Result<bool> {
    Ok(ports.statutes().settings(scope).await?.enabled)
}

pub async fn assess_period(ports: &impl Ports, scope: TenantScope, request: &Request) -> laravel::Result<Assessment> {
    let Some(month) = month_of(&request.month, request.to) else {
        return Ok(Assessment::default());
    };
    let settings = ports.statutes().settings(scope).await?;
    let rates = RateSet::on(&ports.statutes().rates(scope).await?, request.to);
    let taxpayers = ports.taxpayers().all(scope).await?;
    let events = ports.statutes().events_in(scope, &request.month).await?;
    let mut left_out: HashMap<u64, Vec<_>> = HashMap::new();
    for exclusion in ports.statutes().exclusions(scope).await? {
        left_out.entry(exclusion.employee_id).or_default().push(exclusion.kind);
    }
    let profiles: HashMap<u64, Profile> = ports
        .statutes()
        .profiles(scope)
        .await?
        .into_iter()
        .map(|profile| (profile.employee_id, profile))
        .collect();
    let name = |id: u64| request.names.get(&id).cloned().unwrap_or_else(|| format!("#{id}"));

    let mut assessment = Assessment::default();
    let (mut no_status, mut no_id, mut no_joined, mut negative) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut missing = Vec::new();
    let mut unverified = Vec::new();
    let mut blocked: HashMap<Blocked, Vec<String>> = HashMap::new();
    let mut noted: HashMap<Note, Vec<String>> = HashMap::new();
    for worker in &request.workers {
        let taxpayer = taxpayers.get(&worker.employee_id).cloned().unwrap_or_default();
        let profile = profiles.get(&worker.employee_id).copied().unwrap_or_default();
        let kept = Kept {
            status: taxpayer.status.clone(),
            left_out: left_out
                .remove(&worker.employee_id)
                .unwrap_or_default()
                .into_iter()
                .collect(),
            tax_borne: profile.tax_borne,
            gross_up: profile.gross_up,
            residency: profile.residency,
            domestic_from: profile.domestic_from,
            domestic_until: profile.domestic_until,
            no_tax_id: !taxpayer.has_tax_id(),
        };
        let outcome = assess(&rates, settings.risk_class, month, &events, worker, &kept);
        if kept.status.is_none() && !outcome.notes.contains(&Note::ForeignTax) {
            no_status.push(name(worker.employee_id));
        }
        if !taxpayer.has_tax_id()
            && !outcome.notes.contains(&Note::Surcharged)
            && !outcome.notes.contains(&Note::ForeignTax)
        {
            no_id.push(name(worker.employee_id));
        }
        for reason in &outcome.blocked {
            blocked.entry(*reason).or_default().push(name(worker.employee_id));
        }
        for note in &outcome.notes {
            noted.entry(*note).or_default().push(name(worker.employee_id));
        }
        if worker.joined_on.is_none() && !events.is_empty() {
            no_joined.push(name(worker.employee_id));
        }
        missing.extend(outcome.missing.iter().map(ToString::to_string));
        let references = outcome
            .contributions
            .iter()
            .flat_map(|one| one.rates.iter())
            .chain(outcome.tax.iter().flat_map(|tax| tax.rates.iter()))
            .chain(outcome.tax.iter().filter_map(|tax| tax.surcharge_rate.as_ref()))
            .chain(outcome.loan_benefit.iter().map(|one| &one.rate));
        for reference in references.filter(|reference| reference["verified"] == false) {
            unverified.push(format!(
                "{} ({})",
                reference["kind"].as_str().unwrap_or(""),
                reference["code"].as_str().unwrap_or("")
            ));
        }
        if outcome.missing.is_empty() && worker.cash + outcome.effect() < 0 {
            negative.push(name(worker.employee_id));
        }
        assessment.outcomes.insert(worker.employee_id, outcome);
    }

    if !no_status.is_empty() {
        assessment.blockers.push(format!(
            "Status PTKP belum diisi, jadi PPh 21 tidak bisa dihitung: {}.",
            listed(no_status)
        ));
    }
    if !missing.is_empty() {
        assessment.blockers.push(format!(
            "Tarif belum ada untuk periode ini: {}. Tambahkan di halaman Tarif dan iuran.",
            listed(missing)
        ));
    }
    if !negative.is_empty() {
        assessment.blockers.push(format!(
            "Upah bersih negatif setelah BPJS dan PPh 21: {}.",
            listed(negative)
        ));
    }
    for (reason, names) in blocked {
        let names = listed(names);
        assessment.blockers.push(match reason {
            Blocked::GrossUpWithoutTaxId => format!(
                "Gross-up tidak dihitung untuk yang belum punya NPWP maupun NIK, karena pajaknya ditambah 20% dan tidak ada aturan yang menggabungkan keduanya: {names}. Lengkapi NPWP atau NIK, atau matikan gross-up."
            ),
            Blocked::GrossUpUnsolved => format!(
                "Gross-up tidak menemukan tunjangan PPh yang pas (pajak melompat di batas tabel tarif bulanan): {names}. Matikan gross-up atau isi tunjangan secara manual."
            ),
            Blocked::GrossUpForeign => format!(
                "Gross-up tidak didukung untuk PPh Pasal 26: {names}. Matikan gross-up untuk karyawan itu."
            ),
        });
    }
    let mut noted: Vec<(Note, Vec<String>)> = noted.into_iter().collect();
    noted.sort_by_key(|(note, _)| *note as u8);
    for (note, names) in noted {
        let names = listed(names);
        assessment.warnings.push(match note {
            Note::ForeignTax => format!(
                "Dikenai PPh Pasal 26 final 20% atas penghasilan bruto, bukan PPh 21 (PMK 168/2023 Pasal 14 ayat 1): {names}. Tarif P3B (perjanjian penghindaran pajak berganda) tidak dihitung; periksa dengan konsultan pajak."
            ),
            Note::CreditNotFigured => format!(
                "Menjadi subjek pajak dalam negeri di tengah tahun: PPh Pasal 26 yang sudah dipotong sebelumnya dapat dikreditkan (PMK 168/2023 Pasal 14 ayat 3), tetapi {} tidak menghitung kreditnya: {names}.",
                laravel::config().app.name
            ),
            Note::BorneNotIncome => format!(
                "Pajak ditanggung perusahaan tanpa gross-up: PMK 168/2023 menganggap pajak yang ditanggung pemberi kerja sebagai penghasilan (kenikmatan), tetapi di sini tidak ditambahkan ke penghasilan bruto: {names}. Aktifkan gross-up agar sesuai, atau konsultasikan ke konsultan pajak."
            ),
            Note::GrossUpSettling => format!(
                "Gross-up pada bulan yang menutup tahun pajak dihitung dengan cara yang sama (tunjangan sama dengan pajak), tetapi peraturan tidak memberi contoh untuk bulan terakhir: {names}. Periksa hasilnya."
            ),
            Note::Surcharged => format!(
                "Belum punya NPWP maupun NIK, PPh 21 ditambah 20% (UU PPh Pasal 21 ayat 5a; tidak berlaku jika NIK valid dan terintegrasi dengan sistem DJP, PENG-6/PJ.09/2024): {names}. Penerapannya pada tarif efektif bulanan belum diatur rinci oleh DJP; periksa."
            ),
            Note::LoanBenefit => format!(
                "Pinjaman berbunga di bawah biaya dana perusahaan: selisihnya dipajaki sebagai penghasilan (nota dinas DJP ND-14/PJ/PJ.02/2024, bukan peraturan): {names}. Periksa dengan konsultan pajak."
            ),
        });
    }
    if !no_id.is_empty() {
        assessment.warnings.push(format!(
            "Belum punya NPWP maupun NIK, tetapi tarif tambahan 20% tidak dihitung karena barisnya tidak ada atau dimatikan di halaman Tarif dan iuran: {}.",
            listed(no_id)
        ));
    }
    if !no_joined.is_empty() {
        assessment.warnings.push(format!(
            "Tanpa tanggal masuk, THR tidak bisa dihitung: {}.",
            listed(no_joined)
        ));
    }
    if !unverified.is_empty() {
        assessment.warnings.push(format!(
            "Tarif yang belum diverifikasi dipakai: {}. Periksa sebelum periode dikunci.",
            listed(unverified)
        ));
    }

    Ok(assessment)
}
