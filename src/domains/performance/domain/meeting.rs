//! 1-on-1 meetings between a manager and a report, and what they agreed to do. A meeting stays with
//! the two it was held between, whoever the report's manager is later.

use laravel::prelude::Enum;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum MeetingStatus {
    Planned,
    Held,
    Cancelled,
}

impl MeetingStatus {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "planned" => Some(Self::Planned),
            "held" => Some(Self::Held),
            "cancelled" => Some(Self::Cancelled),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ActionStatus {
    Open,
    Done,
    Cancelled,
}

impl ActionStatus {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "open" => Some(Self::Open),
            "done" => Some(Self::Done),
            "cancelled" => Some(Self::Cancelled),
            _ => None,
        }
    }
}

/// Which of the two someone is in a meeting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Manager,
    Report,
}

/// What both of them may read and write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeetingContent {
    pub scheduled_on: Date,
    /// `HH:MM`, when they set an hour.
    pub scheduled_time: Option<String>,
    pub agenda: String,
    pub shared_notes: String,
}

#[derive(Clone, Debug)]
pub struct Meeting {
    pub id: u64,
    pub manager_employee_id: u64,
    pub report_employee_id: u64,
    /// The accounts of the two when the meeting was made.
    pub manager_sub: String,
    pub report_sub: String,
    pub content: MeetingContent,
    pub status: MeetingStatus,
    pub revision: u32,
}

impl Meeting {
    /// Which of the two this is, or `None` for anyone else. Both the employee record and the
    /// account must be those the meeting was made with.
    pub fn side_of(&self, sub: &str, employee_id: u64) -> Option<Side> {
        if employee_id == self.manager_employee_id && sub == self.manager_sub {
            return Some(Side::Manager);
        }

        (employee_id == self.report_employee_id && sub == self.report_sub).then_some(Side::Report)
    }

    pub const fn employee(&self, side: Side) -> u64 {
        match side {
            Side::Manager => self.manager_employee_id,
            Side::Report => self.report_employee_id,
        }
    }

    pub const fn counterpart(&self, side: Side) -> u64 {
        match side {
            Side::Manager => self.report_employee_id,
            Side::Report => self.manager_employee_id,
        }
    }

    pub fn sub_of(&self, side: Side) -> &str {
        match side {
            Side::Manager => &self.manager_sub,
            Side::Report => &self.report_sub,
        }
    }
}

#[derive(Clone, Debug)]
pub struct NewMeeting {
    pub manager_employee_id: u64,
    pub report_employee_id: u64,
    pub manager_sub: String,
    pub report_sub: String,
    pub content: MeetingContent,
    pub created_by_sub: String,
    pub client_key: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ActionItem {
    pub id: u64,
    pub meeting_id: u64,
    pub owner_employee_id: u64,
    pub title: String,
    pub due_on: Date,
    pub status: ActionStatus,
    pub created_on: Date,
    pub done_on: Option<Date>,
}

#[derive(Clone, Debug)]
pub struct NewActionItem {
    pub meeting_id: u64,
    pub owner_employee_id: u64,
    pub title: String,
    pub due_on: Date,
    pub created_on: Date,
    pub created_by_sub: String,
    pub client_key: Option<String>,
}

/// How old an action item is, for reports. What it says is not part of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionAge {
    pub owner_employee_id: u64,
    pub status: ActionStatus,
    pub created_on: Date,
    pub due_on: Date,
    pub done_on: Option<Date>,
}
