//! The rules on requisitions: what may follow what, and what may be asked for.

use std::collections::HashSet;
use std::io::Cursor;

use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};
use zip::ZipArchive;

use super::{
    ApplicationStatus, CandidateDetails, CandidateRefusal, CandidateStatus, ConsentTerm, Criterion, Details,
    HiringReason, Identity, Match, OfferRefusal, OfferStatus, OfferTerms, PipelineRefusal, RequisitionRefusal,
    RequisitionStatus, Score, Scorecard, StageKind, Viewer,
};

/// What one requisition may ask for at most.
pub const MAX_HEADCOUNT: u32 = 1_000;
/// Gross rupiah a month.
pub const MAX_SALARY: i64 = 10_000_000_000;

/// Something done to a requisition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Submit,
    Approve,
    Reject,
    Open,
    Hold,
    Resume,
    /// The last of the people it asked for was hired.
    Fill,
    Close,
    Cancel,
}

impl Action {
    pub const ALL: [Self; 9] = [
        Self::Submit,
        Self::Approve,
        Self::Reject,
        Self::Open,
        Self::Hold,
        Self::Resume,
        Self::Fill,
        Self::Close,
        Self::Cancel,
    ];
}

/// The status `action` leads to, from `from`. Anything not listed is refused.
pub fn next_status(from: RequisitionStatus, action: Action) -> Result<RequisitionStatus, RequisitionRefusal> {
    use RequisitionStatus as Status;

    match (from, action) {
        (Status::Draft, Action::Submit) => Ok(Status::Pending),
        (Status::Pending, Action::Approve) => Ok(Status::Approved),
        (Status::Pending, Action::Reject) => Ok(Status::Rejected),
        (Status::Approved, Action::Open) | (Status::OnHold, Action::Resume) => Ok(Status::Open),
        (Status::Open, Action::Hold) => Ok(Status::OnHold),
        (Status::Open, Action::Fill) => Ok(Status::Filled),
        (Status::Open | Status::OnHold, Action::Close) => Ok(Status::Closed),
        (Status::Draft | Status::Pending, Action::Cancel) => Ok(Status::Cancelled),
        _ => Err(RequisitionRefusal::BadStatus),
    }
}

pub fn validate_range(min: i64, max: i64) -> Result<(), RequisitionRefusal> {
    if min < 1 || max < min || max > MAX_SALARY {
        return Err(RequisitionRefusal::BadRange);
    }

    Ok(())
}

/// A headcount may not be nothing, too many, or fewer than were already hired.
pub fn can_change_headcount(new: u32, hired: u32) -> Result<(), RequisitionRefusal> {
    if !(1..=MAX_HEADCOUNT).contains(&new) {
        return Err(RequisitionRefusal::BadHeadcount);
    }
    if new < hired {
        return Err(RequisitionRefusal::BelowHired);
    }

    Ok(())
}

/// `REQ-2026-0007`.
pub fn numbered(year: i32, sequence: u32) -> String {
    format!("REQ-{year}-{sequence:04}")
}

/// Everything asked for is within reason, and the target is not already past.
pub fn validate(details: &Details, today: Date) -> Result<(), RequisitionRefusal> {
    let long = |text: &str, most: usize| text.chars().count() > most;
    if details.title.trim().is_empty() || long(&details.title, 150) {
        return Err(RequisitionRefusal::BadTitle);
    }
    if details.position_title.trim().is_empty() || long(&details.position_title, 150) {
        return Err(RequisitionRefusal::BadPosition);
    }
    can_change_headcount(details.headcount, 0)?;
    validate_range(details.salary_min, details.salary_max)?;
    let unexplained = details.reason == HiringReason::Other && details.reason_note.trim().is_empty();
    if unexplained || long(&details.reason_note, 1000) {
        return Err(RequisitionRefusal::BadReason);
    }
    if details.target_date < today {
        return Err(RequisitionRefusal::BadDate);
    }

    Ok(())
}

/// How long a consent holds, unless it is obtained again.
pub const CONSENT_MONTHS: i32 = 12;

