//! What a use case needs from outside, and the set of ports it is handed.

use std::path::Path;

use serde_json::Value;

use crate::domains::lms::domain::repositories::{
    CertificateRepository, CourseRepository, EnrollmentRepository, QuizRepository,
};
use crate::domains::lms::domain::{AuditEntry, FileKind};
use crate::domains::organization::OrganizationPorts;
use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;

/// What is kept about a change, in the tenant's database. Call it in the transaction that makes the
/// change, so that neither is saved without the other.
pub trait Journal: Send + Sync {
    fn audit(
        &self,
        tenant: &Tenant,
        actor: Option<&User>,
        entry: AuditEntry,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Leaves an event for the rest of the platform.
    fn publish(
        &self,
        tenant: &Tenant,
        actor: Option<&User>,
        name: &'static str,
        subject: &str,
        payload: Value,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Lesson files, on the private disk. They are not sealed: they are course material, and a video has
/// to be read in parts to be played from anywhere in it.
pub trait Shelf: Send + Sync {
    /// What the file at `source` is, by its contents alone.
    fn inspect(&self, source: &Path) -> impl Future<Output = laravel::Result<Option<FileKind>>> + Send;

    /// Keeps a copy under a new name that says nothing of what it is, and returns where.
    fn keep(&self, tenant: &Tenant, source: &Path) -> impl Future<Output = laravel::Result<String>> + Send;

    fn remove(&self, path: &str) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// People's bells.
pub trait Team: Send + Sync {
    /// Leaves a notice in the account's bell, once for each `key`.
    fn notify(
        &self,
        tenant: &Tenant,
        user_id: u64,
        key: &str,
        title: &str,
        link: Option<&str>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The same notice for everyone who keeps learning, but for the accounts in `except`.
    fn notify_keepers(
        &self,
        tenant: &Tenant,
        except: &[u64],
        key: &str,
        title: &str,
        link: Option<&str>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Everything the use cases work through. The domain's root wires the real ones.
pub trait Ports: Send + Sync {
    type Courses: CourseRepository;
    type Enrollments: EnrollmentRepository;
    type Quizzes: QuizRepository;
    type Certificates: CertificateRepository;
    type Shelf: Shelf;
    type Team: Team;
    type Journal: Journal;

    fn courses(&self) -> &Self::Courses;
    fn enrollments(&self) -> &Self::Enrollments;
    fn quizzes(&self) -> &Self::Quizzes;
    fn certificates(&self) -> &Self::Certificates;
    fn shelf(&self) -> &Self::Shelf;
    fn team(&self) -> &Self::Team;
    fn journal(&self) -> &Self::Journal;
    fn organization(&self) -> &OrganizationPorts;
}
