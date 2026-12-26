//! Unusual access to what is confidential: seven fixed rules over what the trail says, the findings they
//! leave, and who holds the permissions that matter. The rules are plain functions of the samples they are
//! given, so that what the company is told can be explained to an auditor line by line; nothing learns, and
//! nothing here stops an account.

use std::collections::BTreeMap;

use laravel::time::Timestamp;
use serde_json::Value;

use super::taxonomy::{self, Category, SENSITIVE_EXPORTS_ALSO};

/// What a person who holds `audit.manage` may write beside a finding.
pub const NOTE_LENGTH: usize = 500;
/// The ids of the rows of the trail a finding keeps as its evidence, at most.
pub const EVIDENCE_LIMIT: usize = 50;
/// How far back a scan reads: the longest a rule looks (a grant, then an export within a day) and a margin.
pub const LOOKBACK_HOURS: i64 = 25;
/// How long ago an access by an account that is stopped now still counts as made by it: the platform does
/// not say when it was stopped, so only what a scan or two ago could have done is told of.
pub const RECENT_MINUTES: i64 = 30;
/// The most rows of the trail one scan reads.
pub const SAMPLE_LIMIT: u32 = 20_000;

const REFUSAL_SECONDS: i64 = 60 * 60;
const GRANT_SECONDS: i64 = 24 * 60 * 60;
const HOUR: i64 = 60 * 60;
/// A volume this many times the threshold is serious, not just unusual.
const SERIOUS_TIMES: u32 = 3;

/// What a scan is told to watch for: the permissions whose being given counts, and what a role holds. The
/// names come from the application, which reads them from the registry of permissions.
#[derive(Clone, Copy)]
pub struct Watched<'a> {
    pub permissions: &'a [&'a str],
    pub role_permissions: fn(&str) -> &'static [&'static str],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Rule {
    Burst,
    Scope,
    AfterHours,
    FirstExport,
    ShutOut,
    Refusals,
    GrantThenExport,
}

impl Rule {
    pub const ALL: [Self; 7] = [
        Self::Burst,
        Self::Scope,
        Self::AfterHours,
        Self::FirstExport,
        Self::ShutOut,
        Self::Refusals,
        Self::GrantThenExport,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Burst => "burst",
            Self::Scope => "scope",
            Self::AfterHours => "after_hours",
            Self::FirstExport => "first_export",
            Self::ShutOut => "shut_out",
            Self::Refusals => "refusals",
            Self::GrantThenExport => "grant_then_export",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|rule| rule.as_str() == text)
    }

    /// In Indonesian, for a bell and a column.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Burst => "Lonjakan akses",
            Self::Scope => "Cakupan karyawan terlalu luas",
            Self::AfterHours => "Ekspor sensitif di luar jam kerja",
            Self::FirstExport => "Ekspor pertama oleh pengguna",
            Self::ShutOut => "Akses oleh akun yang sudah dihentikan",
            Self::Refusals => "Penolakan beruntun",
            Self::GrantThenExport => "Hibah izin lalu ekspor",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Severity {
    Low,
    Medium,
    High,
}

impl Severity {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [Self::Low, Self::Medium, Self::High]
            .into_iter()
            .find(|severity| severity.as_str() == text)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Open,
    Acknowledged,
    Dismissed,
}

impl Status {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Acknowledged => "acknowledged",
            Self::Dismissed => "dismissed",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        [Self::Open, Self::Acknowledged, Self::Dismissed]
            .into_iter()
            .find(|status| status.as_str() == text)
    }
}

/// The numbers a tenant may move, within limits; the window the refusals are counted in is fixed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Thresholds {
    /// Rows of access or export by one person within `burst_minutes`.
    pub burst_accesses: u32,
    /// The minutes the rows of a burst are counted within.
    pub burst_minutes: u32,
    /// Different employees opened by one person in a day.
    pub distinct_employees: u32,
    /// Refused attempts by one person within an hour.
    pub refusals: u32,
}

pub const BURST_LIMITS: (u32, u32) = (10, 200);
pub const WINDOW_LIMITS: (u32, u32) = (1, 60);
pub const EMPLOYEE_LIMITS: (u32, u32) = (10, 500);
pub const REFUSAL_LIMITS: (u32, u32) = (2, 20);

