//! Where a tenant's accounting system listens.

use std::fmt;

use laravel::time::Timestamp;

/// What a page may know of the endpoint. The secret is not here: once saved it is only read to sign.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    pub id: u64,
    pub url: String,
    pub active: bool,
    pub last_test_at: Option<Timestamp>,
    pub last_test_status: Option<i32>,
}

/// An address and what signs what is sent to it. It cannot be printed with the secret.
#[derive(Clone)]
pub struct Target {
    pub url: String,
    pub secret: String,
}

impl fmt::Debug for Target {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Target").finish_non_exhaustive()
    }
}
