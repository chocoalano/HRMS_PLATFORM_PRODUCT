//! What the use cases read and write. Implementations are in the infrastructure layer.

use laravel::time::Timestamp;

use super::incident::{Incident, NewIncident, Severity, Targets};
use super::reconciliation::{NewRun, Run};
use super::retention::Cutoffs;
use super::secret_ref::SecretRef;
use super::subscription::{NewSubscription, Signing, Subscription};
use super::{
    Delivery, DeliveryStatus, Endpoint, Outgoing, ReaderProvider, ReaderSettings, ReaderTarget, SandboxReading, Target,
};
use super::{Held, NewWebhook, Tried, WebhookDelivery};
use super::{InboxEvent, NewInbox};
use crate::shared::tenancy::TenantScope;

pub trait EndpointRepository: Send + Sync {
    fn endpoint(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Option<Endpoint>>> + Send;

    /// The address and secret to send to. A delivery goes only to an active endpoint, a test to any.
    fn target(
        &self,
        scope: TenantScope,
        active_only: bool,
    ) -> impl Future<Output = laravel::Result<Option<Target>>> + Send;

    /// Writes the endpoint, the secret only when one is given. `true` when it was made now.
    fn save(
        &self,
        scope: TenantScope,
        url: &str,
        secret: Option<&str>,
        active: bool,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn tested(
        &self,
        scope: TenantScope,
        at: Timestamp,
        status: Option<i32>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

pub trait DeliveryRepository: Send + Sync {
    /// Makes a delivery that is due now. A key that is there already is left as it is, and `false`
    /// says so.
    fn add(&self, scope: TenantScope, outgoing: &Outgoing) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn delivery(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Delivery>>> + Send;

    fn by_key(&self, scope: TenantScope, key: &str) -> impl Future<Output = laravel::Result<Option<Delivery>>> + Send;

    /// The deliveries one correlation id caused, the oldest first.
    fn by_correlation(
        &self,
        scope: TenantScope,
        correlation_id: &str,
    ) -> impl Future<Output = laravel::Result<Vec<Delivery>>> + Send;

    /// The newest first.
    fn recent(&self, scope: TenantScope, limit: u64) -> impl Future<Output = laravel::Result<Vec<Delivery>>> + Send;

    /// What is waiting and due, the oldest first.
    fn due(
        &self,
        scope: TenantScope,
        now: Timestamp,
        limit: u64,
    ) -> impl Future<Output = laravel::Result<Vec<u64>>> + Send;

    /// Takes the next try for whoever asks first: counts it and holds the delivery until `until`.
    /// `None` when it is not waiting and due, or somebody else took it.
    fn claim(
        &self,
        scope: TenantScope,
        id: u64,
        now: Timestamp,
        until: Timestamp,
    ) -> impl Future<Output = laravel::Result<Option<Delivery>>> + Send;

    fn accepted(
        &self,
        scope: TenantScope,
        id: u64,
        now: Timestamp,
        status: i32,
        latency_ms: Option<i32>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Leaves the delivery waiting for another try at `at`. `false`, and nothing written, when it was
    /// called off meanwhile.
    fn retry_at(
        &self,
        scope: TenantScope,
        id: u64,
        at: Timestamp,
        status: Option<i32>,
        latency_ms: Option<i32>,
        error: &str,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Puts the delivery in the failed queue. `false`, and nothing written, when it was
    /// called off meanwhile.
    fn give_up(
        &self,
        scope: TenantScope,
        id: u64,
        now: Timestamp,
        status: Option<i32>,
        latency_ms: Option<i32>,
        error: &str,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Makes a failed delivery due now with its tries counted anew. `false` when it was not failed.
    fn requeue(
        &self,
        scope: TenantScope,
        id: u64,
        now: Timestamp,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Calls off a delivery that waits or failed. `false` when there was none.
    fn cancel(&self, scope: TenantScope, key: &str) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn count(&self, scope: TenantScope, status: DeliveryStatus) -> impl Future<Output = laravel::Result<u64>> + Send;
}

/// What is saved of the receipt reader.
#[derive(Clone, Debug)]
pub struct ReaderSave {
    pub enabled: bool,
    pub provider: ReaderProvider,
    pub url: Option<String>,
    /// Only a new secret is written; none keeps the one saved.
    pub secret: Option<String>,
    pub sandbox: SandboxReading,
    /// Who declared, when this save is the one that switches the reader on.
    pub declaration: Option<Declared>,
}

/// A declaration that was just made.
#[derive(Clone, Debug)]
pub struct Declared {
    pub by_sub: String,
    pub at: Timestamp,
    pub version: String,
}

pub trait ReaderRepository: Send + Sync {
    fn settings(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Option<ReaderSettings>>> + Send;

    /// Where to send a receipt, when the reader is on.
    fn target(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Option<ReaderTarget>>> + Send;

    fn save(&self, scope: TenantScope, save: &ReaderSave) -> impl Future<Output = laravel::Result<()>> + Send;
}

pub trait SubscriptionRepository: Send + Sync {
    /// The oldest first.
    fn list(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Subscription>>> + Send;

    /// Those switched on, the oldest first.
    fn active(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Subscription>>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Subscription>>> + Send;

    fn count(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// Makes it switched on, to receive what happens from now. Its id.
    fn add(&self, scope: TenantScope, new: &NewSubscription) -> impl Future<Output = laravel::Result<u64>> + Send;

    fn change(
        &self,
        scope: TenantScope,
        id: u64,
        name: &str,
        url: &str,
        patterns: &[String],
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Switching on moves what it receives to what happens from now.
    fn switch(&self, scope: TenantScope, id: u64, active: bool) -> impl Future<Output = laravel::Result<()>> + Send;

    fn signing(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Signing>>> + Send;

    /// Puts the new reference in place of the current one, which is kept as the previous.
    fn rotate(
        &self,
        scope: TenantScope,
        id: u64,
        secret: &SecretRef,
        at: Timestamp,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// A delivery taken starts the count of failures over; a failed try adds one.
    fn tried(&self, scope: TenantScope, id: u64, accepted: bool) -> impl Future<Output = laravel::Result<()>> + Send;
}

pub trait WebhookRepository: Send + Sync {
    /// Makes a delivery that is due now. One subscription has one delivery of an event: `false` when
    /// it is there already.
    fn add(&self, scope: TenantScope, new: &NewWebhook) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn find(
        &self,
        scope: TenantScope,
        id: u64,
    ) -> impl Future<Output = laravel::Result<Option<WebhookDelivery>>> + Send;

    /// A subscription's deliveries, the newest first.
    fn of_subscription(
        &self,
        scope: TenantScope,
        subscription_id: u64,
        limit: u64,
    ) -> impl Future<Output = laravel::Result<Vec<WebhookDelivery>>> + Send;

    /// What waits and is due for one subscription, the oldest first.
    fn due(
        &self,
        scope: TenantScope,
        subscription_id: u64,
        now: Timestamp,
        limit: u64,
    ) -> impl Future<Output = laravel::Result<Vec<u64>>> + Send;

    /// Takes the next try for whoever asks first: counts it and holds the delivery until `until`.
    fn claim(
        &self,
        scope: TenantScope,
        id: u64,
        now: Timestamp,
        until: Timestamp,
    ) -> impl Future<Output = laravel::Result<Option<WebhookDelivery>>> + Send;

    fn accepted(
        &self,
        scope: TenantScope,
        id: u64,
        now: Timestamp,
        tried: &Tried,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn retry_at(
        &self,
        scope: TenantScope,
        id: u64,
        at: Timestamp,
        tried: &Tried,
        error: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn give_up(
        &self,
        scope: TenantScope,
        id: u64,
        now: Timestamp,
        tried: &Tried,
        error: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Makes a failed delivery due now with its tries counted anew. `false` when it was not failed.
    fn requeue(
        &self,
        scope: TenantScope,
        id: u64,
        now: Timestamp,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// What the subscription holds of these events, whatever became of it.
    fn held(
        &self,
        scope: TenantScope,
        subscription_id: u64,
        event_ids: &[String],
    ) -> impl Future<Output = laravel::Result<Vec<Held>>> + Send;

    /// Makes a delivery that was taken or failed due now with its tries counted anew. `false` when it
    /// was in any other state.
    fn redeliver(
        &self,
        scope: TenantScope,
        id: u64,
        now: Timestamp,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;
}

pub trait ReconciliationRepository: Send + Sync {
    /// Writes down a run. Its id.
    fn add(&self, scope: TenantScope, new: &NewRun) -> impl Future<Output = laravel::Result<u64>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Run>>> + Send;

    /// The newest first.
    fn recent(&self, scope: TenantScope, limit: u64) -> impl Future<Output = laravel::Result<Vec<Run>>> + Send;

    /// Takes the one sending again that a run allows, for whoever asks first. `false` when it was
    /// taken already.
    fn begin_redelivery(
        &self,
        scope: TenantScope,
        id: u64,
        by_sub: &str,
        now: Timestamp,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn finish_redelivery(
        &self,
        scope: TenantScope,
        id: u64,
        redelivered: u32,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

pub trait InboxRepository: Send + Sync {
    /// Stores an event that is due now. `None` when the consumer has this event id already.
    fn add(
        &self,
        scope: TenantScope,
        new: &NewInbox,
        now: Timestamp,
    ) -> impl Future<Output = laravel::Result<Option<u64>>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<InboxEvent>>> + Send;

    /// What is waiting and due, the oldest first.
    fn due(
        &self,
        scope: TenantScope,
        now: Timestamp,
        limit: u64,
    ) -> impl Future<Output = laravel::Result<Vec<u64>>> + Send;

    /// Takes the next try for whoever asks first: counts it and holds the event until `until`.
    /// `None` when it is not waiting and due, or somebody else took it.
    fn claim(
        &self,
        scope: TenantScope,
        id: u64,
        now: Timestamp,
        until: Timestamp,
    ) -> impl Future<Output = laravel::Result<Option<InboxEvent>>> + Send;

    /// The three ways a try ends. Each is written only while the event is still held by the try
    /// numbered `attempts`, and says whether it was.
    fn processed(
        &self,
        scope: TenantScope,
        id: u64,
        attempts: u32,
        result: &str,
        now: Timestamp,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn retry_at(
        &self,
        scope: TenantScope,
        id: u64,
        attempts: u32,
        at: Timestamp,
        error: &str,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn dead(
        &self,
        scope: TenantScope,
        id: u64,
        attempts: u32,
        now: Timestamp,
        error: &str,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;
}

pub trait IncidentRepository: Send + Sync {
    /// Writes down an incident. Its id.
    fn add(&self, scope: TenantScope, new: &NewIncident) -> impl Future<Output = laravel::Result<u64>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Incident>>> + Send;

    /// The newest first.
    fn recent(&self, scope: TenantScope, limit: u64) -> impl Future<Output = laravel::Result<Vec<Incident>>> + Send;

    /// Those not resolved, the oldest first.
    fn unresolved(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Incident>>> + Send;

    /// The incident the system opened under the key that is not resolved yet.
    fn automatic(
        &self,
        scope: TenantScope,
        key: &str,
    ) -> impl Future<Output = laravel::Result<Option<Incident>>> + Send;

    /// The three ways an incident moves on. Each is written only while the incident is in a state it
    /// may be moved on from, and says whether it was. The first to take it up is its response.
    fn acknowledge(
        &self,
        scope: TenantScope,
        id: u64,
        by_sub: &str,
        now: Timestamp,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn mitigate(
        &self,
        scope: TenantScope,
        id: u64,
        by_sub: &str,
        note: &str,
        now: Timestamp,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn resolve(
        &self,
        scope: TenantScope,
        id: u64,
        by_sub: &str,
        note: &str,
        now: Timestamp,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// The targets agreed for a severity, empty when there are none.
    fn targets(&self, scope: TenantScope, severity: Severity) -> impl Future<Output = laravel::Result<Targets>> + Send;

    fn set_targets(
        &self,
        scope: TenantScope,
        severity: Severity,
        targets: &Targets,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Lets go of what is over and old, in the tenant in scope. A row that waits for something is not
/// among them, and neither is anything of the audit trail.
pub trait RetentionRepository: Send + Sync {
    /// Deliveries the receiver accepted, and those a person set aside, kept longer than the cutoffs say.
    fn purge_webhook_deliveries(
        &self,
        scope: TenantScope,
        cutoffs: &Cutoffs,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// Events that were processed, and those a person set aside.
    fn purge_inbox_events(
        &self,
        scope: TenantScope,
        cutoffs: &Cutoffs,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// The notes of what was set aside, except for the outbox, whose note is its only mark.
    fn purge_dead_letter_actions(
        &self,
        scope: TenantScope,
        cutoffs: &Cutoffs,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    fn purge_reconciliation_runs(
        &self,
        scope: TenantScope,
        cutoffs: &Cutoffs,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    /// Incidents that are resolved; their service level targets stay.
    fn purge_resolved_incidents(
        &self,
        scope: TenantScope,
        cutoffs: &Cutoffs,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;
}
