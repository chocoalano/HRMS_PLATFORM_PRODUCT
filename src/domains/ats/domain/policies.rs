//! The rules on requisitions: what may follow what, and what may be asked for.

use std::collections::HashSet;
use std::io::Cursor;

use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};
use zip::ZipArchive;

use super::{
    ApplicationStatus, CandidateDetails, CandidateRefusal, CandidateStatus, ConsentTerm, Criterion, Details,
    EmployeeContact, Held, HiringReason, Identity, MAX_RETENTION_MONTHS, Match, OfferRefusal, OfferStatus, OfferTerms,
    OnboardingRefusal, PipelineRefusal, Readiness, Removal, RequisitionRefusal, RequisitionStatus, RetentionMode,
    RetentionSettings, SameAs, Score, Scorecard, SourcingRefusal, StageKind, Task, TaskGroup, TaskKind, TaskNotice,
    TaskStatus, Template, TemplateItem, Viewer,
};

/// The most rupiah one line of cost may be.
pub const MAX_COST: i64 = 1_000_000_000_000;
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
pub const CONSENT_VERSION: &str = "kandidat-v2";
pub const CONSENT_TEXT: &str = "Saya menyetujui perusahaan menyimpan dan memakai data pribadi saya (identitas, \
    kontak, riwayat hidup, dan hasil seleksi) untuk proses rekrutmen selama proses berlangsung dan paling lama \
    12 bulan setelah proses berakhir, dan saya dapat menarik persetujuan ini dengan menghubungi bagian HR.";
/// The wording before, which promised no more than twelve months from the consent itself. Records
/// consented under it are held to that.
pub const TERM_BOUND_VERSION: &str = "kandidat-v1";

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

/// Whether a candidate picked for it may still be made an employee: it was agreed to and has not
/// been turned down or taken back. Whether a seat is left is judged apart.
pub const fn takes_hires(status: RequisitionStatus) -> bool {
    use RequisitionStatus as Status;

    matches!(status, Status::Open | Status::OnHold | Status::Filled | Status::Closed)
}

/// `accepted_elsewhere` counts those who accepted an offer and are not yet employees, other than the
/// one being hired.
pub fn seat_free(headcount: u32, hired: u32, accepted_elsewhere: u32) -> bool {
    hired.saturating_add(accepted_elsewhere) < headcount
}

/// Whether the first day of work is still ahead.
pub fn starts_later(start: Date, today: Date) -> bool {
    start > today
}

/// Which employee records are the person with this email, phone number or NIK, by id.
pub fn same_person(
    email: Option<&str>,
    phone: Option<&str>,
    nik_holders: &[u64],
    others: &[EmployeeContact],
) -> Vec<(u64, SameAs)> {
    let email = email.and_then(normalize_email);
    let phone = phone.and_then(normalize_phone);
    others
        .iter()
        .filter_map(|other| {
            let as_nik = nik_holders.contains(&other.id).then_some(SameAs::Nik);
            let as_email =
                (email.is_some() && other.email.as_deref().and_then(normalize_email) == email).then_some(SameAs::Email);
            let as_phone =
                (phone.is_some() && other.phone.as_deref().and_then(normalize_phone) == phone).then_some(SameAs::Phone);

            as_nik.or(as_email).or(as_phone).map(|matched| (other.id, matched))
        })
        .collect()
}

/// The longest a template and a task of it may be.
pub const MAX_TEMPLATE_ITEMS: usize = 50;
/// The earliest and latest a task may be due, in days from the first day of work.
pub const DUE_DAYS: std::ops::RangeInclusive<i32> = -90..=365;

fn named(text: &str, longest: usize) -> bool {
    let text = text.trim();

    !text.is_empty() && text.chars().count() <= longest && !text.chars().any(char::is_control)
}

/// Whether the dependencies, by place from 1, come back to where they started.
fn goes_round(items: &[TemplateItem]) -> bool {
    // Takes away, over and over, the tasks that wait for nothing still there. What is left waits
    // for itself.
    let mut left: Vec<usize> = (1..=items.len()).collect();
    loop {
        let ready: Vec<usize> = left
            .iter()
            .copied()
            .filter(|&place| {
                items[place - 1]
                    .depends_on
                    .iter()
                    .all(|&needed| !left.contains(&(needed as usize)))
            })
            .collect();
        if ready.is_empty() {
            return !left.is_empty();
        }
        left.retain(|place| !ready.contains(place));
    }
}

