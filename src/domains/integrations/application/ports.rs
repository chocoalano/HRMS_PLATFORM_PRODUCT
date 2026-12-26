//! What a use case needs from outside, and the set of ports it is handed.

use std::collections::HashMap;
use std::pin::Pin;
use std::sync::Arc;

use laravel::time::Timestamp;

use crate::domains::integrations::domain::health::{Sample, Seen, Watched};
use crate::domains::integrations::domain::repositories::{
    DeliveryRepository, EndpointRepository, InboxRepository, IncidentRepository, ReaderRepository,
    ReconciliationRepository, RetentionRepository, SubscriptionRepository, WebhookRepository,
};
use crate::domains::integrations::domain::{
    AuditEntry, Consumed, DeadLetter, DeadLetterRefusal, Masked, Outcome, ReaderTarget, Reading, ReceiptFile, Source,
    Target, Unread, Window,
};
use crate::shared::auth::User;
use crate::shared::auth::access::AccountCounts;
use crate::shared::events::{Discard, OutboxEvent};
use crate::shared::tenancy::{Tenant, TenantScope};

/// A future behind `dyn`, which `async fn` in a trait can't be.
pub type Answering<'a, T> = Pin<Box<dyn Future<Output = laravel::Result<T>> + Send + 'a>>;

/// The audit trail, in the tenant's database. Call it in the transaction that makes the change. No
/// actor when the system acts.
pub trait Journal: Send + Sync {
    fn audit(
        &self,
        tenant: &Tenant,
        actor: Option<&User>,
        entry: AuditEntry,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// One call to the accounting system, ready to go: the body is fixed, and so are the key and the
/// signature of this try.
pub struct Call<'a> {
    pub event: &'a str,
    pub key: &'a str,
    pub body: &'a str,
    pub timestamp: &'a str,
    pub signature: &'a str,
    pub correlation_id: Option<&'a str>,
}

/// The accounting system, over the network.
pub trait Receiver: Send + Sync {
    /// Sends the call and says how it ended. It follows no redirect, waits ten seconds at most, and
    /// does not try again: the use case decides that.
    fn send(&self, target: &Target, call: &Call<'_>) -> impl Future<Output = Outcome> + Send;
}

/// The service that reads receipts, as the tenant set it up.
pub trait ReceiptReader: Send + Sync {
    /// Reads the receipt, or says it could not. Never says what the service answered.
    fn read(
        &self,
        target: &ReaderTarget,
        file: &ReceiptFile<'_>,
    ) -> impl Future<Output = Result<Reading, Unread>> + Send;
}

/// What a delivery's end means to whoever the delivery was for, served by that domain. The
/// application registers it in the container, since that domain already depends on this one.
pub trait Outcomes: Send + Sync {
    /// The delivery was tried as often as it may be, and now waits in the failed queue.
    fn gave_up<'a>(&'a self, tenant: &'a Tenant, key: &'a str) -> Answering<'a, ()>;

    /// The receiver took the delivery, which may be one that failed before.
    fn accepted<'a>(&'a self, tenant: &'a Tenant, key: &'a str) -> Answering<'a, ()>;
}

/// Every tenant there is, for work that runs without anyone asking.
pub trait Directory: Send + Sync {
    fn tenants(&self) -> impl Future<Output = laravel::Result<Vec<Tenant>>> + Send;

    /// The tenant the platform knows by this id.
    fn tenant(&self, public_id: &str) -> impl Future<Output = laravel::Result<Option<Tenant>>> + Send;
}

/// Everything the use cases work through. The domain's root wires the real ones.
pub trait Ports: Send + Sync {
    type Endpoints: EndpointRepository;
    type Deliveries: DeliveryRepository;
    type Journal: Journal;
    type Receiver: Receiver;
    type Outcomes: Outcomes;
    type Directory: Directory;
    type Readers: ReaderRepository;
    type Reader: ReceiptReader;

    fn endpoints(&self) -> &Self::Endpoints;
    fn deliveries(&self) -> &Self::Deliveries;
    fn journal(&self) -> &Self::Journal;
    fn receiver(&self) -> &Self::Receiver;
    fn outcomes(&self) -> &Self::Outcomes;
    fn directory(&self) -> &Self::Directory;
    fn readers(&self) -> &Self::Readers;
    fn reader(&self) -> &Self::Reader;
    /// Whether the platform runs in production, where an address inside its own network is refused.
    fn strict(&self) -> bool;
}