/// Which wording a consent recorded now is for. Change it whenever `CONSENT_TEXT` changes.
pub const CONSENT_VERSION: &str = "kandidat-v1";
pub const CONSENT_TEXT: &str = "Saya menyetujui perusahaan menyimpan dan memakai data pribadi saya (identitas, \
    kontak, riwayat hidup, dan hasil seleksi) untuk proses rekrutmen, paling lama 12 bulan sejak persetujuan ini, \
    dan saya dapat menarik persetujuan ini dengan menghubungi bagian HR.";

/// What an uploaded file is, by what is in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileType {
    Pdf,
    Docx,
    Png,
    Jpeg,
}

impl FileType {
    pub const fn mime(self) -> &'static str {
        match self {
            Self::Pdf => "application/pdf",
            Self::Docx => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Docx => "docx",
            Self::Png => "png",
            Self::Jpeg => "jpg",
        }
    }
}

/// Lowercase and without spaces, when it has one `@` and a domain with a dot in it.
pub fn normalize_email(raw: &str) -> Option<String> {
    let email: String = raw
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_lowercase();
    let (local, domain) = email.split_once('@')?;
    let labelled = domain.contains('.') && domain.split('.').all(|label| !label.is_empty());
    let sound = !local.is_empty() && !domain.contains('@') && labelled && email.chars().count() <= 254;

    (sound && !email.chars().any(char::is_control)).then_some(email)
}

/// The number as its country code and digits: `0812…`, `+62 812-…` and `62812…` all become
/// `62812…`. A number without a `+` is read as an Indonesian one.
pub fn normalize_phone(raw: &str) -> Option<String> {
    let bare: String = raw
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '-' | '.' | '(' | ')'))
        .collect();
    let (abroad, digits) = match bare.strip_prefix('+').or_else(|| bare.strip_prefix("00")) {
        Some(digits) => (true, digits),
        None => (false, bare.as_str()),
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let mut number = match digits.strip_prefix('0') {
        Some(local) if !abroad => format!("62{local}"),
        // A spreadsheet that took a mobile number for a number drops its zero.
        _ if !abroad && digits.starts_with('8') => format!("62{digits}"),
        _ => digits.to_owned(),
    };
    if let Some(local) = number.strip_prefix("620") {
        number = format!("62{local}");
    }

    (9..=15).contains(&number.len()).then_some(number)
}

fn folded(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Whether two records are of one person, by the strongest thing they share. A contact neither of
/// them has is not shared.
pub fn duplicate_of(new: &Identity, existing: &Identity) -> Option<Match> {
    let same = |a: &Option<String>, b: &Option<String>| a.is_some() && a == b;
    if same(&new.email, &existing.email) {
        return Some(Match::Email);
    }
    if same(&new.phone, &existing.phone) {
        return Some(Match::Phone);
    }
    let born = new.birth_date.is_some() && new.birth_date == existing.birth_date;

    (born && folded(&new.name) == folded(&existing.name)).then_some(Match::NameAndBirth)
}

/// The last day a consent obtained on `obtained_on` holds.
pub fn consent_expiry(obtained_on: Date) -> Date {
    obtained_on.checked_add(CONSENT_MONTHS.months()).unwrap_or(obtained_on)
}

pub fn consent_covers(consent: &ConsentTerm, today: Date) -> bool {
    (consent.obtained_on..=consent.expires_on).contains(&today)
}

/// A DOCX is a zip that holds a Word document and no macros. Only its list of parts is read.
fn is_docx(bytes: &[u8]) -> bool {
    let Ok(archive) = ZipArchive::new(Cursor::new(bytes)) else {
        return false;
    };
    let Ok(names) = archive.file_names().collect::<Result<Vec<_>, _>>() else {
        return false;
    };
    let holds = |wanted: &str| names.iter().any(|name| name == wanted);

    holds("[Content_Types].xml")
        && holds("word/document.xml")
        && !names
            .iter()
            .any(|name| name.to_ascii_lowercase().ends_with("vbaproject.bin"))
}

/// What a file is, by how it begins and, for a zip, what is in it. Its name is not asked.
pub fn file_type(bytes: &[u8]) -> Option<FileType> {
    if bytes.starts_with(b"%PDF-") {
        Some(FileType::Pdf)
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(FileType::Png)
    } else if bytes.starts_with(b"\xFF\xD8\xFF") {
        Some(FileType::Jpeg)
    } else if bytes.starts_with(b"PK\x03\x04") && is_docx(bytes) {
        Some(FileType::Docx)
    } else {
        None
    }
}

/// A name to offer a file back under: the uploaded one without its folders, without anything a
/// header or a file system would read as more than a name, and with the extension of what it is.
pub fn download_name(uploaded: &str, kind: FileType, fallback: &str) -> String {
    let last = uploaded.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '"' | '\'' | ';' | ':' | '*' | '?' | '<' | '>' | '|' | '%'))
        .collect();
    let stem = clean.rsplit_once('.').map_or(clean.as_str(), |(stem, _)| stem);
    let stem: String = stem.trim().trim_start_matches('.').chars().take(100).collect();
    let stem = if stem.is_empty() { fallback } else { &stem };

    format!("{stem}.{}", kind.extension())
}

