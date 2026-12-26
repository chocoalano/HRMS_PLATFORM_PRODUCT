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
        pub mod device_push;
        pub mod import_machine_log;
        pub mod kiosk_punch;
        pub mod machine_activity;
        pub mod machine_punches;
        pub mod manage_calendar;
        pub mod manage_faces;
        pub mod manage_kiosks;
        pub mod manage_roster;
        pub mod manage_shifts;
        pub mod manage_sites;
        pub mod purge_old;
        pub mod purge_selfies;
        pub mod record_punch;
        pub mod report_attendance;
        pub mod review_requests;
        pub mod send_alerts;
        pub mod share_figures;
        pub mod swap_shifts;
    }
}

mod domain {
    mod biometric;
    mod calendar;
    mod correction;
    mod day;
    pub mod errors;
    mod events;
    mod kiosk;
    mod log_mapping;
    mod machine;
    mod network;
    mod pairing;
    pub mod policies;
    mod protocol;
    mod punch;
    pub mod repositories;
    mod shift;
    mod site;
    mod swap;

    pub use biometric::{
        BiometricVerificationProvider, FaceCheck, FaceEvidence, FaceFault, FacePolicy, FaceReference, FaceStatus,
        Liveness, MATCH_AT, assess,
    };
    pub use calendar::{DayKind, Holiday, WEEK_DAYS, WorkCalendar, day_kind};
    pub use correction::{CORRECTION_DAYS, Correction, CorrectionStatus, corrected, correction_times};
    pub use day::{
        Away, Punched, Session, SessionStatus, Target, after_the_days_work, evaluate, excuse, still_open, target_for_in,
    };
    pub use errors::{
        CalendarRefusal, CorrectionRefusal, DecisionRefusal, FaceRefusal, KioskRefusal, LogRefusal, MachineRefusal,
        PunchRefusal, RosterRefusal, ShiftRefusal, SiteRefusal, SwapRefusal, TapRefusal,
    };
    pub use events::{
        AuditAction, AuditEntry, CLOCKED_IN, CLOCKED_OUT, CORRECTION_APPROVED, CORRECTION_DECIDED, EXCEPTION,
    };
    pub use kiosk::{CODE_SECONDS, Identifier, Kiosk, StoredFace};
    pub use log_mapping::{
        Cell, Column, DateOrder, DirectionMode, LogMapping, LogRow, MappingFault, StatusColumn, TimeColumns,
    };
    pub use machine::{
        LOG_DAYS, LogProfile, MAX_LOG_ROWS, Machine, MachinePin, Push, Reading, ReadingFault, Readings, direction_of,
        holder, is_serial, parse_log, remember_pins,
    };
    pub use network::{
        AccessPoint, Connection, NetworkFault, NetworkRule, SiteNetwork, access_point, admits, networks, on_network,
        wifi_name,
    };
    pub use pairing::{DEBOUNCE_SECONDS, Placed, Tap, Verdict, place, reviews as machine_reviews};
    pub use policies::{Reviewer, may_decide, reviews};
    pub use protocol::{MachineCommand, MachineProtocolAdapter, Upload};
    pub use punch::{Direction, LOW_ACCURACY_M, Punch, Review, Source, judge, kept_time};
    pub use shift::{Hours, RosterEntry, Shift, ShiftDetails, clock_of, minute_of};
    pub use site::{Assignment, Point, Site, SiteDetails, Zone, distance_m};
    pub use swap::{Swap, SwapSide, SwapStatus};
}

mod infrastructure {
    pub mod biometrics;
    pub mod mappers;
    pub mod platform_outreach;
    pub mod postgres_calendar_repository;
    pub mod postgres_correction_repository;
    pub mod postgres_device_directory;
    pub mod postgres_kiosk_directory;
    pub mod postgres_kiosk_repository;
    pub mod postgres_machine_repository;
    pub mod postgres_punch_repository;
    pub mod postgres_roster_repository;
    pub mod postgres_site_repository;
    pub mod postgres_swap_repository;
    pub mod private_files;
    pub mod records;
    pub mod registered_time_off;
    pub mod sealed_codes;
    pub mod tenant_journal;
    pub mod zk_push;
}

use infrastructure::biometrics::ConfiguredBiometrics;
use infrastructure::platform_outreach::PlatformOutreach;
use infrastructure::postgres_calendar_repository::PostgresCalendarRepository;
use infrastructure::postgres_correction_repository::PostgresCorrectionRepository;
use infrastructure::postgres_device_directory::PostgresDeviceDirectory;
use infrastructure::postgres_kiosk_directory::PostgresKioskDirectory;
use infrastructure::postgres_kiosk_repository::PostgresKioskRepository;
use infrastructure::postgres_machine_repository::PostgresMachineRepository;
use infrastructure::postgres_punch_repository::PostgresPunchRepository;
use infrastructure::postgres_roster_repository::PostgresRosterRepository;
use infrastructure::postgres_site_repository::PostgresSiteRepository;
use infrastructure::postgres_swap_repository::PostgresSwapRepository;
use infrastructure::private_files::SealedFiles;
use infrastructure::registered_time_off::RegisteredTimeOff;
use infrastructure::sealed_codes::SealedCodes;
use infrastructure::tenant_journal::TenantJournal;
use infrastructure::zk_push::ZkPush;

