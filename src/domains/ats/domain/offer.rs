//! What a candidate is offered, version by version, and what became of each.

use laravel::prelude::Enum;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum OfferStatus {
    /// Being written, or turned down by an approver and waiting to be changed.
    Draft,
    PendingApproval,
    /// Pay above the requisition's maximum, agreed to and not yet sent.
    Approved,
    Sent,
    Accepted,
    Declined,
    Expired,
    Withdrawn,
    NoResponse,
}

impl OfferStatus {
    pub const ALL: [Self; 9] = [
        Self::Draft,
        Self::PendingApproval,
        Self::Approved,
        Self::Sent,
        Self::Accepted,
        Self::Declined,
        Self::Expired,
        Self::Withdrawn,
        Self::NoResponse,
    ];

    /// Whether it still stands. An application has at most one that does.
    pub const fn live(self) -> bool {
        matches!(
            self,
            Self::Draft | Self::PendingApproval | Self::Approved | Self::Sent | Self::Accepted
        )
    }
}

/// What is offered. Pay is gross rupiah a month.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfferTerms {
    pub job_title: String,
    pub salary: i64,
    pub start_date: Date,
    /// The last day the candidate may accept.
    pub expires_on: Date,
    /// The letter template of the company's.
    pub template_id: u64,
}

#[derive(Clone, Debug)]
pub struct Offer {
    pub id: u64,
    pub application_id: u64,
    pub version: u32,
    pub status: OfferStatus,
    pub terms: OfferTerms,
    /// The letter as it was sent; none before that.
    pub letter: Option<String>,
    pub provider: Option<String>,
    pub provider_reference: Option<String>,
    /// Set once it has been put to an approver, whatever they said.
    pub approval_request_id: Option<u64>,
    /// Why it was declined, unanswered or withdrawn.
    pub response_reason: Option<String>,
    pub created_by_sub: String,
    pub sent_by_sub: Option<String>,
    pub sent_at: Option<Timestamp>,
    pub responded_at: Option<Timestamp>,
    /// The day its sender was reminded that it is about to end.
    pub reminded_on: Option<Date>,
    pub created_at: Timestamp,
}

#[derive(Clone, Debug)]
pub struct NewOffer {
    pub application_id: u64,
    pub version: u32,
    pub terms: OfferTerms,
    pub client_key: Option<String>,
    pub created_by_sub: String,
}

/// What a change of status writes besides the status.
#[derive(Clone, Debug)]
pub enum OfferStamp {
    None,
    Submitted {
        approval_request_id: u64,
    },
    Sent {
        letter: String,
        provider: String,
        reference: String,
        by_sub: String,
        at: Timestamp,
    },
    /// What the candidate answered, or why it was withdrawn or ran out.
    Ended {
        at: Timestamp,
        reason: Option<String>,
    },
}
