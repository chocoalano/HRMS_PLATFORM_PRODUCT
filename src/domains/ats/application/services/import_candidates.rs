//! Many candidates at once from a spreadsheet, with one consent for the whole file. The file is
//! first read back as what it would do; nothing is saved while a row is wrong, and a row that looks
//! like someone already known is left out rather than folded in.

use std::collections::HashMap;

use laravel::db;
use laravel::time::civil::Date;
use serde_json::json;

use super::manage_candidates::{first_duplicate, term};
use crate::domains::ats::application::ports::{Journal, Ports};
use crate::domains::ats::domain::repositories::CandidateRepository;
use crate::domains::ats::domain::{
    AuditAction, AuditEntry, CANDIDATE_CREATED, CONSENT_VERSION, CandidateDetails, CandidateRefusal, CandidateSource,
    ConsentMethod, ConsentTerm, Identity, Match, NewCandidate, NewConsent, duplicate_of, prepare,
};
use crate::shared::auth::User;
use crate::shared::files::spreadsheet::{MAX_ROWS, SheetRow};
use crate::shared::tenancy::{self, Tenant, TenantScope};

/// The header of the file, in the order of the template.
pub const COLUMNS: [&str; 6] = ["full_name", "email", "phone", "birth_date", "source", "source_note"];

/// How many records one duplicate lookup asks about.
const LOOKUP_CHUNK: usize = 500;

/// The consent that stands for every person in the file.
#[derive(Clone, Copy, Debug)]
pub struct FileConsent {
    pub method: ConsentMethod,
    pub obtained_on: Date,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    New,
    Duplicate,
    Error,
}

/// What one row would do. Row 0 is the file as a whole.
#[derive(Clone)]
pub struct RowReport {
    pub row: usize,
    pub name: String,
    pub outcome: Outcome,
    pub message: String,
    /// The record a duplicate looks like, when it is one already kept.
    pub existing_id: Option<u64>,
}

pub struct Report {
    pub new: usize,
    pub duplicate: usize,
    pub error: usize,
    pub rows: Vec<RowReport>,
}

impl Report {
    fn of(rows: Vec<RowReport>) -> Self {
        let count = |wanted| rows.iter().filter(|row| row.outcome == wanted).count();

        Self {
            new: count(Outcome::New),
            duplicate: count(Outcome::Duplicate),
            error: count(Outcome::Error),
            rows,
        }
    }

    fn unreadable(message: impl Into<String>) -> Self {
        Self::of(vec![wrong(0, String::new(), message)])
    }
}

fn wrong(row: usize, name: String, message: impl Into<String>) -> RowReport {
    RowReport {
        row,
        name,
        outcome: Outcome::Error,
        message: message.into(),
        existing_id: None,
    }
}

fn alike(found: Match) -> &'static str {
    match found {
        Match::Email => "Email sama",
        Match::Phone => "Telepon sama",
        Match::NameAndBirth => "Nama dan tanggal lahir sama",
    }
}

fn problem(refusal: CandidateRefusal) -> &'static str {
    match refusal {
        CandidateRefusal::BadName => "Nama wajib diisi, paling banyak 150 karakter, tidak diawali =, +, -, atau @.",
        CandidateRefusal::BadEmail => "Email tidak valid.",
        CandidateRefusal::BadPhone => "Nomor telepon 9 sampai 15 angka.",
        CandidateRefusal::NoContact => "Isi email atau nomor telepon.",
        CandidateRefusal::BadBirthDate => "Tanggal lahir harus sebelum hari ini.",
        CandidateRefusal::BadSourceNote => "Catatan sumber paling banyak 300 karakter.",
        _ => "Baris ini tidak bisa diimpor.",
    }
}

/// Where each of `COLUMNS` is, found by name in the header in any order or case.
fn positions(header: &SheetRow) -> Result<[Option<usize>; 6], String> {
    let names: Vec<String> = header.cells.iter().map(|name| name.trim().to_lowercase()).collect();
    let found = COLUMNS.map(|column| names.iter().position(|name| name == column));
    let [name, email, phone, ..] = found;
    if name.is_none() {
        return Err("Kolom full_name tidak ada di baris judul.".to_owned());
    }
    if email.is_none() && phone.is_none() {
        return Err("Baris judul harus memuat kolom email atau phone.".to_owned());
    }

    Ok(found)
}

/// A row as a candidate, or what is wrong with it.
fn read(row: &SheetRow, positions: &[Option<usize>; 6], today: Date) -> Result<CandidateDetails, RowReport> {
    let cell = |column: usize| {
        positions[column]
            .and_then(|position| row.cells.get(position))
            .cloned()
            .unwrap_or_default()
    };
    let name = cell(0);
    let bad = |message: &str| wrong(row.number, name.chars().take(150).collect(), message);
    let filled = |text: String| (!text.is_empty()).then_some(text);
    let birth_date = match filled(cell(3)) {
        Some(text) => Some(
            text.parse::<Date>()
                .map_err(|_| bad("Tanggal lahir ditulis YYYY-MM-DD."))?,
        ),
        None => None,
    };
    let source = match filled(cell(4)) {
        Some(word) => CandidateSource::parse(&word.to_lowercase()).ok_or_else(|| {
            bad("Sumber diisi referral, job_board, agency, walk_in, career_event, internal, atau other.")
        })?,
        None => CandidateSource::Other,
    };
    let details = CandidateDetails {
        full_name: name.clone(),
        email: filled(cell(1)),
        phone: filled(cell(2)),
        birth_date,
        source,
        source_note: cell(5),
    };

    prepare(details, today).map_err(|refusal| bad(problem(refusal)))
}

