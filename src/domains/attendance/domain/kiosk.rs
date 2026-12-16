//! A tablet shared by the people who work at a site.

use laravel::time::Timestamp;

use super::{FacePolicy, FaceReference};

#[derive(Clone, Debug)]
pub struct Kiosk {
    /// 0 until it is kept.
    pub id: u64,
    pub name: String,
    pub site_id: u64,
    pub face_policy: FacePolicy,
    pub last_seen_at: Option<Timestamp>,
    pub archived: bool,
}

/// A face kept to check punches against, and who allowed it.
#[derive(Clone, Debug)]
pub struct StoredFace {
    pub employee_id: u64,
    pub provider: String,
    pub reference: FaceReference,
    pub consented_by_sub: String,
    pub enrolled_at: Timestamp,
}

/// How long a person's code for the kiosk is good, in seconds.
pub const CODE_SECONDS: i64 = 60;

/// What a kiosk is told who is there by.
#[derive(Clone, Copy, Debug)]
pub enum Identifier<'a> {
    /// The number their machine knows them by.
    Pin(&'a str),
    /// The code their phone shows.
    Code(&'a str),
}
