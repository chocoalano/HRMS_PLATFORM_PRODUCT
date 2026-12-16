//! What the use cases read and write. Implementations are in the infrastructure layer.

use laravel::time::Timestamp;
use laravel::time::civil::Date;

use super::{
    Assignment, Correction, CorrectionStatus, FacePolicy, Holiday, Hours, Kiosk, LogMapping, LogProfile, Machine,
    MachinePin, Punch, Push, Review, RosterEntry, Shift, ShiftDetails, Site, SiteDetails, StoredFace, Swap, SwapStatus,
};
use crate::shared::tenancy::TenantScope;

pub trait SiteRepository: Send + Sync {
    /// Makes changes to the tenant's sites and rosters take turns until the transaction ends.
    fn lock(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Every site, archived ones included, by name.
    fn sites(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Site>>> + Send;

    fn add(&self, scope: TenantScope, details: &SiteDetails) -> impl Future<Output = laravel::Result<Site>> + Send;

    fn update(
        &self,
        scope: TenantScope,
        id: u64,
        details: &SiteDetails,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn archive(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The addresses and ranges every site accepts besides its own, as typed.
    fn company_networks(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<String>> + Send;

    fn set_company_networks(
        &self,
        scope: TenantScope,
        addresses: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Every assignment, ended ones included, oldest first.
    fn assignments(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Assignment>>> + Send;

    fn assign(
        &self,
        scope: TenantScope,
        employee_id: u64,
        site_id: u64,
        flexible: bool,
        starts_on: Date,
    ) -> impl Future<Output = laravel::Result<Assignment>> + Send;

    /// Sets the last day an assignment holds. One before its first day holds no day at all.
    fn end(&self, scope: TenantScope, id: u64, last: Date) -> impl Future<Output = laravel::Result<()>> + Send;
}

pub trait RosterRepository: Send + Sync {
    /// Every shift, archived ones included, by the hour it starts.
    fn shifts(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Shift>>> + Send;

    fn add_shift(
        &self,
        scope: TenantScope,
        details: &ShiftDetails,
    ) -> impl Future<Output = laravel::Result<Shift>> + Send;

    fn update_shift(
        &self,
        scope: TenantScope,
        id: u64,
        details: &ShiftDetails,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn archive_shift(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Everyone's entries from `from` to `to`, both included, by day and starting hour.
    fn entries(
        &self,
        scope: TenantScope,
        from: Date,
        to: Date,
    ) -> impl Future<Output = laravel::Result<Vec<RosterEntry>>> + Send;

    /// One person's entries from `from` to `to`, both included, by day and starting hour.
    fn entries_of(
        &self,
        scope: TenantScope,
        employee_id: u64,
        from: Date,
        to: Date,
    ) -> impl Future<Output = laravel::Result<Vec<RosterEntry>>> + Send;

    fn entry(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<RosterEntry>>> + Send;

    /// A day off when no shift is given.
    fn add_entry(
        &self,
        scope: TenantScope,
        employee_id: u64,
        work_date: Date,
        shift: Option<(u64, Hours)>,
    ) -> impl Future<Output = laravel::Result<RosterEntry>> + Send;

    fn remove_entry(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    fn mark_alerted(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Hands an entry, with its shift and hours, to someone else.
    fn reassign(
        &self,
        scope: TenantScope,
        id: u64,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

pub trait MachineRepository: Send + Sync {
    /// Every machine, retired ones included, by name.
    fn machines(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Machine>>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Machine>>> + Send;

    fn add(&self, scope: TenantScope, machine: Machine) -> impl Future<Output = laravel::Result<Machine>> + Send;

    fn archive(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Records that the machine, or its adapter, was just heard from.
    fn seen(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Changes how a machine sends on its own, or stops it from doing so.
    fn set_push(
        &self,
        scope: TenantScope,
        id: u64,
        push: Option<&Push>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Keeps how far the machine has been heard and the numbers it sent that are nobody's.
    fn heard(
        &self,
        scope: TenantScope,
        id: u64,
        stamp: Option<&str>,
        unknown_pins: &[String],
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn clock_set(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Forgets how far the machine was heard and asks it for its log again, or says it was told.
    fn resend(&self, scope: TenantScope, id: u64, asked: bool) -> impl Future<Output = laravel::Result<()>> + Send;

    fn pins(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<MachinePin>>> + Send;

    /// Replaces the person's PIN, or removes it.
    fn set_pin(
        &self,
        scope: TenantScope,
        employee_id: u64,
        pin: Option<&str>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Every saved export layout, by name.
    fn profiles(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<LogProfile>>> + Send;

    /// Keeps a layout under the name, in place of the one already there.
    fn save_profile(
        &self,
        scope: TenantScope,
        name: &str,
        mapping: &LogMapping,
    ) -> impl Future<Output = laravel::Result<LogProfile>> + Send;

    /// False when there was none.
    fn remove_profile(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<bool>> + Send;
}

pub trait SwapRepository: Send + Sync {
    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Swap>>> + Send;

    fn add(&self, scope: TenantScope, swap: Swap) -> impl Future<Output = laravel::Result<Swap>> + Send;

    /// Those one person asked for or was asked to join, newest first.
    fn of(&self, scope: TenantScope, employee_id: u64) -> impl Future<Output = laravel::Result<Vec<Swap>>> + Send;

    /// Those still waiting for the colleague or for a decision, oldest first.
    fn open(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Swap>>> + Send;

    /// Moves one still in `from` on to `to`. False when it is no longer there.
    fn settle(
        &self,
        scope: TenantScope,
        id: u64,
        from: SwapStatus,
        to: SwapStatus,
        by_sub: &str,
        note: Option<&str>,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;
}

pub trait CalendarRepository: Send + Sync {
    /// The working week the tenant chose, if it has.
    fn week_days(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Option<u8>>> + Send;

    fn save_week_days(&self, scope: TenantScope, days: u8) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The holidays from `from` to `to`, both included, by day.
    fn holidays(
        &self,
        scope: TenantScope,
        from: Date,
        to: Date,
    ) -> impl Future<Output = laravel::Result<Vec<Holiday>>> + Send;

    /// `None` when the day already has one.
    fn add_holiday(
        &self,
        scope: TenantScope,
        day: Date,
        name: &str,
    ) -> impl Future<Output = laravel::Result<Option<Holiday>>> + Send;

    /// The one removed, if it was there.
    fn remove_holiday(
        &self,
        scope: TenantScope,
        id: u64,
    ) -> impl Future<Output = laravel::Result<Option<Holiday>>> + Send;
}

pub trait PunchRepository: Send + Sync {
    /// Whether the person has ever punched.
    fn has_any(&self, scope: TenantScope, employee_id: u64) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Punches made before `before` whose selfie is still kept.
    fn with_selfie_before(
        &self,
        scope: TenantScope,
        before: Timestamp,
    ) -> impl Future<Output = laravel::Result<Vec<Punch>>> + Send;

    /// Records that the punch's selfie is gone.
    fn selfie_removed(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Punches that count for a day before `day`.
    fn dated_before(&self, scope: TenantScope, day: Date) -> impl Future<Output = laravel::Result<Vec<Punch>>> + Send;

    fn remove_dated_before(&self, scope: TenantScope, day: Date) -> impl Future<Output = laravel::Result<()>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Punch>>> + Send;

    /// Everyone's punches still waiting to be looked at, oldest first.
    fn pending(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Punch>>> + Send;

    /// Decides one still waiting. False when it no longer waits.
    fn review(
        &self,
        scope: TenantScope,
        id: u64,
        review: Review,
        by_sub: &str,
        note: Option<&str>,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Stops one waiting for review without anyone having decided it. False when it no longer waits.
    fn release(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Makes one person's punches take turns until the transaction ends.
    fn lock(&self, scope: TenantScope, employee_id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    fn by_key(
        &self,
        scope: TenantScope,
        employee_id: u64,
        client_key: &str,
    ) -> impl Future<Output = laravel::Result<Option<Punch>>> + Send;

    fn add(&self, scope: TenantScope, punch: Punch) -> impl Future<Output = laravel::Result<Punch>> + Send;

    /// One person's punches counting for the days from `from` to `to`, oldest first.
    fn of(
        &self,
        scope: TenantScope,
        employee_id: u64,
        from: Date,
        to: Date,
    ) -> impl Future<Output = laravel::Result<Vec<Punch>>> + Send;

    /// Everyone's punches counting for the days from `from` to `to`, oldest first.
    fn between(
        &self,
        scope: TenantScope,
        from: Date,
        to: Date,
    ) -> impl Future<Output = laravel::Result<Vec<Punch>>> + Send;
}

pub trait CorrectionRepository: Send + Sync {
    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Correction>>> + Send;

    fn add(
        &self,
        scope: TenantScope,
        correction: Correction,
    ) -> impl Future<Output = laravel::Result<Correction>> + Send;

    /// One person's corrections of the days from `from` to `to`, whatever their state, oldest first.
    fn of(
        &self,
        scope: TenantScope,
        employee_id: u64,
        from: Date,
        to: Date,
    ) -> impl Future<Output = laravel::Result<Vec<Correction>>> + Send;

    /// Everyone's corrections of the days from `from` to `to`, oldest first.
    fn between(
        &self,
        scope: TenantScope,
        from: Date,
        to: Date,
    ) -> impl Future<Output = laravel::Result<Vec<Correction>>> + Send;

    fn pending(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Correction>>> + Send;

    /// Decided ones made before `before` whose evidence is still kept.
    fn with_evidence_before(
        &self,
        scope: TenantScope,
        before: Timestamp,
    ) -> impl Future<Output = laravel::Result<Vec<Correction>>> + Send;

    fn evidence_removed(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Decides one still waiting. False when it no longer waits.
    fn decide(
        &self,
        scope: TenantScope,
        id: u64,
        status: CorrectionStatus,
        by_sub: &str,
        note: Option<&str>,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;
}

pub trait KioskRepository: Send + Sync {
    /// Every kiosk, retired ones included, by name.
    fn kiosks(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Kiosk>>> + Send;

    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Kiosk>>> + Send;

    fn add(
        &self,
        scope: TenantScope,
        name: &str,
        site_id: u64,
        policy: FacePolicy,
    ) -> impl Future<Output = laravel::Result<Kiosk>> + Send;

    fn change(
        &self,
        scope: TenantScope,
        id: u64,
        name: &str,
        policy: FacePolicy,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn archive(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Records that the kiosk was just heard from.
    fn seen(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;
}

pub trait FaceRepository: Send + Sync {
    /// Every face kept, by when it was enrolled.
    fn all(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<StoredFace>>> + Send;

    fn of(
        &self,
        scope: TenantScope,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Option<StoredFace>>> + Send;

    /// Keeps the face, in place of the one kept for the person before.
    fn keep(&self, scope: TenantScope, face: &StoredFace) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Whether there was one to remove.
    fn remove(&self, scope: TenantScope, employee_id: u64) -> impl Future<Output = laravel::Result<bool>> + Send;
}
