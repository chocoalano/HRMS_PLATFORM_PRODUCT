//! What the use cases read and write. PostgreSQL implements these in `infrastructure`.

use laravel::time::Timestamp;
use laravel::time::civil::Date;

use super::{Announcement, Attached, NewAnnouncement, Receipt, Vote};
use super::{
    Approval, Branch, Delegation, Department, DepartmentDetails, NewDelegation, NewLine, Position, PositionDetails,
    ReportingLine,
};
use crate::shared::tenancy::TenantScope;
use crate::shared::tenancy::zone::TenantZone;

/// The companies and branches the platform keeps in the tenant's database.
pub trait PlaceRepository: Send + Sync {
    /// The branches of companies still in use, by company and then name.
    fn branches(&self) -> impl Future<Output = laravel::Result<Vec<Branch>>> + Send;
}

/// Departments and positions.
pub trait StructureRepository: Send + Sync {
    /// Makes changes to the tenant's structure take turns until the transaction ends.
    fn lock(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Every department, archived ones included, by name.
    fn departments(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Department>>> + Send;

    fn add_department(
        &self,
        scope: TenantScope,
        details: &DepartmentDetails,
    ) -> impl Future<Output = laravel::Result<Department>> + Send;

    fn update_department(
        &self,
        scope: TenantScope,
        id: u64,
        details: &DepartmentDetails,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn archive_department(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Every position, archived ones included, by level from the top and then title.
    fn positions(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Position>>> + Send;

    fn add_position(
        &self,
        scope: TenantScope,
        details: &PositionDetails,
    ) -> impl Future<Output = laravel::Result<Position>> + Send;

    fn update_position(
        &self,
        scope: TenantScope,
        id: u64,
        details: &PositionDetails,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn archive_position(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Reporting lines and delegations. They change under the structure's lock.
pub trait ReportingRepository: Send + Sync {
    /// Every line, pending and rejected ones included, by the day it starts.
    fn lines(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<ReportingLine>>> + Send;

    fn add_line(
        &self,
        scope: TenantScope,
        line: &NewLine,
        recorded_by: &str,
        prorate: bool,
    ) -> impl Future<Output = laravel::Result<ReportingLine>> + Send;

    /// Records the decision on a pending line and, when approved, the last day it holds.
    fn decide_line(
        &self,
        scope: TenantScope,
        id: u64,
        approval: Approval,
        until: Option<Date>,
        decided_by: &str,
        note: Option<&str>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Sets the last day an approved line holds; none when it holds on.
    fn set_until(
        &self,
        scope: TenantScope,
        id: u64,
        last: Option<Date>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn delegations(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Delegation>>> + Send;

    fn add_delegation(
        &self,
        scope: TenantScope,
        delegation: &NewDelegation,
        created_by: &str,
    ) -> impl Future<Output = laravel::Result<Delegation>> + Send;

    fn revoke_delegation(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Announcements and who opened them.
pub trait AnnouncementRepository: Send + Sync {
    /// Every one, drafts and withdrawn ones included, the latest first.
    fn all(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Announcement>>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Announcement>>> + Send;

    /// Keeps a draft.
    fn add(
        &self,
        scope: TenantScope,
        content: &NewAnnouncement,
        attachment: Option<&Attached>,
        publish_at: Option<Timestamp>,
        by: &str,
    ) -> impl Future<Output = laravel::Result<Announcement>> + Send;

    fn change(
        &self,
        scope: TenantScope,
        id: u64,
        content: &NewAnnouncement,
        attachment: Option<&Attached>,
        publish_at: Option<Timestamp>,
        version: u32,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn publish(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Moves those addressed to a department to its new name. Not a new version: nothing they say
    /// has changed.
    fn rename_department(
        &self,
        scope: TenantScope,
        from: &str,
        to: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn withdraw(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Who opened which version, the first first.
    fn receipts(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Receipt>>> + Send;

    /// Keeps that the employee opened the version; once is enough.
    fn record_read(
        &self,
        scope: TenantScope,
        id: u64,
        employee_id: u64,
        version: u32,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn votes(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Vote>>> + Send;

    /// Keeps the employee's answer, in place of any they gave before.
    fn record_vote(
        &self,
        scope: TenantScope,
        id: u64,
        employee_id: u64,
        choice: usize,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// The time zone a company's calendar days are read by.
pub trait TimeZoneRepository: Send + Sync {
    /// What the tenant chose, or the product's zone while it has not.
    fn current(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<TenantZone>> + Send;

    fn save(&self, scope: TenantScope, zone: &TenantZone) -> impl Future<Output = laravel::Result<()>> + Send;
}
