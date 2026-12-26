//! How long a record of the integrations is kept once it is over. What is not over (a delivery still
//! to be tried, a failed item that waits for a person, an incident still open) is never let go of,
//! however old, and neither is the audit trail: that is released by hand, as the runbook says.

use laravel::time::{Timestamp, ToSpan};

/// A webhook delivery the receiver accepted, or a person set aside.
pub const WEBHOOK_DELIVERY_DAYS: i64 = 90;
/// An inbound event that was processed, or a person set aside.
pub const INBOX_EVENT_DAYS: i64 = 90;
/// The note that an item of the failed queue was set aside, and why. Not for the outbox: it has no
/// status of its own, so this note is all that keeps a discarded event from the queue again.
pub const DEAD_LETTER_ACTION_DAYS: i64 = 90;
pub const RECONCILIATION_RUN_DAYS: i64 = 180;
/// Two years, counted as 730 days, from the day an incident was resolved.
pub const RESOLVED_INCIDENT_DAYS: i64 = 730;

/// How far back an internal reconciliation may look: a day short of what deliveries are kept, so that
/// a delivery that was let go of is never taken for one that was never made.
pub const RECONCILIATION_REACH_DAYS: i64 = WEBHOOK_DELIVERY_DAYS - 1;

/// Before what moment each kind of record is let go of, as of one moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cutoffs {
    pub webhook_deliveries: Timestamp,
    pub inbox_events: Timestamp,
    pub dead_letter_actions: Timestamp,
    pub reconciliation_runs: Timestamp,
    pub resolved_incidents: Timestamp,
}

fn before(now: Timestamp, days: i64) -> Timestamp {
    now - (days * 24).hours()
}

impl Cutoffs {
    pub fn at(now: Timestamp) -> Self {
        Self {
            webhook_deliveries: before(now, WEBHOOK_DELIVERY_DAYS),
            inbox_events: before(now, INBOX_EVENT_DAYS),
            dead_letter_actions: before(now, DEAD_LETTER_ACTION_DAYS),
            reconciliation_runs: before(now, RECONCILIATION_RUN_DAYS),
            resolved_incidents: before(now, RESOLVED_INCIDENT_DAYS),
        }
    }
}

/// How many rows of each table were let go of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Purged {
    pub webhook_deliveries: u64,
    pub inbox_events: u64,
    pub dead_letter_actions: u64,
    pub reconciliation_runs: u64,
    pub resolved_incidents: u64,
}

impl Purged {
    pub const fn total(&self) -> u64 {
        self.webhook_deliveries
            + self.inbox_events
            + self.dead_letter_actions
            + self.reconciliation_runs
            + self.resolved_incidents
    }

    pub fn add(&mut self, other: Self) {
        self.webhook_deliveries += other.webhook_deliveries;
        self.inbox_events += other.inbox_events;
        self.dead_letter_actions += other.dead_letter_actions;
        self.reconciliation_runs += other.reconciliation_runs;
        self.resolved_incidents += other.resolved_incidents;
    }
}