pub fn validate_template(name: &str, items: &[TemplateItem]) -> Result<(), OnboardingRefusal> {
    if !named(name, 120) {
        return Err(OnboardingRefusal::BadName);
    }
    if items.is_empty() || items.len() > MAX_TEMPLATE_ITEMS {
        return Err(OnboardingRefusal::BadItems);
    }
    for item in items {
        if !named(&item.title, 150) {
            return Err(OnboardingRefusal::BadTitle);
        }
        if !DUE_DAYS.contains(&item.due_days) {
            return Err(OnboardingRefusal::BadDue);
        }
        if item
            .depends_on
            .iter()
            .any(|&place| place == 0 || place as usize > items.len())
        {
            return Err(OnboardingRefusal::BadDependency);
        }
    }
    if goes_round(items) {
        return Err(OnboardingRefusal::Circular);
    }

    Ok(())
}

/// What a new employee starts with where the company has saved no template of its own.
pub fn default_template() -> Template {
    let item = |title: &str, group, kind, due_days, requires_evidence, depends_on: &[u32]| TemplateItem {
        title: title.to_owned(),
        group,
        kind,
        due_days,
        owner_employee_id: None,
        requires_evidence,
        depends_on: depends_on.to_vec(),
    };

    Template {
        id: None,
        department_id: None,
        name: "Templat bawaan".to_owned(),
        items: vec![
            item("Buat akun email kantor", TaskGroup::It, TaskKind::Email, -3, false, &[]),
            item("Siapkan laptop", TaskGroup::It, TaskKind::Laptop, -1, true, &[1]),
            item(
                "Siapkan kartu akses",
                TaskGroup::Ga,
                TaskKind::AccessCard,
                -1,
                false,
                &[],
            ),
            item(
                "Serahkan dokumen karyawan (KTP, KK, NPWP, rekening)",
                TaskGroup::Employee,
                TaskKind::Documents,
                0,
                true,
                &[],
            ),
            item(
                "Orientasi hari pertama",
                TaskGroup::Manager,
                TaskKind::Orientation,
                0,
                false,
                &[3],
            ),
            item(
                "Lengkapi data karyawan",
                TaskGroup::Hr,
                TaskKind::Profile,
                7,
                false,
                &[4],
            ),
        ],
    }
}

pub fn due_date(start: Date, days: i32) -> Date {
    start.checked_add(i64::from(days).days()).unwrap_or(start)
}

/// The tasks this one waits for that are not done.
pub fn waiting_on(task: &Task, tasks: &[Task]) -> Vec<u64> {
    task.depends_on
        .iter()
        .copied()
        .filter(|id| {
            tasks
                .iter()
                .any(|other| other.id == *id && other.status != TaskStatus::Done)
        })
        .collect()
}

/// Whether a task is this employee's to see and finish. The technical and facility work, and HR's,
/// takes both the assignment and the right to do onboarding work; a manager's and the new person's
/// own come with who they are.
pub fn may_work(task: &Task, employee_id: u64, holds_work: bool) -> bool {
    match task.group {
        TaskGroup::Employee => task.employee_id == employee_id,
        TaskGroup::Manager => task.owner_employee_id == Some(employee_id),
        TaskGroup::Hr | TaskGroup::It | TaskGroup::Ga => holds_work && task.owner_employee_id == Some(employee_id),
    }
}

pub fn may_complete(task: &Task, tasks: &[Task], has_evidence: bool) -> Result<(), OnboardingRefusal> {
    if !waiting_on(task, tasks).is_empty() {
        return Err(OnboardingRefusal::Waiting);
    }
    if task.requires_evidence && !has_evidence {
        return Err(OnboardingRefusal::NeedsEvidence);
    }

    Ok(())
}