impl Default for Thresholds {
    fn default() -> Self {
        Self {
            burst_accesses: 30,
            burst_minutes: 10,
            distinct_employees: 50,
            refusals: 3,
        }
    }
}

impl Thresholds {
    /// Whether every number is within its limits.
    pub fn check(&self) -> Result<(), AnomalyRefusal> {
        let within = |value: u32, (low, high): (u32, u32)| (low..=high).contains(&value);
        if within(self.burst_accesses, BURST_LIMITS)
            && within(self.burst_minutes, WINDOW_LIMITS)
            && within(self.distinct_employees, EMPLOYEE_LIMITS)
            && within(self.refusals, REFUSAL_LIMITS)
        {
            return Ok(());
        }

        Err(AnomalyRefusal::BadThreshold)
    }

    /// The same numbers, each brought within its limits: what a scan uses whatever a row says.
    pub fn clamped(self) -> Self {
        Self {
            burst_accesses: self.burst_accesses.clamp(BURST_LIMITS.0, BURST_LIMITS.1),
            burst_minutes: self.burst_minutes.clamp(WINDOW_LIMITS.0, WINDOW_LIMITS.1),
            distinct_employees: self.distinct_employees.clamp(EMPLOYEE_LIMITS.0, EMPLOYEE_LIMITS.1),
            refusals: self.refusals.clamp(REFUSAL_LIMITS.0, REFUSAL_LIMITS.1),
        }
    }

    /// The names of what differs, never the values.
    pub fn changed(&self, other: &Self) -> Vec<&'static str> {
        [
            ("anomaly_burst_accesses", self.burst_accesses != other.burst_accesses),
            ("anomaly_burst_minutes", self.burst_minutes != other.burst_minutes),
            (
                "anomaly_distinct_employees",
                self.distinct_employees != other.distinct_employees,
            ),
            ("anomaly_refusals", self.refusals != other.refusals),
        ]
        .into_iter()
        .filter_map(|(name, differs)| differs.then_some(name))
        .collect()
    }
}

/// What a row of the trail is, to the rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Someone looked at, or took, what is confidential.
    Read,
    /// A file with people's data was handed out.
    Export,
    /// Something a person tried and was refused.
    Refusal,
    /// Someone was given a permission that is watched.
    Grant,
}

/// One row of the trail as the rules see it. Everything a rule needs that is not in the row itself (the
/// company's clocks, the account's standing now, whether this was the first export) is worked out by the
/// scan and carried here, so that a rule is a function of its samples alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccessSample {
    pub id: u64,
    pub at: Timestamp,
    pub actor_sub: String,
    pub actor_user_id: Option<u64>,
    pub kind: Kind,
    /// The employee the row is about, when its subject names one.
    pub employee: Option<u64>,
    /// An export of what is about a person's money, assessment or identity.
    pub sensitive: bool,
    /// Whether the company's clocks said it was outside the working day when it happened.
    pub after_hours: bool,
    /// The first export this person ever made.
    pub first_export: bool,
    /// The account is stopped now, and this is recent enough to be theirs.
    pub actor_shut_out: bool,
    /// The moment the company's day of this row began.
    pub day_start: Timestamp,
    /// For a grant: the account that was given the permission.
    pub grantee: Option<u64>,
}

/// What a rule found: one person, one window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub rule: Rule,
    pub actor_sub: String,
    pub window_start: Timestamp,
    pub window_end: Timestamp,
    pub count: u32,
    pub severity: Severity,
    /// Ids of rows of the trail, at most `EVIDENCE_LIMIT`.
    pub evidence: Vec<u64>,
}

/// A finding that was kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub id: u64,
    pub public_id: String,
    pub rule: Rule,
    pub actor_sub: String,
    pub window_start: Timestamp,
    pub window_end: Timestamp,
    pub count: u32,
    pub severity: Severity,
    pub evidence: Vec<u64>,
    pub status: Status,
    pub handled_by_sub: Option<String>,
    pub handled_at: Option<Timestamp>,
    pub note: Option<String>,
    pub detected_at: Timestamp,
}