/// A subscriber, over the network.
pub trait Sender: Send + Sync {
    /// Sends the call to the address and says how it ended, under the same rules as [`Receiver`].
    /// `previous` is the signature of a secret that was just replaced.
    fn send(&self, url: &str, call: &Call<'_>, previous: Option<&str>) -> impl Future<Output = Outcome> + Send;
}

/// Who may set up where events go.
pub trait Operators: Send + Sync {
    /// Whether the person manages integrations over the whole company.
    fn may_manage(&self, tenant: &Tenant, user: &User) -> impl Future<Output = laravel::Result<bool>> + Send;
}

/// The variables of the process, where a secret may be kept.
pub trait Variables: Send + Sync {
    fn variable(&self, name: &str) -> Option<String>;
}

/// What the webhook use cases work through.
pub trait WebhookPorts: Send + Sync {
    type Subscriptions: SubscriptionRepository;
    type Webhooks: WebhookRepository;
    type Journal: Journal;
    type Sender: Sender;
    type Operators: Operators;
    type Variables: Variables;
    type Bell: Bell;

    fn subscriptions(&self) -> &Self::Subscriptions;
    fn webhooks(&self) -> &Self::Webhooks;
    fn journal(&self) -> &Self::Journal;
    fn sender(&self) -> &Self::Sender;
    fn operators(&self) -> &Self::Operators;
    fn variables(&self) -> &Self::Variables;
    fn bell(&self) -> &Self::Bell;
    fn strict(&self) -> bool;
}

/// Who takes what another system sends in. The application registers them, since they belong to
/// domains that this one does not know.
pub trait InboundConsumer: Send + Sync {
    fn name(&self) -> &'static str;

    /// Who posts to it, as the address names them.
    fn provider(&self) -> &'static str;

    /// What the sender signs with. Empty: nothing is taken.
    fn secret(&self) -> String;

    /// The platform's id of the tenant a signed body is for; `None` when it is not something this
    /// consumer takes.
    fn addressee(&self, content: &[u8]) -> Option<String>;

    /// Call it inside `tenancy::run` for the tenant. It may be called again with an event it has
    /// taken, when a run stopped before writing that down, and has to do nothing then.
    fn consume<'a>(&'a self, tenant: &'a Tenant, event_id: &'a str, content: &'a str) -> Answering<'a, Consumed>;
}

/// What the application puts in the container.
#[derive(Clone, Default)]
pub struct InboundConsumers(pub Vec<Arc<dyn InboundConsumer>>);

pub trait Consumers: Send + Sync {
    fn all(&self) -> impl Future<Output = laravel::Result<Vec<Arc<dyn InboundConsumer>>>> + Send;
}

/// What the inbox's use cases work through.
pub trait InboxPorts: Send + Sync {
    type Inbox: InboxRepository;
    type Consumers: Consumers;
    type Journal: Journal;
    type Directory: Directory;

    fn inbox(&self) -> &Self::Inbox;
    fn consumers(&self) -> &Self::Consumers;
    fn journal(&self) -> &Self::Journal;
    fn directory(&self) -> &Self::Directory;
}

/// One source of failed deliveries. Behind `dyn`, since there are five.
pub trait DeadLetters: Send + Sync {
    /// The items that wait for a person, the latest failure first.
    fn failed<'a>(&'a self, tenant: &'a Tenant, limit: u64) -> Answering<'a, Vec<DeadLetter>>;

    /// One of them, with its body masked.
    fn find<'a>(&'a self, tenant: &'a Tenant, id: u64) -> Answering<'a, Option<(DeadLetter, Masked)>>;

    /// Puts it back in line, body and event id unchanged, only while it is failed.
    fn resend<'a>(
        &'a self,
        tenant: &'a Tenant,
        actor: &'a User,
        id: u64,
    ) -> Answering<'a, Result<(), DeadLetterRefusal>>;

    /// Marks it set aside and writes down who and why; nothing is deleted. `None` when it is not
    /// failed. Call it in a transaction.
    fn discard<'a>(&'a self, tenant: &'a Tenant, id: u64, by: &'a Discard) -> Answering<'a, Option<DeadLetter>>;
}

/// What the queue's use cases work through.
pub trait DeadLetterPorts: Send + Sync {
    type Journal: Journal;
    type Operators: Operators;

    fn dead_letters(&self, source: Source) -> &dyn DeadLetters;
    fn journal(&self) -> &Self::Journal;
    fn operators(&self) -> &Self::Operators;
}

