//! Attendance: where and when people work, and whether they were there.
//!
//! This is the domain's public contract, and where its ports are wired to what serves them. It
//! reaches the organization only through that domain's root.

// The folders below are declared here, so that they hold only what the architecture draws.

/// HTTP: parse and authorize, call a use case, answer.
pub mod delivery {
    pub mod http {
        pub mod handlers;
        pub mod requests;
        pub mod responses;
    }
}

mod application {
    pub mod commands;
    pub mod jobs;
    pub mod ports;

    pub mod services {
        pub mod machine_punches;
        pub mod manage_calendar;
        pub mod manage_roster;
        pub mod manage_shifts;
        pub mod manage_sites;
        pub mod purge_old;
        pub mod purge_selfies;
        pub mod record_punch;
        pub mod report_attendance;
        pub mod review_requests;
        pub mod send_alerts;
        pub mod swap_shifts;
    }
}

mod domain {
    mod calendar;
    mod correction;
    mod day;
    pub mod errors;
    mod events;
    mod machine;
    pub mod policies;
    mod punch;
    pub mod repositories;
    mod shift;
    mod site;
    mod swap;

    pub use calendar::{DayKind, Holiday, WEEK_DAYS, WorkCalendar, day_kind};
    pub use correction::{CORRECTION_DAYS, Correction, CorrectionStatus, corrected, correction_times};
    pub use day::{Away, Punched, Session, SessionStatus, Target, evaluate, excuse, still_open, target_for_in};
    pub use errors::{
        CalendarRefusal, CorrectionRefusal, DecisionRefusal, MachineRefusal, PunchRefusal, RosterRefusal, ShiftRefusal,
        SiteRefusal, SwapRefusal,
    };
    pub use events::{AuditAction, AuditEntry, CLOCKED_IN, CLOCKED_OUT, CORRECTION_APPROVED, EXCEPTION};
    pub use machine::{LOG_DAYS, Machine, MachinePin, Reading, ReadingFault, direction_of, parse_log};
    pub use policies::{Reviewer, may_decide, reviews};
    pub use punch::{Direction, LOW_ACCURACY_M, Punch, Review, Source, judge, kept_time};
    pub use shift::{Hours, RosterEntry, Shift, ShiftDetails, clock_of, minute_of};
    pub use site::{Assignment, Point, Site, SiteDetails, Zone, distance_m};
    pub use swap::{Swap, SwapSide, SwapStatus};
}

mod infrastructure {
    pub mod mappers;
    pub mod platform_outreach;
    pub mod postgres_calendar_repository;
    pub mod postgres_correction_repository;
    pub mod postgres_machine_repository;
    pub mod postgres_punch_repository;
    pub mod postgres_roster_repository;
    pub mod postgres_site_repository;
    pub mod postgres_swap_repository;
    pub mod private_files;
    pub mod records;
    pub mod registered_time_off;
    pub mod tenant_journal;
}

use infrastructure::platform_outreach::PlatformOutreach;
use infrastructure::postgres_calendar_repository::PostgresCalendarRepository;
use infrastructure::postgres_correction_repository::PostgresCorrectionRepository;
use infrastructure::postgres_machine_repository::PostgresMachineRepository;
use infrastructure::postgres_punch_repository::PostgresPunchRepository;
use infrastructure::postgres_roster_repository::PostgresRosterRepository;
use infrastructure::postgres_site_repository::PostgresSiteRepository;
use infrastructure::postgres_swap_repository::PostgresSwapRepository;
use infrastructure::private_files::SealedFiles;
use infrastructure::registered_time_off::RegisteredTimeOff;
use infrastructure::tenant_journal::TenantJournal;

use crate::domains::organization::OrganizationPorts;

