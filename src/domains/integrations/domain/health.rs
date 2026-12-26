//! How the connections to other systems are doing, worked out from what the repositories counted. A
//! connection that is not set up is said to be so, and never healthy; the platform's sign-in is not
//! judged at all, since HRMS sees none of it.

use laravel::time::Timestamp;

/// The window that rates and latencies are taken over.
pub const WINDOW_HOURS: i64 = 24;
/// Seconds a thing may wait before the connection is called degraded: more than this.
pub const QUEUE_DEGRADED_SECONDS: i64 = 15 * 60;
/// Seconds a thing may wait before the connection is called failed: more than this.
pub const QUEUE_FAILED_SECONDS: i64 = 60 * 60;
/// Percent of the tries of the window that may fail before the connection is called degraded.
pub const ERROR_DEGRADED_PERCENT: u64 = 10;
/// The same, for failed.
pub const ERROR_FAILED_PERCENT: u64 = 50;
/// Seconds a machine may be silent before it is called degraded: more than this.
pub const MACHINE_DEGRADED_SECONDS: i64 = 60 * 60;
/// The same, for failed.
pub const MACHINE_FAILED_SECONDS: i64 = 24 * 60 * 60;
/// Latencies taken into account for a connection, the newest first.
pub const LATENCY_SAMPLES: u64 = 5000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum HealthStatus {
    Healthy,
    Degraded,
    Failed,
    /// There is nothing set up to be healthy or not.
    NotConfigured,
    /// The platform runs it, and HRMS has no view of how.
    Managed,
}

impl HealthStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Healthy => "healthy",
            Self::Degraded => "degraded",
            Self::Failed => "failed",
            Self::NotConfigured => "not_configured",
            Self::Managed => "managed",
        }
    }

    /// In Indonesian.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Healthy => "Sehat",
            Self::Degraded => "Menurun",
            Self::Failed => "Gagal",
            Self::NotConfigured => "Belum dikonfigurasi",
            Self::Managed => "Dikelola platform",
        }
    }

    /// The worse of two verdicts about one connection. Only those three are ever combined.
    fn worse(self, other: Self) -> Self {
        self.max(other)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionKind {
    Outbox,
    Subscription,
    Accounting,
    Inbox,
    Machines,
    Email,
    Sso,
}

impl ConnectionKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Outbox => "outbox",
            Self::Subscription => "subscription",
            Self::Accounting => "accounting",
            Self::Inbox => "inbox",
            Self::Machines => "machines",
            Self::Email => "email",
            Self::Sso => "sso",
        }
    }
}

/// Something that is known and counted about a connection, such as the accounts it has put aside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Known {
    pub label: &'static str,
    pub count: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Latency {
    pub p50_ms: i32,
    pub p95_ms: i32,
}

/// What the repositories counted of one connection, before it is judged.
#[derive(Clone, Debug, Default)]
pub struct Sample {
    pub configured: bool,
    /// When the oldest thing that has not arrived was made.
    pub oldest_waiting_at: Option<Timestamp>,
    /// Tries in the window.
    pub tried: u64,
    /// Those that did not end well.
    pub errors: u64,
    pub latencies_ms: Vec<i32>,
    pub last_success_at: Option<Timestamp>,
}

/// A subscription and what was counted of it.
#[derive(Clone, Debug)]
pub struct Watched {
    pub id: u64,
    pub name: String,
    pub sample: Sample,
}

/// A machine, and when it was last heard from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub name: String,
    pub last_seen_at: Option<Timestamp>,
}

/// One connection, as the page of health shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Connection {
    pub key: String,
    pub kind: ConnectionKind,
    pub name: String,
    pub status: HealthStatus,
    pub oldest_waiting_seconds: Option<i64>,
    pub tried: u64,
    pub errors: u64,
    /// Percent of the tries of the window, to one decimal. `None` without a try.
    pub error_percent: Option<f64>,
    pub latency: Option<Latency>,
    pub last_success_at: Option<Timestamp>,
    /// Seconds since the machine that has been silent longest was heard from.
    pub freshness_seconds: Option<i64>,
    pub known: Vec<Known>,
}

impl Connection {
    fn bare(key: &str, kind: ConnectionKind, name: &str, status: HealthStatus) -> Self {
        Self {
            key: key.to_owned(),
            kind,
            name: name.to_owned(),
            status,
            oldest_waiting_seconds: None,
            tried: 0,
            errors: 0,
            error_percent: None,
            latency: None,
            last_success_at: None,
            freshness_seconds: None,
            known: Vec::new(),
        }
    }

    /// A connection nothing is set up for.
    pub fn not_configured(key: &str, kind: ConnectionKind, name: &str) -> Self {
        Self::bare(key, kind, name, HealthStatus::NotConfigured)
    }
}

/// What the page of health shows.
#[derive(Clone, Debug)]
pub struct Health {
    pub at: Timestamp,
    pub connections: Vec<Connection>,
}