/// What is kept of what a form says: the name with its spaces in order, the contacts in their one
/// form, and at least one way of reaching the person.
pub fn prepare(details: CandidateDetails, today: Date) -> Result<CandidateDetails, CandidateRefusal> {
    let full_name = details.full_name.split_whitespace().collect::<Vec<_>>().join(" ");
    // A spreadsheet would run a name that starts like this.
    let runs = full_name.starts_with(['=', '+', '-', '@']);
    if full_name.is_empty() || full_name.chars().count() > 150 || runs || full_name.chars().any(char::is_control) {
        return Err(CandidateRefusal::BadName);
    }
    let filled = |text: Option<String>| text.filter(|text| !text.trim().is_empty());
    let email = match filled(details.email) {
        Some(raw) => Some(normalize_email(&raw).ok_or(CandidateRefusal::BadEmail)?),
        None => None,
    };
    let phone = match filled(details.phone) {
        Some(raw) => Some(normalize_phone(&raw).ok_or(CandidateRefusal::BadPhone)?),
        None => None,
    };
    if email.is_none() && phone.is_none() {
        return Err(CandidateRefusal::NoContact);
    }
    if details
        .birth_date
        .is_some_and(|born| born >= today || born.year() < 1900)
    {
        return Err(CandidateRefusal::BadBirthDate);
    }
    let source_note = details.source_note.replace('\0', "").trim().to_owned();
    if source_note.chars().count() > 300 {
        return Err(CandidateRefusal::BadSourceNote);
    }

    Ok(CandidateDetails {
        full_name,
        email,
        phone,
        birth_date: details.birth_date,
        source: details.source,
        source_note,
    })
}

/// The stages a requisition starts with when it is opened. Each requisition keeps its own copy, so
/// that renaming one changes no other.
pub const DEFAULT_STAGES: [(&str, StageKind); 8] = [
    ("Applied", StageKind::Active),
    ("Screening", StageKind::Active),
    ("HR Interview", StageKind::Active),
    ("User Interview", StageKind::Active),
    ("Technical Test", StageKind::Active),
    ("Offering", StageKind::Active),
    ("Hired", StageKind::Hired),
    ("Rejected", StageKind::Rejected),
];
/// The most stages one requisition keeps, hired and rejected among them.
pub const MAX_STAGES: usize = 20;
pub const MAX_CRITERIA: usize = 10;
pub const MAX_INTERVIEWERS: usize = 10;

/// Something done in the pipeline of a requisition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// Taking a candidate in, moving them on, or arranging an interview.
    Forward,
    /// Rejecting a candidate or recording that they withdrew.
    End,
    /// Renaming, adding, ordering or removing stages.
    Stages,
}

/// Whether a requisition at `status` lets `change` happen. A held one takes no candidates and moves
/// none; a filled or closed one only lets what is left be closed out.
pub fn may_change(status: RequisitionStatus, change: Change) -> Result<(), PipelineRefusal> {
    use RequisitionStatus as Status;

    let allowed = match change {
        Change::Forward => status == Status::Open,
        Change::End => matches!(status, Status::Open | Status::Filled | Status::Closed),
        Change::Stages => matches!(status, Status::Open | Status::OnHold),
    };

    allowed.then_some(()).ok_or(PipelineRefusal::NotOpen)
}

