//! A receiver a tenant registered for its events.

use laravel::time::Timestamp;

use super::secret_ref::SecretRef;

/// Subscriptions one tenant may have: what one run has to try stays bounded.
pub const MAX_SUBSCRIPTIONS: u64 = 20;
pub const NAME_MAX: usize = 120;

/// What a page may know of a subscription. A sealed secret is not here.
#[derive(Clone, Debug)]
pub struct Subscription {
    pub id: u64,
    pub name: String,
    pub url: String,
    pub patterns: Vec<String>,
    pub secret_kind: String,
    /// `env:NAME`, when the secret is a variable.
    pub secret_reference: Option<String>,
    pub active: bool,
    /// Tries that failed since the last one that was taken.
    pub failures: u32,
    pub created_by_sub: String,
    /// Outbox rows up to this id happened before the subscription was switched on.
    pub receives_after: u64,
    pub rotated_at: Option<Timestamp>,
    pub created_at: Timestamp,
}

#[derive(Clone, Debug)]
pub struct NewSubscription {
    pub name: String,
    pub url: String,
    pub patterns: Vec<String>,
    pub secret: SecretRef,
    pub created_by_sub: String,
}

/// What signs the deliveries of a subscription now, and what signed them before it was rotated.
#[derive(Clone, Debug)]
pub struct Signing {
    pub current: SecretRef,
    pub previous: Option<SecretRef>,
    pub rotated_at: Option<Timestamp>,
}