/// Every row judged, with those that may be saved.
async fn judge(
    ports: &impl Ports,
    scope: TenantScope,
    rows: &[SheetRow],
) -> laravel::Result<(Report, Vec<CandidateDetails>)> {
    let Some((header, rows)) = rows.split_first() else {
        return Ok((Report::unreadable("Berkas kosong."), Vec::new()));
    };
    let positions = match positions(header) {
        Ok(positions) => positions,
        Err(message) => return Ok((Report::unreadable(message), Vec::new())),
    };
    if rows.is_empty() {
        return Ok((Report::unreadable("Berkas tidak berisi baris data."), Vec::new()));
    }
    if rows.len() > MAX_ROWS {
        let message = format!("Paling banyak {MAX_ROWS} baris dapat diimpor sekaligus.");
        return Ok((Report::unreadable(message), Vec::new()));
    }

    let today = tenancy::today();
    let read: Vec<(usize, Result<CandidateDetails, RowReport>)> = rows
        .iter()
        .map(|row| (row.number, read(row, &positions, today)))
        .collect();
    let identities: Vec<Identity> = read
        .iter()
        .filter_map(|(_, row)| row.as_ref().ok())
        .map(CandidateDetails::identity)
        .collect();
    let mut known = Vec::new();
    for chunk in identities.chunks(LOOKUP_CHUNK) {
        known.extend(ports.candidates().sharing(scope, chunk).await?);
    }

    // What the file itself has said so far, to find a person listed twice.
    let mut emails: HashMap<String, usize> = HashMap::new();
    let mut phones: HashMap<String, usize> = HashMap::new();
    let mut births: HashMap<Date, Vec<(usize, Identity)>> = HashMap::new();
    let mut reports = Vec::new();
    let mut accepted = Vec::new();
    for (number, row) in read {
        let details = match row {
            Ok(details) => details,
            Err(report) => {
                reports.push(report);
                continue;
            }
        };
        let identity = details.identity();
        let in_file = identity
            .email
            .as_ref()
            .and_then(|email| emails.get(email))
            .map(|row| (*row, Match::Email))
            .or_else(|| {
                let row = identity.phone.as_ref().and_then(|phone| phones.get(phone))?;
                Some((*row, Match::Phone))
            })
            .or_else(|| {
                births
                    .get(&identity.birth_date?)?
                    .iter()
                    .find_map(|(row, earlier)| duplicate_of(&identity, earlier).map(|found| (*row, found)))
            });
        let report = |outcome, message: String, existing_id| RowReport {
            row: number,
            name: details.full_name.clone(),
            outcome,
            message,
            existing_id,
        };
        if let Some((id, found)) = first_duplicate(&identity, &known, None) {
            let message = format!("{} dengan kandidat yang sudah ada.", alike(found));
            reports.push(report(Outcome::Duplicate, message, Some(id)));
            continue;
        }
        if let Some((row, found)) = in_file {
            let message = format!("{} dengan baris {row}.", alike(found));
            reports.push(report(Outcome::Duplicate, message, None));
            continue;
        }
        if let Some(email) = &identity.email {
            emails.insert(email.clone(), number);
        }
        if let Some(phone) = &identity.phone {
            phones.insert(phone.clone(), number);
        }
        if let Some(born) = identity.birth_date {
            births.entry(born).or_default().push((number, identity));
        }
        reports.push(report(Outcome::New, String::new(), None));
        accepted.push(details);
    }

    Ok((Report::of(reports), accepted))
}

/// What the file would do, without doing it.
pub async fn preview(
    ports: &impl Ports,
    tenant: &Tenant,
    rows: &[SheetRow],
    consent: FileConsent,
) -> laravel::Result<Result<Report, CandidateRefusal>> {
    if let Err(refusal) = file_term(consent) {
        return Ok(Err(refusal));
    }
    let (report, _) = judge(ports, TenantScope::of(tenant), rows).await?;

    Ok(Ok(report))
}

/// A signed form is one paper per person, so it cannot stand for a whole file.
fn file_term(consent: FileConsent) -> Result<ConsentTerm, CandidateRefusal> {
    if consent.method == ConsentMethod::UploadedForm {
        return Err(CandidateRefusal::EvidenceRequired);
    }

    term(consent.obtained_on, tenancy::today())
}

/// Saves the new rows of a file with no wrong row. The report says what was done; with a wrong row,
/// nothing was. Running it again finds everyone already there.
pub async fn run(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    rows: &[SheetRow],
    consent: FileConsent,
) -> laravel::Result<Result<Report, CandidateRefusal>> {
    let term = match file_term(consent) {
        Ok(term) => term,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.candidates().lock(scope).await?;
        let (report, accepted) = judge(ports, scope, rows).await?;
        if report.error > 0 || accepted.is_empty() {
            return Ok(Ok(report));
        }
        let mut made = Vec::with_capacity(accepted.len());
        for details in accepted {
            let new = NewCandidate {
                details,
                client_key: None,
                created_by_sub: user.sub.clone(),
            };
            let candidate = ports.candidates().add(scope, new).await?;
            let new = NewConsent {
                text_version: CONSENT_VERSION.to_owned(),
                method: consent.method,
                term,
                evidence: None,
                recorded_by_sub: user.sub.clone(),
            };
            ports.candidates().add_consent(scope, candidate.id, new).await?;
            let subject = format!("ats_candidate:{}", candidate.id);
            let payload = json!({ "candidate_id": candidate.id });
            ports
                .journal()
                .publish(tenant, Some(user), CANDIDATE_CREATED, &subject, payload)
                .await?;
            made.push(candidate.id);
        }
        let entry = AuditEntry {
            action: AuditAction::CandidatesImported,
            subject: "ats_candidates".to_owned(),
            meta: json!({ "created": made.len(), "duplicates": report.duplicate, "candidate_ids": made }),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;

        Ok(Ok(report))
    })
    .await
}