/// A row of the trail as it is read, before the rules see it.
#[derive(Clone, Debug)]
pub struct RawSample {
    pub id: u64,
    pub at: Timestamp,
    pub actor_sub: Option<String>,
    pub actor_user_id: Option<u64>,
    pub action: String,
    pub subject: Option<String>,
    pub meta: Value,
}

fn secs(at: Timestamp) -> i64 {
    at.as_second()
}

fn moment(seconds: i64) -> Timestamp {
    Timestamp::from_second(seconds).unwrap_or(Timestamp::UNIX_EPOCH)
}

/// The start of the clock hour (in UTC, which every zone with whole-hour offsets shares) a moment is in.
fn hour_of(seconds: i64) -> i64 {
    seconds.div_euclid(HOUR) * HOUR
}

fn is_look(sample: &AccessSample) -> bool {
    matches!(sample.kind, Kind::Read | Kind::Export)
}

/// The rows of each person that pass `keep`, the oldest first.
fn by_actor(samples: &[AccessSample], keep: impl Fn(&AccessSample) -> bool) -> BTreeMap<&str, Vec<&AccessSample>> {
    let mut grouped: BTreeMap<&str, Vec<&AccessSample>> = BTreeMap::new();
    for sample in samples.iter().filter(|sample| keep(sample)) {
        grouped.entry(sample.actor_sub.as_str()).or_default().push(sample);
    }
    for rows in grouped.values_mut() {
        rows.sort_by_key(|sample| (sample.at, sample.id));
    }

    grouped
}

fn ids(rows: &[&AccessSample]) -> Vec<u64> {
    rows.iter().take(EVIDENCE_LIMIT).map(|sample| sample.id).collect()
}

/// A volume of this many times the threshold is serious.
fn volume(count: u32, threshold: u32) -> Severity {
    if count >= threshold.saturating_mul(SERIOUS_TIMES) {
        Severity::High
    } else {
        Severity::Medium
    }
}

/// `threshold` or more rows of one person within `span` seconds, first to last. One finding for each
/// clock hour the stretch began in, the fullest one.
fn crowded(
    samples: &[AccessSample],
    keep: impl Fn(&AccessSample) -> bool,
    threshold: u32,
    span: i64,
    rule: Rule,
) -> Vec<Hit> {
    let need = usize::try_from(threshold.max(1)).unwrap_or(usize::MAX);
    let mut hits = Vec::new();
    for (actor, rows) in by_actor(samples, keep) {
        let mut fullest: BTreeMap<i64, Hit> = BTreeMap::new();
        let mut left = 0;
        for right in 0..rows.len() {
            while secs(rows[right].at) - secs(rows[left].at) > span {
                left += 1;
            }
            let count = right - left + 1;
            if count < need {
                continue;
            }
            let hour = hour_of(secs(rows[left].at));
            if fullest.get(&hour).is_some_and(|hit| hit.count as usize >= count) {
                continue;
            }
            let count = u32::try_from(count).unwrap_or(u32::MAX);
            fullest.insert(
                hour,
                Hit {
                    rule,
                    actor_sub: actor.to_owned(),
                    window_start: moment(hour),
                    window_end: rows[right].at,
                    count,
                    severity: volume(count, threshold),
                    evidence: ids(&rows[left..=right]),
                },
            );
        }
        hits.extend(fullest.into_values());
    }

    hits
}

/// The rows of one person that pass `keep`, one finding for each clock hour they fall in.
fn hourly(samples: &[AccessSample], keep: impl Fn(&AccessSample) -> bool, rule: Rule, severity: Severity) -> Vec<Hit> {
    let mut hits = Vec::new();
    for (actor, rows) in by_actor(samples, keep) {
        let mut hours: BTreeMap<i64, Vec<&AccessSample>> = BTreeMap::new();
        for row in rows {
            hours.entry(hour_of(secs(row.at))).or_default().push(row);
        }
        for (hour, rows) in hours {
            hits.push(Hit {
                rule,
                actor_sub: actor.to_owned(),
                window_start: moment(hour),
                window_end: rows[rows.len() - 1].at,
                count: u32::try_from(rows.len()).unwrap_or(u32::MAX),
                severity,
                evidence: ids(&rows),
            });
        }
    }

    hits
}

