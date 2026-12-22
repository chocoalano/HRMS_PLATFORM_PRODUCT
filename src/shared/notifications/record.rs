use laravel::model::model;
use laravel::time::Timestamp;

/// One thing waiting in a person's bell.
#[model(table = "notifications")]
pub struct InAppNotification {
    pub id: u64,
    pub tenant_id: u64,
    /// The platform's id of the person it waits for.
    pub user_sub: String,
    /// What it is about: the same thing is told once.
    pub key: String,
    pub title: String,
    pub link: Option<String>,
    pub read_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// What becomes of one notice on one channel.
#[model(table = "notification_deliveries")]
pub struct Delivery {
    pub id: u64,
    pub tenant_id: u64,
    pub notification_id: u64,
    pub channel: String,
    /// `queued`, `sent`, `failed`, `suppressed`, or `discarded` by a person.
    pub status: String,
    pub attempts: i32,
    pub next_attempt_at: Option<Timestamp>,
    /// Why it has not gone.
    pub last_error: Option<String>,
    pub sent_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Whether a person wants email. No row means they do.
#[model]
pub struct NotificationPreference {
    pub id: u64,
    pub tenant_id: u64,
    pub user_sub: String,
    pub email: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// What a company emails. No row means the usual kinds and no closing text.
#[model]
pub struct NotificationSetting {
    pub id: u64,
    pub tenant_id: u64,
    /// A JSON list of kinds.
    pub email_kinds: String,
    pub closing: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// How long one of the other approval queues may wait. No row means there is no limit.
#[model]
pub struct ApprovalLimit {
    pub id: u64,
    pub tenant_id: u64,
    pub queue: String,
    pub hours: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// How one kind of notice is worded. No row means as it comes, and not marked.
#[model]
pub struct NotificationTemplate {
    pub id: u64,
    pub tenant_id: u64,
    pub kind: String,
    pub important: bool,
    pub subject: Option<String>,
    pub intro: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