/// How far one thing of the first day is, over every task of its kind.
pub fn readiness(tasks: &[Task], kind: TaskKind, today: Date) -> Readiness {
    let mut of_kind = tasks.iter().filter(|task| task.kind == kind).peekable();
    if of_kind.peek().is_none() {
        return Readiness::Missing;
    }
    let mut state = Readiness::Done;
    for task in of_kind.filter(|task| task.status != TaskStatus::Done) {
        if task.due_on < today {
            return Readiness::Late;
        }
        state = Readiness::Open;
    }

    state
}

/// What an open task is due a word about today, once each.
pub fn due_notice(task: &Task, today: Date) -> Option<TaskNotice> {
    if task.status == TaskStatus::Done {
        return None;
    }
    if task.due_on < today {
        return task.escalated_on.is_none().then_some(TaskNotice::Escalate);
    }
    let tomorrow = today.checked_add(1.days()).unwrap_or(today);

    (task.due_on <= tomorrow && task.reminded_on.is_none()).then_some(TaskNotice::Remind)
}

/// The last day a record is kept whole: `months` after the later of the day they stopped being
/// considered, or were taken on, and their latest consent. `None` when it is not to be removed.
pub fn kept_until(held: &Held, months: u32) -> Option<Date> {
    let done = match held.status {
        CandidateStatus::Anonymized => return None,
        // Hired: the employee record holds them now, so only what is left over goes.
        CandidateStatus::Hired => held.purged,
        _ => held.running,
    };
    if done {
        return None;
    }
    let mut from = held.closed_on.unwrap_or(held.created_on);
    if let Some((term, _)) = held.consent {
        from = from.max(term.obtained_on);
    }
    let until = from.checked_add(i64::from(months).months()).ok()?;

    Some(match held.consent {
        Some((term, true)) => until.min(term.expires_on),
        _ => until,
    })
}

/// How a record leaves today, when it does: after the last day it is kept, or at once when the
/// candidate asked.
pub fn removal_due(held: &Held, settings: RetentionSettings, today: Date) -> Option<Removal> {
    if held.status == CandidateStatus::Anonymized {
        return None;
    }
    let lapsed = kept_until(held, settings.months).is_some_and(|until| today > until);
    if !held.asked && !lapsed {
        return None;
    }

    Some(match (held.status, settings.mode) {
        // Someone hired is never deleted: the requisition's count and the conversion rest on them.
        (CandidateStatus::Hired, _) => Removal::Purge,
        (_, RetentionMode::Anonymize) => Removal::Anonymize,
        (_, RetentionMode::Delete) => Removal::Delete,
    })
}

/// How long records are kept is between one month and what the consent text promises.
pub fn valid_months(months: u32) -> bool {
    (1..=MAX_RETENTION_MONTHS).contains(&months)
}

/// A channel's name, its spaces put right.
pub fn channel_name(typed: &str) -> Result<String, SourcingRefusal> {
    let name = typed.replace('\0', "").split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || name.chars().count() > 80 {
        return Err(SourcingRefusal::BadChannel);
    }

    Ok(name)
}

/// The address of a publication: a web address or nothing, so that a link on the page can do no more
/// than open one.
pub fn channel_link(typed: Option<&str>) -> Result<Option<String>, SourcingRefusal> {
    let link = typed.unwrap_or_default().trim();
    if link.is_empty() {
        return Ok(None);
    }
    let lower = link.to_ascii_lowercase();
    let web = ["https://", "http://"]
        .iter()
        .any(|scheme| lower.strip_prefix(scheme).is_some_and(|rest| !rest.is_empty()));
    if !web || link.chars().count() > 500 || link.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(SourcingRefusal::BadLink);
    }

    Ok(Some(link.to_owned()))
}

/// What a source cost: some rupiah, on a day that has come, with a short note.
pub fn source_cost(amount: i64, spent_on: Date, note: &str, today: Date) -> Result<String, SourcingRefusal> {
    if !(1..=MAX_COST).contains(&amount) {
        return Err(SourcingRefusal::BadAmount);
    }
    if spent_on > today {
        return Err(SourcingRefusal::BadDate);
    }
    let note = note.replace('\0', "").trim().to_owned();
    if note.chars().count() > 200 {
        return Err(SourcingRefusal::BadNote);
    }

    Ok(note)
}
