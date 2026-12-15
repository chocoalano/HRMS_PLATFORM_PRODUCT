use laravel::prelude::Enum;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AccessStatus {
    Invited,
    /// The invitation did not go through.
    Failed,
    Revoking,
    Revoked,
    /// Access could not be taken away: they may still get in.
    RevokeFailed,
}

/// Where an employee's login at the platform stands. At most one per employee.
#[derive(Clone, Debug)]
pub struct LoginAccess {
    pub id: u64,
    pub employee_id: u64,
    pub email: String,
    /// Set while access is being taken away from an account.
    pub sub: Option<String>,
    pub status: AccessStatus,
    pub message: Option<String>,
}

/// What to keep of an employee's login.
#[derive(Clone, Debug)]
pub struct AccessChange {
    pub email: String,
    pub status: AccessStatus,
    pub message: Option<String>,
    pub sub: Option<String>,
}