impl Health {
    /// The worst of the connections that are judged; healthy when none is.
    pub fn worst(&self) -> HealthStatus {
        self.connections
            .iter()
            .map(|connection| connection.status)
            .filter(|status| {
                matches!(
                    status,
                    HealthStatus::Healthy | HealthStatus::Degraded | HealthStatus::Failed
                )
            })
            .fold(HealthStatus::Healthy, HealthStatus::worse)
    }
}

/// How the longest wait rates: nothing waiting is healthy.
pub fn queue_status(waiting_seconds: Option<i64>) -> HealthStatus {
    match waiting_seconds {
        Some(seconds) if seconds > QUEUE_FAILED_SECONDS => HealthStatus::Failed,
        Some(seconds) if seconds > QUEUE_DEGRADED_SECONDS => HealthStatus::Degraded,
        _ => HealthStatus::Healthy,
    }
}

/// How the share of failed tries rates: no tries is healthy.
pub fn error_status(errors: u64, tried: u64) -> HealthStatus {
    if errors * 100 > tried * ERROR_FAILED_PERCENT {
        HealthStatus::Failed
    } else if errors * 100 > tried * ERROR_DEGRADED_PERCENT {
        HealthStatus::Degraded
    } else {
        HealthStatus::Healthy
    }
}

/// How a machine's silence rates. One never heard from is degraded: it may only be new.
pub fn freshness_status(silent_seconds: Option<i64>) -> HealthStatus {
    match silent_seconds {
        None => HealthStatus::Degraded,
        Some(seconds) if seconds > MACHINE_FAILED_SECONDS => HealthStatus::Failed,
        Some(seconds) if seconds > MACHINE_DEGRADED_SECONDS => HealthStatus::Degraded,
        Some(_) => HealthStatus::Healthy,
    }
}

/// The value that `percent` of the sorted values are at or below (nearest rank).
pub fn percentile(sorted: &[i32], percent: u64) -> Option<i32> {
    if sorted.is_empty() {
        return None;
    }
    let rank = (percent * sorted.len() as u64).div_ceil(100).max(1) as usize;

    sorted.get(rank - 1).copied()
}

/// The median and the 95th percentile of the latencies, or `None` without any.
pub fn latency(samples: &[i32]) -> Option<Latency> {
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();

    Some(Latency {
        p50_ms: percentile(&sorted, 50)?,
        p95_ms: percentile(&sorted, 95)?,
    })
}

/// Percent of failed tries, to one decimal.
pub fn error_percent(errors: u64, tried: u64) -> Option<f64> {
    (tried > 0).then(|| (errors as f64 * 1000.0 / tried as f64).round() / 10.0)
}

fn seconds_since(now: Timestamp, then: Timestamp) -> i64 {
    now.as_second() - then.as_second()
}

/// Judges one connection from what was counted of it.
pub fn assess(now: Timestamp, key: &str, kind: ConnectionKind, name: &str, sample: &Sample) -> Connection {
    if !sample.configured {
        return Connection::not_configured(key, kind, name);
    }
    let waiting = sample.oldest_waiting_at.map(|at| seconds_since(now, at).max(0));
    let status = queue_status(waiting).worse(error_status(sample.errors, sample.tried));

    Connection {
        oldest_waiting_seconds: waiting,
        tried: sample.tried,
        errors: sample.errors,
        error_percent: error_percent(sample.errors, sample.tried),
        latency: latency(&sample.latencies_ms),
        last_success_at: sample.last_success_at,
        ..Connection::bare(key, kind, name, status)
    }
}

/// Judges the machines together: as badly as the one that has been silent longest.
pub fn assess_machines(now: Timestamp, machines: &[Seen]) -> Connection {
    const NAME: &str = "Mesin absensi";
    if machines.is_empty() {
        return Connection::not_configured("machines", ConnectionKind::Machines, NAME);
    }
    let silent: Vec<Option<i64>> = machines
        .iter()
        .map(|machine| machine.last_seen_at.map(|at| seconds_since(now, at).max(0)))
        .collect();
    let status = silent
        .iter()
        .map(|seconds| freshness_status(*seconds))
        .fold(HealthStatus::Healthy, HealthStatus::worse);
    // One that was never heard from is the longest silent of them.
    let longest = if silent.iter().any(Option::is_none) {
        None
    } else {
        silent.iter().flatten().max().copied()
    };

    Connection {
        freshness_seconds: longest,
        last_success_at: machines.iter().filter_map(|machine| machine.last_seen_at).max(),
        known: vec![Known {
            label: "machines",
            count: machines.len() as u64,
        }],
        ..Connection::bare("machines", ConnectionKind::Machines, NAME, status)
    }
}

/// The platform's sign-in: not judged, with what HRMS knows of the accounts.
pub fn platform_managed(suspended: u64, deleted: u64) -> Connection {
    Connection {
        known: vec![
            Known {
                label: "suspended",
                count: suspended,
            },
            Known {
                label: "deleted",
                count: deleted,
            },
        ],
        ..Connection::bare("sso", ConnectionKind::Sso, "SSO-AUTH", HealthStatus::Managed)
    }
}