use crate::domains::organization::OrganizationPorts;

pub use application::commands::{AtKiosk, ClockCommand, CorrectionCommand, Evidence, FillRoster, MachineSettings};
pub use application::ports::{Directory, Journal, KioskCodes, KioskDirectory, Outreach, Ports, PrivateFiles, TimeOff};
pub use application::services::{
    device_push, import_machine_log, kiosk_punch, machine_activity, machine_punches, manage_calendar, manage_faces,
    manage_kiosks, manage_roster, manage_shifts, manage_sites, purge_old, record_punch, report_attendance,
    review_requests, share_figures, swap_shifts,
};
pub use domain::repositories::{
    CalendarRepository, CorrectionRepository, FaceRepository, KioskRepository, MachineRepository, PunchRepository,
    RosterRepository, SiteRepository, SwapRepository,
};
pub use domain::{
    AccessPoint, Connection, NetworkFault, NetworkRule, SiteNetwork, access_point, on_network, wifi_name,
};
pub use domain::{
    Assignment, Away, Correction, CorrectionRefusal, CorrectionStatus, DecisionRefusal, Direction, Hours, Point, Punch,
    PunchRefusal, Punched, Review, Reviewer, RosterEntry, RosterRefusal, Session, SessionStatus, Shift, ShiftDetails,
    ShiftRefusal, Site, SiteDetails, SiteRefusal, Source, Swap, SwapRefusal, SwapSide, SwapStatus, Zone, clock_of,
    distance_m, evaluate, excuse, minute_of,
};
pub use domain::{
    BiometricVerificationProvider, CODE_SECONDS, FaceCheck, FaceEvidence, FaceFault, FacePolicy, FaceReference,
    FaceRefusal, FaceStatus, Identifier, Kiosk, KioskRefusal, Liveness, MATCH_AT, StoredFace, TapRefusal, assess,
};
pub use domain::{CalendarRefusal, DayKind, Holiday, WEEK_DAYS, WorkCalendar, day_kind};
pub use domain::{Cell, LogRow, Placed, Tap, Verdict, holder, machine_reviews, place};
pub use domain::{
    Column, DateOrder, DirectionMode, LogMapping, LogProfile, LogRefusal, MappingFault, StatusColumn, TimeColumns,
};
pub use domain::{Machine, MachinePin, MachineRefusal, Reading, ReadingFault, direction_of, parse_log};
pub use domain::{MachineCommand, MachineProtocolAdapter, Push, Upload, admits, is_serial, networks};
pub use infrastructure::biometrics::{BiometricsConfig, BiometricsError};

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
        directory: PostgresDeviceDirectory,
        protocol: ZkPush,
        kiosks: PostgresKioskRepository,
        faces: PostgresKioskRepository,
        kiosk_directory: PostgresKioskDirectory,
        kiosk_codes: SealedCodes,
        biometrics: ConfiguredBiometrics,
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
    directory: PostgresDeviceDirectory,
    protocol: ZkPush,
    kiosks: PostgresKioskRepository,
    faces: PostgresKioskRepository,
    kiosk_directory: PostgresKioskDirectory,
    kiosk_codes: SealedCodes,
    biometrics: ConfiguredBiometrics,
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
    type Directory = PostgresDeviceDirectory;
    type Protocol = ZkPush;
    type Kiosks = PostgresKioskRepository;
    type Faces = PostgresKioskRepository;
    type KioskDirectory = PostgresKioskDirectory;
    type KioskCodes = SealedCodes;
    type Biometrics = ConfiguredBiometrics;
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

    fn directory(&self) -> &Self::Directory {
        &self.directory
    }

    fn protocol(&self) -> &Self::Protocol {
        &self.protocol
    }

    fn kiosks(&self) -> &Self::Kiosks {
        &self.kiosks
    }

    fn faces(&self) -> &Self::Faces {
        &self.faces
    }

    fn kiosk_directory(&self) -> &Self::KioskDirectory {
        &self.kiosk_directory
    }

    fn kiosk_codes(&self) -> &Self::KioskCodes {
        &self.kiosk_codes
    }

    fn biometrics(&self) -> &Self::Biometrics {
        &self.biometrics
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
    mod biometric_tests;
    mod calendar_tests;
    mod clock_tests;
    mod common;
    mod correction_tests;
    mod day_tests;
    mod device_tests;
    mod event_tests;
    mod import_tests;
    mod kiosk_tests;
    mod machine_tests;
    mod network_rules_tests;
    mod network_tests;
    mod offline_tests;
    mod pairing_tests;
    mod report_tests;
    mod repository_tests;
    mod retention_tests;
    mod roster_tests;
    mod self_service_api_tests;
    mod service_tests;
    mod share_figures_tests;
    mod site_tests;
    mod swap_tests;
}