/// What a candidate's applications make of them: still in the running while any is, and otherwise
/// whatever the latest one ended as. `None` when they never applied.
pub fn standing(applications: &[(ApplicationStatus, Timestamp)]) -> Option<CandidateStatus> {
    if applications.iter().any(|(status, _)| status.runs()) {
        return Some(CandidateStatus::Active);
    }
    let (latest, _) = applications.iter().max_by_key(|(_, at)| *at)?;

    Some(match latest {
        ApplicationStatus::Withdrawn => CandidateStatus::Withdrawn,
        _ => CandidateStatus::Rejected,
    })
}

/// Of two applications for one requisition, each as its status and how far along its stage is,
/// whether the second says more of where the person stands than the first.
pub fn takes_over(first: (ApplicationStatus, u32), second: (ApplicationStatus, u32)) -> bool {
    let rank = |status: ApplicationStatus| match status {
        ApplicationStatus::Hired => 2,
        ApplicationStatus::Active => 1,
        ApplicationStatus::Rejected | ApplicationStatus::Withdrawn => 0,
    };

    (rank(second.0), second.1) > (rank(first.0), first.1)
}

fn spaced(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A stage's name with its spaces in order.
pub fn stage_name(raw: &str) -> Result<String, PipelineRefusal> {
    let name = spaced(raw);
    if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
        return Err(PipelineRefusal::BadStageName);
    }

    Ok(name)
}

/// `09:00` or `9.00` as hours and minutes.
pub fn clock(raw: &str) -> Option<(i8, i8)> {
    let (hours, minutes) = raw.trim().split_once([':', '.'])?;
    let digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    if !digits(hours) || !digits(minutes) || hours.len() > 2 || minutes.len() != 2 {
        return None;
    }
    let (hours, minutes) = (hours.parse().ok()?, minutes.parse().ok()?);

    (hours < 24 && minutes < 60).then_some((hours, minutes))
}

/// The criteria of an interview: between one and ten, each named once, weighing 1 to 100.
pub fn criteria(asked: Vec<Criterion>) -> Result<Vec<Criterion>, PipelineRefusal> {
    let mut seen = HashSet::new();
    let kept: Vec<Criterion> = asked
        .into_iter()
        .map(|one| Criterion {
            name: spaced(&one.name),
            weight: one.weight,
        })
        .collect();
    let sound = kept.iter().all(|one| {
        !one.name.is_empty()
            && one.name.chars().count() <= 100
            && (1..=100).contains(&one.weight)
            && seen.insert(one.name.to_lowercase())
    });
    if !sound || kept.is_empty() || kept.len() > MAX_CRITERIA {
        return Err(PipelineRefusal::BadCriteria);
    }

    Ok(kept)
}

/// The criteria with what was given to each, in their order.
pub fn scored(asked: &[Criterion], given: &[u8]) -> Result<Vec<Score>, PipelineRefusal> {
    if asked.len() != given.len() || given.iter().any(|score| !(1..=5).contains(score)) {
        return Err(PipelineRefusal::BadScore);
    }

    Ok(asked
        .iter()
        .zip(given)
        .map(|(criterion, &score)| Score {
            name: criterion.name.clone(),
            weight: criterion.weight,
            score,
        })
        .collect())
}

/// The weighted average of the scores out of 100, rounded to the nearest whole number.
pub fn weighted_score(scores: &[Score]) -> u32 {
    let most: u32 = scores.iter().map(|one| one.weight * 5).sum();
    if most == 0 {
        return 0;
    }
    let given: u32 = scores.iter().map(|one| one.weight * u32::from(one.score)).sum();

    (given * 200 + most) / (most * 2)
}

