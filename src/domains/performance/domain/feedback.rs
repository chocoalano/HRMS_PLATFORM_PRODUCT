//! Feedback and kudos. Who may read one is decided by the class it was written in.

use laravel::prelude::Enum;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    /// The person it is about, and nobody else: not their manager, not HR.
    Recipient,
    /// The person and whoever their manager is today.
    Manager,
    /// Kudos, on the wall for the whole company.
    Company,
}

impl Visibility {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "recipient" => Some(Self::Recipient),
            "manager" => Some(Self::Manager),
            "company" => Some(Self::Company),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Feedback {
    pub id: u64,
    pub author_employee_id: u64,
    pub author_sub: String,
    pub recipient_employee_id: u64,
    /// The account it was written for.
    pub recipient_sub: String,
    pub visibility: Visibility,
    pub body: String,
    pub given_on: Date,
}

#[derive(Clone, Debug)]
pub struct NewFeedback {
    pub author_employee_id: u64,
    pub author_sub: String,
    pub recipient_employee_id: u64,
    pub recipient_sub: String,
    pub visibility: Visibility,
    pub body: String,
    pub given_on: Date,
    pub client_key: Option<String>,
}
