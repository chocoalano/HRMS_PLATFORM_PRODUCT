//! What the use cases read and write. Implementations are in the infrastructure layer.

use std::collections::HashMap;

use super::anomaly::{Finding, Hit, RawGrant, RawSample, Status};
use super::certification::Certification;
use super::export::{Grant, NewGrant, Verdict};
use super::export_log::{Query, RequestRow, TrailRow};
use super::governance::{Correction, Hold, NewCorrection, NewHold, Retention};
use super::metrics::MetricKey;
use super::report::{NewReport, Report, ReportSpec, Visibility};
use super::run::{NewRun, Outcome, Run};
use super::settings::{AccessWatch, Settings};
use super::taxonomy::Category;
use super::trail::{Directory, Raw, RawHop, TrailFilter};
use crate::shared::tenancy::TenantScope;

pub trait CertificationRepository: Send + Sync {
    /// Takes the tenant's turn at the catalog until the transaction ends.
    fn lock(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<()>> + Send;

    /// What the tenant decided about each metric the code still has; a row of one it dropped is left out.
    fn all(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Certification>>> + Send;

    fn find(
        &self,
        scope: TenantScope,
        key: MetricKey,
    ) -> impl Future<Output = laravel::Result<Option<Certification>>> + Send;

    /// Writes the metric's one row, over the one it had.
    fn save(&self, scope: TenantScope, row: &Certification) -> impl Future<Output = laravel::Result<()>> + Send;
}

pub trait SettingsRepository: Send + Sync {
    /// The tenant's settings; the code's until they were saved.
    fn get(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Settings>> + Send;

    fn save(&self, scope: TenantScope, settings: &Settings) -> impl Future<Output = laravel::Result<()>> + Send;

    /// What the tenant set for watching access: the numbers of its anomaly rules, each within its limits,
    /// and its working day for exports; the code's where it set none.
    fn watch(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<AccessWatch>> + Send;

    fn save_watch(&self, scope: TenantScope, watch: &AccessWatch) -> impl Future<Output = laravel::Result<()>> + Send;
}

pub trait ReportRepository: Send + Sync {
    /// Takes the tenant's turn at its reports until the transaction ends.
    fn lock(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The reports the person may open, each at its latest version, the newest first. Archived ones
    /// only when asked for.
    fn visible_to(
        &self,
        scope: TenantScope,
        sub: &str,
        archived: bool,
    ) -> impl Future<Output = laravel::Result<Vec<Report>>> + Send;

    /// The report the public id names, at its latest version, whoever it belongs to.
    fn find(&self, scope: TenantScope, public_id: &str)
    -> impl Future<Output = laravel::Result<Option<Report>>> + Send;

    /// The report at one of its versions.
    fn find_version(
        &self,
        scope: TenantScope,
        public_id: &str,
        version: u32,
    ) -> impl Future<Output = laravel::Result<Option<Report>>> + Send;

    /// The report of this definition (the tenant's own number) at one of its versions; a run points at
    /// that.
    fn find_by_definition(
        &self,
        scope: TenantScope,
        definition_id: u64,
        version: u32,
    ) -> impl Future<Output = laravel::Result<Option<Report>>> + Send;

    /// A private report at its first version.
    fn create(&self, scope: TenantScope, new: NewReport) -> impl Future<Output = laravel::Result<Report>> + Send;

    /// The next version of the report; the ones before it are not touched.
    fn add_version(
        &self,
        scope: TenantScope,
        definition_id: u64,
        spec: &ReportSpec,
        created_by_sub: &str,
    ) -> impl Future<Output = laravel::Result<Report>> + Send;

    fn rename(
        &self,
        scope: TenantScope,
        definition_id: u64,
        name: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn set_visibility(
        &self,
        scope: TenantScope,
        definition_id: u64,
        visibility: Visibility,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn archive(&self, scope: TenantScope, definition_id: u64) -> impl Future<Output = laravel::Result<()>> + Send;
}

pub trait RunRepository: Send + Sync {
    /// Starts a run: queued, or already over when it comes with its outcome (a preview).
    fn create(&self, scope: TenantScope, new: NewRun) -> impl Future<Output = laravel::Result<Run>> + Send;

    /// The run the public id names, of the report, whoever asked for it.
    fn find(
        &self,
        scope: TenantScope,
        definition_id: u64,
        public_id: &str,
    ) -> impl Future<Output = laravel::Result<Option<Run>>> + Send;

    fn by_public_id(
        &self,
        scope: TenantScope,
        public_id: &str,
    ) -> impl Future<Output = laravel::Result<Option<Run>>> + Send;

    /// The runs of the report that this person asked for (previews left out), the newest first, no more
    /// than `limit`.
    fn of_asker(
        &self,
        scope: TenantScope,
        definition_id: u64,
        sub: &str,
        limit: u32,
    ) -> impl Future<Output = laravel::Result<Vec<Run>>> + Send;

    /// Takes a queued run for work, with the row held until the transaction ends, and marks it
    /// running. `None` when it is not queued any more: someone has it, or it is done.
    fn claim(&self, scope: TenantScope, public_id: &str) -> impl Future<Output = laravel::Result<Option<Run>>> + Send;

    /// Writes how the run ended.
    fn finish(
        &self,
        scope: TenantScope,
        run_id: u64,
        outcome: &Outcome,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The runs whose file is past its time, and has not been removed.
    fn due_for_purge(
        &self,
        scope: TenantScope,
        now: laravel::time::Timestamp,
    ) -> impl Future<Output = laravel::Result<Vec<Run>>> + Send;

    /// Marks the run expired and forgets where its file was.
    fn expire(&self, scope: TenantScope, run_id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The runs that are queued or running and have not moved since `before`, the oldest first.
    fn stale(
        &self,
        scope: TenantScope,
        before: laravel::time::Timestamp,
    ) -> impl Future<Output = laravel::Result<Vec<Run>>> + Send;

    /// The run, held until the transaction ends, if it is still queued or running and still has not
    /// moved since `before`; `None` when it has been taken up or ended in the meantime.
    fn hold_stale(
        &self,
        scope: TenantScope,
        run_id: u64,
        before: laravel::time::Timestamp,
    ) -> impl Future<Output = laravel::Result<Option<Run>>> + Send;
}

/// The grants to take a report's file, among the requests for exports. Only the rows that are of a
/// report: the file of identity numbers has its own, and neither reads the other's.
pub trait GrantRepository: Send + Sync {
    fn add(&self, scope: TenantScope, new: NewGrant) -> impl Future<Output = laravel::Result<Grant>> + Send;

    /// The grant of this number, whoever it belongs to.
    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Grant>>> + Send;

    /// The grants of one run (the tenant's own number of it), the newest first.
    fn of_run(&self, scope: TenantScope, run_id: u64) -> impl Future<Output = laravel::Result<Vec<Grant>>> + Send;

    /// The grants that wait for a decision, the oldest first, each with the public id of its run.
    fn waiting(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<(Grant, String)>>> + Send;

    /// The grants that were approved and can still be taken: not taken back, not used up, not past
    /// their time at `now`; the oldest first, each with the public id of its run.
    fn standing(
        &self,
        scope: TenantScope,
        now: laravel::time::Timestamp,
    ) -> impl Future<Output = laravel::Result<Vec<(Grant, String)>>> + Send;

    /// Writes the decision of a grant that still waits for one; `false` when it did not.
    fn decide(
        &self,
        scope: TenantScope,
        id: u64,
        by_sub: &str,
        verdict: Verdict,
        expires_at: Option<laravel::time::Timestamp>,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Takes the grant back, if it was not taken back and not used up; `false` when it was.
    fn revoke(
        &self,
        scope: TenantScope,
        id: u64,
        now: laravel::time::Timestamp,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Counts one download against the grant, if it is approved, not taken back, not used up and not
    /// past its time, in one statement so that two at once are not both let through; `false` when it
    /// was not.
    fn claim_download(
        &self,
        scope: TenantScope,
        id: u64,
        now: laravel::time::Timestamp,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Notes that those who watch were told of this grant.
    fn mark_alerted(
        &self,
        scope: TenantScope,
        id: u64,
        now: laravel::time::Timestamp,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// What the log of exports reads: the requests for exports of both kinds, and the trail. Reading only.
pub trait AuditReader: Send + Sync {
    /// The requests for exports, identity and report, the newest first.
    fn requests(
        &self,
        scope: TenantScope,
        query: &Query,
    ) -> impl Future<Output = laravel::Result<Vec<RequestRow>>> + Send;

    /// The rows of the trail whose action is one of `actions`, the newest first.
    fn taken(
        &self,
        scope: TenantScope,
        actions: &[&str],
        query: &Query,
    ) -> impl Future<Output = laravel::Result<Vec<TrailRow>>> + Send;

    /// The rows of the trail that fit the filter, the newest first, no more than `filter.bounded()`.
    fn search(
        &self,
        scope: TenantScope,
        filter: &TrailFilter,
    ) -> impl Future<Output = laravel::Result<Vec<Raw>>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Raw>>> + Send;

    /// The events and deliveries of one correlation id, the oldest first.
    fn hops(
        &self,
        scope: TenantScope,
        correlation_id: &str,
    ) -> impl Future<Output = laravel::Result<Vec<RawHop>>> + Send;

    /// The names of these accounts and employees.
    fn directory(
        &self,
        scope: TenantScope,
        accounts: &[String],
        employees: &[u64],
    ) -> impl Future<Output = laravel::Result<Directory>> + Send;
}

/// What keeps the trail: the rules of retention, the legal holds, and the notes beside rows. Nothing
/// in it removes a row of the trail.
pub trait GovernanceRepository: Send + Sync {
    /// Takes the tenant's turn at governing the trail until the transaction ends.
    fn lock(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<()>> + Send;

    fn rules(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Retention>>> + Send;

    /// Writes the category's one rule, over the one it had.
    fn save_rule(
        &self,
        scope: TenantScope,
        category: Category,
        years: u32,
        by_sub: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The holds, the newest first; the released ones only when asked for.
    fn holds(&self, scope: TenantScope, released: bool) -> impl Future<Output = laravel::Result<Vec<Hold>>> + Send;

    fn find_hold(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Hold>>> + Send;

    fn add_hold(&self, scope: TenantScope, new: NewHold) -> impl Future<Output = laravel::Result<Hold>> + Send;

    /// Releases a hold that is in force; `false` when it was not.
    fn release_hold(
        &self,
        scope: TenantScope,
        id: u64,
        by_sub: &str,
        reason: &str,
        at: laravel::time::Timestamp,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// The notes beside these rows, the oldest first.
    fn corrections_of(
        &self,
        scope: TenantScope,
        event_ids: &[u64],
    ) -> impl Future<Output = laravel::Result<Vec<Correction>>> + Send;

    fn add_correction(
        &self,
        scope: TenantScope,
        new: NewCorrection,
    ) -> impl Future<Output = laravel::Result<Correction>> + Send;

    /// How many rows of these actions, written more than `years` before `as_of` and under no hold in
    /// force, there are for each month. It counts; it removes nothing.
    fn disposable(
        &self,
        scope: TenantScope,
        actions: &[&str],
        years: u32,
        as_of: laravel::time::Timestamp,
    ) -> impl Future<Output = laravel::Result<Vec<(String, u64)>>> + Send;
}

/// What the detection of unusual access reads and keeps. It reads the trail and never writes it.
pub trait AnomalyRepository: Send + Sync {
    /// The rows of the trail of these actions written from `from` up to, not including, `until`, oldest
    /// first, at most `limit`. The tenant's own, found by the index of actions and a bound on the id.
    fn samples(
        &self,
        scope: TenantScope,
        actions: &[&str],
        from: laravel::time::Timestamp,
        until: laravel::time::Timestamp,
        limit: u32,
    ) -> impl Future<Output = laravel::Result<Vec<RawSample>>> + Send;

    /// The id of the first row of these actions each of these people ever wrote.
    fn first_of(
        &self,
        scope: TenantScope,
        subs: &[String],
        actions: &[&str],
    ) -> impl Future<Output = laravel::Result<HashMap<String, u64>>> + Send;

    /// The changes of access of these accounts, the latest first.
    fn grants_of(
        &self,
        scope: TenantScope,
        user_ids: &[u64],
    ) -> impl Future<Output = laravel::Result<Vec<RawGrant>>> + Send;

    /// Keeps what a rule found, once for each rule, person and window; `None` when it was kept before.
    /// Call it in the transaction that tells those who watch.
    fn record(&self, scope: TenantScope, hit: &Hit) -> impl Future<Output = laravel::Result<Option<Finding>>> + Send;

    fn find(
        &self,
        scope: TenantScope,
        public_id: &str,
    ) -> impl Future<Output = laravel::Result<Option<Finding>>> + Send;

    /// The findings, the newest window first, of one status or of all.
    fn list(
        &self,
        scope: TenantScope,
        status: Option<Status>,
        limit: u32,
    ) -> impl Future<Output = laravel::Result<Vec<Finding>>> + Send;

    /// Writes how an open finding was dealt with; `false` when it was not open.
    fn decide(
        &self,
        scope: TenantScope,
        id: u64,
        status: Status,
        by_sub: &str,
        note: &str,
        at: laravel::time::Timestamp,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;
}