/// What the outbox says was published, read in the tenant in scope.
pub trait PublishedEvents: Send + Sync {
    /// The events passed on to the subscriptions in the window, the oldest first, as many as `limit`.
    fn between(
        &self,
        scope: TenantScope,
        window: &Window,
        limit: u64,
    ) -> impl Future<Output = laravel::Result<Vec<OutboxEvent>>> + Send;

    /// The tenant's own events with these event ids.
    fn by_ids(
        &self,
        scope: TenantScope,
        event_ids: &[String],
    ) -> impl Future<Output = laravel::Result<Vec<OutboxEvent>>> + Send;
}

/// What the reconciliation use cases work through.
pub trait ReconciliationPorts: Send + Sync {
    type Runs: ReconciliationRepository;
    type Events: PublishedEvents;
    type Subscriptions: SubscriptionRepository;
    type Webhooks: WebhookRepository;
    type Journal: Journal;
    type Operators: Operators;

    fn runs(&self) -> &Self::Runs;
    fn events(&self) -> &Self::Events;
    fn subscriptions(&self) -> &Self::Subscriptions;
    fn webhooks(&self) -> &Self::Webhooks;
    fn journal(&self) -> &Self::Journal;
    fn operators(&self) -> &Self::Operators;
}

/// What the health of the connections is read from. Each answer is counts and times, never content;
/// `since` is where the window of the rates begins.
pub trait HealthProbes: Send + Sync {
    /// The platform's own webhook, through the outbox.
    fn outbox(&self, scope: TenantScope, since: Timestamp) -> impl Future<Output = laravel::Result<Sample>> + Send;

    /// The subscriptions that are on.
    fn subscriptions(
        &self,
        scope: TenantScope,
        since: Timestamp,
    ) -> impl Future<Output = laravel::Result<Vec<Watched>>> + Send;

    fn accounting(&self, scope: TenantScope, since: Timestamp) -> impl Future<Output = laravel::Result<Sample>> + Send;

    fn inbox(&self, scope: TenantScope, since: Timestamp) -> impl Future<Output = laravel::Result<Sample>> + Send;

    /// The machines that are still in use, and when each was heard from.
    fn machines(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Seen>>> + Send;

    /// The notices that are emailed.
    fn email(&self, tenant: &Tenant, since: Timestamp) -> impl Future<Output = laravel::Result<Sample>> + Send;

    /// The accounts of the tenant that the platform has suspended or deleted.
    fn accounts_put_aside(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<AccountCounts>> + Send;
}

/// What the health use case works through.
pub trait HealthPorts: Send + Sync {
    type Probes: HealthProbes;
    type Operators: Operators;

    fn probes(&self) -> &Self::Probes;
    fn operators(&self) -> &Self::Operators;
}

/// People's bells.
pub trait Bell: Send + Sync {
    /// Leaves a notice for each person who manages integrations over the whole company, once for
    /// each `key`.
    fn tell_managers(
        &self,
        tenant: &Tenant,
        key: &str,
        title: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Marks what was told under `key` as dealt with.
    fn settle(&self, tenant: &Tenant, key: &str) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// The queue of failed items.
pub trait FailedItems: Send + Sync {
    /// How many items wait for a person, over all five sources.
    fn total(&self, tenant: &Tenant) -> impl Future<Output = laravel::Result<u64>> + Send;
}

/// The people the platform knows.
pub trait People: Send + Sync {
    /// The names of those accounts that are still there, by the platform's id. One that was deleted, or
    /// that the platform does not know, has none.
    fn names(&self, subs: &[String]) -> impl Future<Output = laravel::Result<HashMap<String, String>>> + Send;
}

/// What the incident use cases work through.
pub trait IncidentPorts: Send + Sync {
    type Incidents: IncidentRepository;
    type Journal: Journal;
    type Operators: Operators;
    type Bell: Bell;
    type Failed: FailedItems;
    type People: People;

    fn incidents(&self) -> &Self::Incidents;
    fn journal(&self) -> &Self::Journal;
    fn operators(&self) -> &Self::Operators;
    fn bell(&self) -> &Self::Bell;
    fn failed(&self) -> &Self::Failed;
    fn people(&self) -> &Self::People;
}

/// What the retention works through.
pub trait RetentionPorts: Send + Sync {
    type Retention: RetentionRepository;
    type Journal: Journal;

    fn retention(&self) -> &Self::Retention;
    fn journal(&self) -> &Self::Journal;
}
