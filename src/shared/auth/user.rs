use laravel::auth::{Authenticatable, RememberToken};
use laravel::hash::PasswordHash;
use laravel::model::model;
use laravel::time::Timestamp;

/// A person known to the SSO platform. HRMS never holds a password for them.
#[model(connection = "postgres")]
#[derive(Authenticatable)]
pub struct User {
    pub id: u64,
    pub sub: String,
    pub name: String,
    pub email: String,
    #[default]
    pub email_verified: bool,
    #[serde(skip)]
    pub password: Option<PasswordHash>,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    #[default]
    pub suspended: bool,
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
