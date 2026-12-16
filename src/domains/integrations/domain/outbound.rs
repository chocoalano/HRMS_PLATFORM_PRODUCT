//! A signed call to a system a tenant configured, and how it came back. Accounting is one such
//! system; the earned wage provider and the receipt reader are others, and all are reached the same
//! way: https (or loopback outside production), no redirect, ten seconds, and a body signed with the
//! tenant's secret.

use std::fmt;

/// What is sent: a JSON body, fixed, under a key that tells repeats apart.
pub struct Signed<'a> {
    pub url: &'a str,
    pub secret: &'a str,
    pub event: &'a str,
    pub key: &'a str,
    pub body: &'a str,
    pub correlation_id: Option<&'a str>,
}

impl fmt::Debug for Signed<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Signed")
            .field("event", &self.event)
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

/// What the other side said. The body is what it answered, cut at what a use case may read.
#[derive(Clone, Debug)]
pub struct Answer {
    pub status: u16,
    pub body: String,
}

impl Answer {
    pub const fn successful(&self) -> bool {
        self.status >= 200 && self.status < 300
    }
}

/// Why there is no answer. Told without the address and without what anyone said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Silence {
    Unreachable,
    TimedOut,
    /// The address leads inside the platform's network, and nothing was sent.
    Forbidden,
}