/// What the rules say of a stretch of the trail: every rule, each window once, in the order they began.
pub fn detect(samples: &[AccessSample], thresholds: &Thresholds) -> Vec<Hit> {
    let found = burst(samples, thresholds.burst_accesses, thresholds.burst_minutes)
        .into_iter()
        .chain(scope(samples, thresholds.distinct_employees))
        .chain(after_hours_export(samples))
        .chain(first_export(samples))
        .chain(shut_out(samples))
        .chain(refusals(samples, thresholds.refusals))
        .chain(grant_then_export(samples));
    let mut once: BTreeMap<(Timestamp, Rule, String), Hit> = BTreeMap::new();
    for hit in found {
        once.entry((hit.window_start, hit.rule, hit.actor_sub.clone()))
            .or_insert(hit);
    }

    once.into_values().collect()
}

/// 1. One person made `threshold` or more accesses or exports within `minutes`.
pub fn burst(samples: &[AccessSample], threshold: u32, minutes: u32) -> Vec<Hit> {
    crowded(samples, is_look, threshold, i64::from(minutes) * 60, Rule::Burst)
}

/// 2. One person opened `threshold` or more different employees in a day of the company's clocks.
pub fn scope(samples: &[AccessSample], threshold: u32) -> Vec<Hit> {
    let need = usize::try_from(threshold.max(1)).unwrap_or(usize::MAX);
    let mut hits = Vec::new();
    for (actor, rows) in by_actor(samples, |sample| is_look(sample) && sample.employee.is_some()) {
        let mut days: BTreeMap<Timestamp, BTreeMap<u64, &AccessSample>> = BTreeMap::new();
        for row in rows {
            let Some(number) = row.employee else { continue };
            days.entry(row.day_start).or_default().entry(number).or_insert(row);
        }
        for (start, people) in days {
            if people.len() < need {
                continue;
            }
            let mut first: Vec<&AccessSample> = people.into_values().collect();
            first.sort_by_key(|sample| (sample.at, sample.id));
            let count = u32::try_from(first.len()).unwrap_or(u32::MAX);
            hits.push(Hit {
                rule: Rule::Scope,
                actor_sub: actor.to_owned(),
                window_start: start,
                window_end: first[first.len() - 1].at,
                count,
                severity: volume(count, threshold),
                evidence: ids(&first),
            });
        }
    }

    hits
}

/// 3. A sensitive file was handed out outside the working day of the company.
pub fn after_hours_export(samples: &[AccessSample]) -> Vec<Hit> {
    hourly(
        samples,
        |sample| sample.kind == Kind::Export && sample.sensitive && sample.after_hours,
        Rule::AfterHours,
        Severity::High,
    )
}

/// 4. The first export a person ever made.
pub fn first_export(samples: &[AccessSample]) -> Vec<Hit> {
    by_actor(samples, |sample| sample.kind == Kind::Export && sample.first_export)
        .into_iter()
        .flat_map(|(actor, rows)| {
            rows.into_iter().map(move |row| Hit {
                rule: Rule::FirstExport,
                actor_sub: actor.to_owned(),
                window_start: row.at,
                window_end: row.at,
                count: 1,
                severity: Severity::Low,
                evidence: vec![row.id],
            })
        })
        .collect()
}

/// 5. An account that is stopped, or taken out of the company, looked or took.
pub fn shut_out(samples: &[AccessSample]) -> Vec<Hit> {
    hourly(
        samples,
        |sample| is_look(sample) && sample.actor_shut_out,
        Rule::ShutOut,
        Severity::High,
    )
}

/// 6. One person was refused `threshold` or more times within an hour.
pub fn refusals(samples: &[AccessSample], threshold: u32) -> Vec<Hit> {
    crowded(
        samples,
        |sample| sample.kind == Kind::Refusal,
        threshold,
        REFUSAL_SECONDS,
        Rule::Refusals,
    )
}