pub use application::commands::{ClockCommand, CorrectionCommand, Evidence, FillRoster};
pub use application::ports::{Journal, Outreach, Ports, PrivateFiles, TimeOff};
pub use application::services::{
    machine_punches, manage_calendar, manage_roster, manage_shifts, manage_sites, purge_old, record_punch,
    report_attendance, review_requests, swap_shifts,
};
pub use domain::repositories::{
    CalendarRepository, CorrectionRepository, MachineRepository, PunchRepository, RosterRepository, SiteRepository,
    SwapRepository,
};
pub use domain::{
    Assignment, Away, Correction, CorrectionRefusal, CorrectionStatus, DecisionRefusal, Direction, Hours, Point, Punch,
    PunchRefusal, Punched, Review, Reviewer, RosterEntry, RosterRefusal, Session, SessionStatus, Shift, ShiftDetails,
    ShiftRefusal, Site, SiteDetails, SiteRefusal, Source, Swap, SwapRefusal, SwapSide, SwapStatus, Zone, clock_of,
    distance_m, evaluate, excuse, minute_of,
};
pub use domain::{CalendarRefusal, DayKind, Holiday, WEEK_DAYS, WorkCalendar, day_kind};
pub use domain::{Machine, MachinePin, MachineRefusal, Reading, ReadingFault, direction_of, parse_log};

/// The tables, for tests that set rows up. The application goes through the repositories.
#[cfg(test)]
pub mod records {
    pub use super::infrastructure::records::{
        AttendanceCorrection, AttendanceSite, Punch, RosterEntry, SiteAssignment,
    };
}

/// The ports the use cases work through: the tenant's database and the organization's.
pub fn ports() -> impl Ports {
    Wired {
        sites: PostgresSiteRepository,
        rosters: PostgresRosterRepository,
        punches: PostgresPunchRepository,
        corrections: PostgresCorrectionRepository,
        swaps: PostgresSwapRepository,
        machines: PostgresMachineRepository,
        files: SealedFiles,
        outreach: PlatformOutreach,
        journal: TenantJournal,
        calendar: PostgresCalendarRepository,
        time_off: RegisteredTimeOff,
        organization: crate::domains::organization::ports(),
    }
}

struct Wired {
    sites: PostgresSiteRepository,
    rosters: PostgresRosterRepository,
    punches: PostgresPunchRepository,
    corrections: PostgresCorrectionRepository,
    swaps: PostgresSwapRepository,
    machines: PostgresMachineRepository,
    files: SealedFiles,
    outreach: PlatformOutreach,
    journal: TenantJournal,
    calendar: PostgresCalendarRepository,
    time_off: RegisteredTimeOff,
    organization: OrganizationPorts,
}

impl Ports for Wired {
    type Sites = PostgresSiteRepository;
    type Rosters = PostgresRosterRepository;
    type Punches = PostgresPunchRepository;
    type Corrections = PostgresCorrectionRepository;
    type Swaps = PostgresSwapRepository;
    type Machines = PostgresMachineRepository;
    type Files = SealedFiles;
    type Outreach = PlatformOutreach;
    type Journal = TenantJournal;
    type Calendar = PostgresCalendarRepository;
    type TimeOff = RegisteredTimeOff;

    fn sites(&self) -> &Self::Sites {
        &self.sites
    }

    fn rosters(&self) -> &Self::Rosters {
        &self.rosters
    }

    fn punches(&self) -> &Self::Punches {
        &self.punches
    }

    fn corrections(&self) -> &Self::Corrections {
        &self.corrections
    }

    fn machines(&self) -> &Self::Machines {
        &self.machines
    }

    fn swaps(&self) -> &Self::Swaps {
        &self.swaps
    }

    fn files(&self) -> &Self::Files {
        &self.files
    }

    fn outreach(&self) -> &Self::Outreach {
        &self.outreach
    }

    fn journal(&self) -> &Self::Journal {
        &self.journal
    }

    fn calendar(&self) -> &Self::Calendar {
        &self.calendar
    }

    fn time_off(&self) -> &Self::TimeOff {
        &self.time_off
    }

    fn organization(&self) -> &OrganizationPorts {
        &self.organization
    }
}

#[cfg(test)]
mod tests {
    mod alert_tests;
    mod api_tests;
    mod calendar_tests;
    mod clock_tests;
    mod common;
    mod correction_tests;
    mod day_tests;
    mod machine_tests;
    mod offline_tests;
    mod report_tests;
    mod repository_tests;
    mod retention_tests;
    mod roster_tests;
    mod self_service_api_tests;
    mod service_tests;
    mod site_tests;
    mod swap_tests;
}
