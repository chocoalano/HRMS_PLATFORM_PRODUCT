//! What support keeps about a trouble with a connection: how bad it is, who took it up, and what
//! the clock of the service level says. The targets of that clock are what a client agreed to, and
//! until one has there are none: no clock is shown, and none can be overrun.

use laravel::time::{Timestamp, ToSpan};

pub const TITLE_MAX: usize = 200;
pub const NOTE_MAX: usize = 500;
pub const REFERENCE_MAX: usize = 64;
/// A year: more than a target will ever be.
pub const TARGET_MAX_MINUTES: u32 = 525_600;
/// Failed items, over all sources, at which an incident is opened.
pub const DEAD_LETTER_THRESHOLD: u64 = 10;
/// What the one automatic incident of a kind is kept under, until it is resolved.
pub const DEAD_LETTERS_KEY: &str = "dead_letters";
/// Incidents a page lists.
pub const INCIDENTS_LISTED: u64 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Severity {
    S1,
    S2,
    S3,
    S4,
}

impl Severity {
    pub const ALL: [Self; 4] = [Self::S1, Self::S2, Self::S3, Self::S4];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::S1 => "S1",
            Self::S2 => "S2",
            Self::S3 => "S3",
            Self::S4 => "S4",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|severity| severity.as_str() == value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IncidentStatus {
    Open,
    Acknowledged,
    Mitigated,
    Resolved,
}

impl IncidentStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Acknowledged => "acknowledged",
            Self::Mitigated => "mitigated",
            Self::Resolved => "resolved",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Open, Self::Acknowledged, Self::Mitigated, Self::Resolved]
            .into_iter()
            .find(|status| status.as_str() == value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IncidentKind {
    /// A person opened it.
    Manual,
    /// The queue of failed items grew past the threshold.
    DeadLetters,
}

impl IncidentKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::DeadLetters => "dead_letters",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Manual, Self::DeadLetters]
            .into_iter()
            .find(|kind| kind.as_str() == value)
    }
}

/// What an incident points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReferenceKind {
    Delivery,
    Event,
    Run,
    Subscription,
}

impl ReferenceKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Delivery => "delivery",
            Self::Event => "event",
            Self::Run => "run",
            Self::Subscription => "subscription",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        [Self::Delivery, Self::Event, Self::Run, Self::Subscription]
            .into_iter()
            .find(|kind| kind.as_str() == value)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub kind: ReferenceKind,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Incident {
    pub id: u64,
    pub kind: IncidentKind,
    pub severity: Severity,
    pub title: String,
    pub reference: Option<Reference>,
    pub status: IncidentStatus,
    /// `None` when the system opened it.
    pub opened_by_sub: Option<String>,
    pub opened_at: Timestamp,
    /// When somebody first took it up, whichever way.
    pub responded_at: Option<Timestamp>,
    pub responded_by_sub: Option<String>,
    pub mitigated_at: Option<Timestamp>,
    pub mitigation: Option<String>,
    pub resolved_at: Option<Timestamp>,
    pub resolved_by_sub: Option<String>,
    pub resolution: Option<String>,
}

/// An incident to be written down.
#[derive(Clone, Debug)]
pub struct NewIncident {
    pub kind: IncidentKind,
    pub severity: Severity,
    pub title: String,
    pub reference: Option<Reference>,
    pub opened_by_sub: Option<String>,
    /// Set for an incident the system opens, so that there is one of a kind at a time.
    pub auto_key: Option<String>,
    pub opened_at: Timestamp,
}

/// What the client agreed to for a severity. Empty until it has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Targets {
    pub respond_minutes: Option<u32>,
    pub restore_minutes: Option<u32>,
}

/// One half of the clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Phase {
    pub target_minutes: u32,
    pub due_at: Timestamp,
    /// When it was done: the response, or the resolution.
    pub done_at: Option<Timestamp>,
    /// Done after the target, or not done and past it. Exactly at it is not past.
    pub breached: bool,
}

impl Phase {
    /// Past the target and still not done: the case that rings a bell.
    pub fn overrun(&self) -> bool {
        self.breached && self.done_at.is_none()
    }
}

/// The clock of an incident: a half for each target that is set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    pub respond: Option<Phase>,
    pub restore: Option<Phase>,
}

#[derive(Clone, Debug)]
pub struct Tracked {
    pub incident: Incident,
    pub clock: Clock,
}

fn phase(opened_at: Timestamp, target: Option<u32>, done_at: Option<Timestamp>, now: Timestamp) -> Option<Phase> {
    let minutes = target?;
    let due_at = opened_at + i64::from(minutes).minutes();
    let breached = done_at.unwrap_or(now) > due_at;

    Some(Phase {
        target_minutes: minutes,
        due_at,
        done_at,
        breached,
    })
}

/// The clock of the incident at `now`, from the targets of its severity. A target that is not set
/// gives no half.
pub fn clock(incident: &Incident, targets: &Targets, now: Timestamp) -> Clock {
    Clock {
        respond: phase(incident.opened_at, targets.respond_minutes, incident.responded_at, now),
        restore: phase(incident.opened_at, targets.restore_minutes, incident.resolved_at, now),
    }
}

/// A title or a note, trimmed, when it is between one and `max` characters long.
pub fn text_within(value: &str, max: usize) -> Option<String> {
    let trimmed = value.trim();
    let count = trimmed.chars().count();

    (1..=max).contains(&count).then(|| trimmed.to_owned())
}

/// The title of the incident that the queue of failed items opens.
pub fn dead_letter_title(total: u64) -> String {
    format!("Antrean gagal integrasi menumpuk: {total} butir menunggu.")
}

/// Whether the failed items are enough to open an incident.
pub fn dead_letters_over_threshold(total: u64) -> bool {
    total >= DEAD_LETTER_THRESHOLD
}

/// What stands where the account of someone who acted has been deleted.
pub const DELETED_ACCOUNT: &str = "Akun sudah dihapus";

/// How a person who acted is named: by the name the platform gives, or by a fixed sentence when the
/// account is gone. Nobody, when nobody acted: the system did.
pub fn who(sub: Option<&str>, names: &std::collections::HashMap<String, String>) -> Option<String> {
    let sub = sub?;

    Some(names.get(sub).cloned().unwrap_or_else(|| DELETED_ACCOUNT.to_owned()))
}