/// 7. A permission that is watched was given, and its holder took a file within a day.
pub fn grant_then_export(samples: &[AccessSample]) -> Vec<Hit> {
    let mut grants: Vec<&AccessSample> = samples
        .iter()
        .filter(|sample| sample.kind == Kind::Grant && sample.grantee.is_some())
        .collect();
    grants.sort_by_key(|sample| (sample.at, sample.id));
    let exports = by_actor(samples, |sample| {
        sample.kind == Kind::Export && sample.actor_user_id.is_some()
    });

    let mut hits = Vec::new();
    for grant in grants {
        for (actor, rows) in &exports {
            let after: Vec<&AccessSample> = rows
                .iter()
                .copied()
                .filter(|row| {
                    let gap = secs(row.at) - secs(grant.at);
                    row.actor_user_id == grant.grantee && (0..=GRANT_SECONDS).contains(&gap)
                })
                .collect();
            let Some(last) = after.last() else { continue };
            let evidence = std::iter::once(grant.id)
                .chain(after.iter().map(|row| row.id))
                .take(EVIDENCE_LIMIT)
                .collect();
            hits.push(Hit {
                rule: Rule::GrantThenExport,
                actor_sub: (*actor).to_owned(),
                window_start: grant.at,
                window_end: last.at,
                count: u32::try_from(after.len()).unwrap_or(u32::MAX),
                severity: Severity::High,
                evidence,
            });
        }
    }

    hits
}

/// The actions the scan reads: seeing and taking what is confidential, being refused, and permissions
/// being changed.
pub fn scanned_actions() -> Vec<&'static str> {
    taxonomy::known_actions()
        .into_iter()
        .filter(|action| kind_of(action).is_some())
        .collect()
}

/// What a row of the trail is to the rules: `None` for a row they do not look at.
pub fn kind_of(action: &str) -> Option<Kind> {
    let category = taxonomy::category_of(action)?;
    if action == "access.updated" {
        return Some(Kind::Grant);
    }
    if action.ends_with("_refused") {
        return Some(Kind::Refusal);
    }

    match category {
        Category::Access => Some(Kind::Read),
        Category::Export => Some(Kind::Export),
        _ => None,
    }
}

/// Whether a file that was handed out is of the kind the company watches after hours.
pub fn sensitive_export(action: &str, meta: &Value) -> bool {
    taxonomy::is_sensitive(action)
        || SENSITIVE_EXPORTS_ALSO.contains(&action)
        || (action == "analytics.report_export_downloaded"
            && meta.get("class").and_then(Value::as_str) == Some("sensitive"))
}

/// The account a change of access gave a watched permission to, directly or through a role.
pub fn grantee_of(subject: Option<&str>, meta: &Value, watched: Watched) -> Option<u64> {
    let account: u64 = subject?.parse().ok()?;
    let names = |key: &str| -> Vec<&str> {
        meta.get(key)
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default()
    };
    let (permissions_before, permissions_after) = (names("permissions_before"), names("permissions_after"));
    let (roles_before, roles_after) = (names("roles_before"), names("roles_after"));

    let permission_given = permissions_after
        .iter()
        .any(|name| !permissions_before.contains(name) && watched.permissions.contains(name));
    let role_given = roles_after.iter().any(|name| {
        !roles_before.contains(name)
            && (watched.role_permissions)(name)
                .iter()
                .any(|held| watched.permissions.contains(held))
    });

    (permission_given || role_given).then_some(account)
}

/// Why a finding, a threshold, or a report of privileges was not taken or given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnomalyRefusal {
    /// The person does not hold what this asks.
    NotAllowed,
    /// No such finding in this tenant.
    NotFound,
    NoteRequired,
    NoteTooLong,
    /// A finding is decided once.
    AlreadyDecided,
    /// A number outside the limits of its threshold.
    BadThreshold,
    /// Working hours that start at or after they end, or outside the day.
    BadHours,
}

impl AnomalyRefusal {
    pub const fn message(self) -> &'static str {
        match self {
            Self::NotAllowed => "Anda tidak punya akses untuk ini.",
            Self::NotFound => "Temuan tidak ditemukan.",
            Self::NoteRequired => "Isi catatan penanganan temuan.",
            Self::NoteTooLong => "Catatan penanganan terlalu panjang.",
            Self::AlreadyDecided => "Temuan ini sudah ditangani.",
            Self::BadThreshold => {
                "Ambang harus dalam batas: lonjakan 10 sampai 200 baris dalam 1 sampai 60 menit, cakupan 10 sampai 500, penolakan 2 sampai 20."
            }
            Self::BadHours => {
                "Jam kerja: mulai 0 sampai 23, selesai 1 sampai 24, dan mulai harus lebih awal dari selesai."
            }
        }
    }
}

