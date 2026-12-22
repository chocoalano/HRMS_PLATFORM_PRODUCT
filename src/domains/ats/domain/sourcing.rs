//! Where a requisition was published, and what the places candidates come from cost. Nothing is
//! sent anywhere: a person of the company writes down what they did.

use laravel::time::civil::Date;

use super::CandidateSource;

#[derive(Clone, Debug)]
pub struct ChannelPost {
    pub id: u64,
    pub requisition_id: u64,
    pub channel: String,
    pub link: Option<String>,
    pub posted_on: Date,
    pub created_by_sub: String,
}

#[derive(Clone, Debug)]
pub struct NewChannelPost {
    pub requisition_id: u64,
    pub channel: String,
    pub link: Option<String>,
    pub posted_on: Date,
    pub created_by_sub: String,
    pub client_key: Option<String>,
}

/// Rupiah spent on one source.
#[derive(Clone, Debug)]
pub struct SourceCost {
    pub id: u64,
    pub source: CandidateSource,
    pub amount: i64,
    pub spent_on: Date,
    pub note: String,
    pub recorded_by_sub: String,
}

#[derive(Clone, Debug)]
pub struct NewSourceCost {
    pub source: CandidateSource,
    pub amount: i64,
    pub spent_on: Date,
    pub note: String,
    pub recorded_by_sub: String,
    pub client_key: Option<String>,
}
