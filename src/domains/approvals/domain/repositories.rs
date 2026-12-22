//! What the use cases read and write. Implementations are in the infrastructure layer.

use laravel::time::Timestamp;

use super::{Extra, NewRequest, Request, Rule, State, Subject, Terms, Turn};
use crate::shared::tenancy::TenantScope;

pub trait ApprovalRepository: Send + Sync {
    /// How each kind of request is answered, where the tenant has said.
    fn rules(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<(Subject, Rule)>>> + Send;

    /// Keeps the rule under the next version and returns that.
    fn save_rule(
        &self,
        scope: TenantScope,
        subject: Subject,
        levels: u8,
        extra: Extra,
        hours: Option<u16>,
        on_overdue: super::OnOverdue,
    ) -> impl Future<Output = laravel::Result<u32>> + Send;

    fn add(
        &self,
        scope: TenantScope,
        request: &NewRequest,
        turns: &[Turn],
        terms: Terms,
        first_due: Option<Timestamp>,
    ) -> impl Future<Output = laravel::Result<Request>> + Send;

    /// Sets when the turn that now begins is late.
    fn start_turn(
        &self,
        scope: TenantScope,
        request_id: u64,
        level: u8,
        due_at: Option<Timestamp>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn mark_reminded(
        &self,
        scope: TenantScope,
        request_id: u64,
        level: u8,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn mark_overdue(
        &self,
        scope: TenantScope,
        request_id: u64,
        level: u8,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Request>>> + Send;

    /// The requests of these rows of the owning domain.
    fn of(
        &self,
        scope: TenantScope,
        subject: Subject,
        subject_ids: &[u64],
    ) -> impl Future<Output = laravel::Result<Vec<Request>>> + Send;

    /// Every request made from this moment on, the oldest first.
    fn since(&self, scope: TenantScope, from: Timestamp) -> impl Future<Output = laravel::Result<Vec<Request>>> + Send;

    /// Every request still waiting, the longest waiting first.
    fn pending(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Request>>> + Send;

    /// Answers a turn; `false` when it already was.
    fn answer(
        &self,
        scope: TenantScope,
        request_id: u64,
        level: u8,
        approved: bool,
        by_sub: &str,
        note: Option<&str>,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Puts `title` in place of everything written about these rows of the owning domain: the title,
    /// the detail, the checks and the notes of whoever answered. Returns the requests' ids.
    fn redact(
        &self,
        scope: TenantScope,
        subject: Subject,
        subject_ids: &[u64],
        title: &str,
    ) -> impl Future<Output = laravel::Result<Vec<u64>>> + Send;

    /// Settles a waiting request; `false` when it was not waiting.
    fn settle(
        &self,
        scope: TenantScope,
        request_id: u64,
        state: State,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;
}