/// The note, trimmed, when it says something and is not too long.
pub fn note(text: &str) -> Result<String, AnomalyRefusal> {
    let text = text.trim();
    if text.is_empty() {
        return Err(AnomalyRefusal::NoteRequired);
    }
    if text.chars().count() > NOTE_LENGTH {
        return Err(AnomalyRefusal::NoteTooLong);
    }

    Ok(text.to_owned())
}

/// How a person holds a permission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    /// Through the role of this name.
    Role(String),
    /// Given to them by name.
    Direct,
    /// By administering the workspace at the platform, which needs no record here.
    Platform,
}

/// One person holding one permission one way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Privilege {
    pub user_id: u64,
    pub sub: String,
    pub name: String,
    pub permission: String,
    pub route: Route,
}

/// A change of someone's roles and direct permissions, as the trail wrote it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawGrant {
    pub user_id: u64,
    pub at: Timestamp,
    pub roles_before: Vec<String>,
    pub roles_after: Vec<String>,
    pub permissions_before: Vec<String>,
    pub permissions_after: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    pub route: Route,
    /// When the trail says it was given, if it does.
    pub since: Option<Timestamp>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrivilegeHolder {
    pub user_id: u64,
    pub sub: String,
    pub name: String,
    pub routes: Vec<Held>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionLine {
    pub permission: String,
    pub holders: Vec<PrivilegeHolder>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrivilegeReport {
    pub lines: Vec<PermissionLine>,
    pub as_of: Timestamp,
}

fn given_by(route: &Route, permission: &str, grant: &RawGrant) -> bool {
    let has = |names: &[String], wanted: &str| names.iter().any(|name| name == wanted);

    match route {
        Route::Direct => has(&grant.permissions_after, permission) && !has(&grant.permissions_before, permission),
        Route::Role(name) => has(&grant.roles_after, name) && !has(&grant.roles_before, name),
        Route::Platform => false,
    }
}

/// When the trail says this person was given the permission by this route, the latest time.
pub fn since(route: &Route, permission: &str, user_id: u64, grants: &[RawGrant]) -> Option<Timestamp> {
    grants
        .iter()
        .filter(|grant| grant.user_id == user_id && given_by(route, permission, grant))
        .map(|grant| grant.at)
        .max()
}

fn order(route: &Route) -> (u8, &str) {
    match route {
        Route::Direct => (0, ""),
        Route::Role(name) => (1, name),
        Route::Platform => (2, ""),
    }
}

/// The report: each permission with whoever holds it, by route and since when.
pub fn privilege_report(
    held: Vec<Privilege>,
    grants: &[RawGrant],
    as_of: Timestamp,
    permissions: &[&str],
) -> PrivilegeReport {
    let lines = permissions
        .iter()
        .map(|name| {
            let mut holders: Vec<PrivilegeHolder> = Vec::new();
            for one in held.iter().filter(|one| one.permission == *name) {
                let at = match holders.iter().position(|holder| holder.user_id == one.user_id) {
                    Some(at) => at,
                    None => {
                        holders.push(PrivilegeHolder {
                            user_id: one.user_id,
                            sub: one.sub.clone(),
                            name: one.name.clone(),
                            routes: Vec::new(),
                        });
                        holders.len() - 1
                    }
                };
                holders[at].routes.push(Held {
                    route: one.route.clone(),
                    since: since(&one.route, name, one.user_id, grants),
                });
            }
            for holder in &mut holders {
                holder.routes.sort_by(|a, b| order(&a.route).cmp(&order(&b.route)));
            }
            holders.sort_by(|a, b| (a.name.as_str(), a.user_id).cmp(&(b.name.as_str(), b.user_id)));

            PermissionLine {
                permission: (*name).to_owned(),
                holders,
            }
        })
        .collect();

    PrivilegeReport { lines, as_of }
}
