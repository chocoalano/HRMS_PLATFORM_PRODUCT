//! What people send to the use cases.

use crate::domains::performance::domain::{CycleDetails, Decimal, GoalDetails, GoalLevel, Level};

/// A new cycle. `client_key` is what the form was opened with.
#[derive(Clone, Debug)]
pub struct Creating {
    pub details: CycleDetails,
    pub client_key: Option<String>,
}

/// A new goal. An individual's is for `employee_id`, a department's for `department`.
#[derive(Clone, Debug)]
pub struct Drafting {
    pub level: GoalLevel,
    pub department: Option<String>,
    pub employee_id: Option<u64>,
    pub details: GoalDetails,
    pub client_key: Option<String>,
}

/// A file as it came in. What it is, the use case reads from the contents.
pub struct Upload {
    /// What the browser called it, which is not to be trusted.
    pub name: String,
    pub contents: Vec<u8>,
}

/// Progress on one goal.
pub struct Recording {
    pub note: String,
    /// Where each measure stands, by its id. Those left out stay as they are.
    pub values: Vec<(u64, Decimal)>,
    pub evidence: Option<Upload>,
    pub client_key: Option<String>,
}

/// What one reviewer writes of another. Never kept in the session, where it would name its writer.
pub const REVIEW_FIELDS: [&str; 2] = ["answers", "summary"];

/// What people write of each other in meetings and feedback, kept out of the session for the same
/// reason: it is stored encrypted, and nowhere else.
pub const CONVERSATION_FIELDS: [&str; 5] = [
    "agenda",
    "shared_notes",
    "private_notes",
    "action_text",
    "feedback_text",
];

/// Who calibrates, and which departments: `None` is every one.
pub struct Appointing {
    pub employee_id: u64,
    pub departments: Option<Vec<String>>,
}

/// What the committee decides of one person. `None` leaves what was computed, or what the manager
/// gave.
pub struct Adjusting {
    pub employee_id: u64,
    pub score: Option<Decimal>,
    pub potential: Option<Level>,
    pub reason: String,
    /// The revision the page was opened at.
    pub revision: u32,
}

/// A reason for a calibration and a person's answer to their result, kept encrypted and nowhere
/// else.
pub const RESULT_FIELDS: [&str; 2] = ["calibration_reason", "response_text"];
