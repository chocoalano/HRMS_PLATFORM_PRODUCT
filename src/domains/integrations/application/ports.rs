//! What a use case needs from outside, and the set of ports it is handed.

use std::pin::Pin;

use crate::domains::integrations::domain::repositories::{DeliveryRepository, EndpointRepository, ReaderRepository};
use crate::domains::integrations::domain::{AuditEntry, Outcome, ReaderTarget, Reading, ReceiptFile, Target, Unread};
use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;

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