/// The scorecards of one application that `viewer` may see. Whoever interviews sees only their own
/// until they handed in one for every interview they are on, so that no one's judgement follows
/// another's. That holds for a recruiter who interviews too.
pub fn visible_scores(viewer: &Viewer, scorecards: Vec<Scorecard>) -> Vec<Scorecard> {
    let own = |card: &Scorecard| Some(card.evaluator_employee_id) == viewer.employee_id;
    if viewer.interviews.is_empty() {
        return if viewer.recruits { scorecards } else { Vec::new() };
    }
    let handed_in = viewer.interviews.iter().all(|interview| {
        scorecards
            .iter()
            .any(|card| card.interview_id == *interview && own(card))
    });

    scorecards.into_iter().filter(|card| handed_in || own(card)).collect()
}

/// Something done to an offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfferAction {
    Submit,
    Approve,
    Reject,
    Send,
    Accept,
    Decline,
    /// Recorded as never answered.
    GiveUp,
    Expire,
    Withdraw,
}

impl OfferAction {
    pub const ALL: [Self; 9] = [
        Self::Submit,
        Self::Approve,
        Self::Reject,
        Self::Send,
        Self::Accept,
        Self::Decline,
        Self::GiveUp,
        Self::Expire,
        Self::Withdraw,
    ];
}

/// How long before its last day the sender of an offer is reminded.
pub const REMIND_DAYS: i64 = 2;

/// The status `action` leads to, from `from`. Anything not listed is refused.
pub fn next_offer_status(from: OfferStatus, action: OfferAction) -> Result<OfferStatus, OfferRefusal> {
    use OfferStatus as Status;

    match (from, action) {
        (Status::Draft, OfferAction::Submit) => Ok(Status::PendingApproval),
        (Status::Draft | Status::Approved, OfferAction::Send) => Ok(Status::Sent),
        (Status::PendingApproval, OfferAction::Approve) => Ok(Status::Approved),
        (Status::PendingApproval, OfferAction::Reject) => Ok(Status::Draft),
        (Status::Sent, OfferAction::Accept) => Ok(Status::Accepted),
        (Status::Sent, OfferAction::Decline) => Ok(Status::Declined),
        (Status::Sent, OfferAction::GiveUp) => Ok(Status::NoResponse),
        (Status::Sent, OfferAction::Expire) => Ok(Status::Expired),
        (from, OfferAction::Withdraw) if from.live() => Ok(Status::Withdrawn),
        _ => Err(OfferRefusal::BadStatus),
    }
}

/// Whether pay above what the requisition agreed to makes a second approval necessary.
pub fn needs_approval(salary: i64, maximum: i64) -> bool {
    salary > maximum
}

pub fn validate_offer(terms: &OfferTerms, today: Date) -> Result<(), OfferRefusal> {
    let title = terms.job_title.trim();
    if title.is_empty() || title.chars().count() > 150 || title.chars().any(char::is_control) {
        return Err(OfferRefusal::BadTitle);
    }
    if !(1..=MAX_SALARY).contains(&terms.salary) {
        return Err(OfferRefusal::BadSalary);
    }
    if terms.start_date < today {
        return Err(OfferRefusal::BadStart);
    }
    if terms.expires_on < today {
        return Err(OfferRefusal::BadExpiry);
    }

    Ok(())
}

/// An offer holds through its last day.
pub fn offer_lapsed(expires_on: Date, today: Date) -> bool {
    today > expires_on
}

pub fn reminder_due(expires_on: Date, today: Date) -> bool {
    !offer_lapsed(expires_on, today)
        && today
            .checked_add(REMIND_DAYS.days())
            .is_ok_and(|ahead| expires_on <= ahead)
}

/// Whether, of two live offers of one application, the first stays. Each is its status and a number
/// that is larger the newer it is.
pub fn stays_on_merge(mine: (OfferStatus, u64), other: (OfferStatus, u64)) -> bool {
    let further = |status: OfferStatus| match status {
        OfferStatus::Accepted => 4,
        OfferStatus::Sent => 3,
        OfferStatus::Approved => 2,
        OfferStatus::PendingApproval => 1,
        _ => 0,
    };

    (further(mine.0), mine.1) > (further(other.0), other.1)
}
