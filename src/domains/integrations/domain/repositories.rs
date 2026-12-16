//! What the use cases read and write. Implementations are in the infrastructure layer.

use laravel::time::Timestamp;

use super::{
    Delivery, DeliveryStatus, Endpoint, Outgoing, ReaderProvider, ReaderSettings, ReaderTarget, SandboxReading, Target,
};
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
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Leaves the delivery waiting for another try at `at`.
    fn retry_at(
        &self,
        scope: TenantScope,
        id: u64,
        at: Timestamp,
        status: Option<i32>,
        error: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Puts the delivery in the failed queue.
    fn give_up(
        &self,
        scope: TenantScope,
        id: u64,
        now: Timestamp,
        status: Option<i32>,
        error: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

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
