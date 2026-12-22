//! Organization: departments, positions, reporting lines and the places people work.
//!
//! This is the domain's public contract, and where its ports are wired to what serves them. It
//! depends on no other domain: who the people are is registered by the application.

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
        pub mod manage_announcements;
        pub mod manage_delegations;
        pub mod manage_reporting;
        pub mod manage_structure;
        pub mod manage_time_zone;
        pub mod read_announcements;
        pub mod report_organization;
    }
}

mod domain {
    mod announcement;
    pub mod errors;
    mod events;
    mod people;
    pub mod policies;
    mod reporting;
    pub mod repositories;
    mod structure;

    pub use announcement::{Announcement, Audience, BODY_MAX, NewAnnouncement, Poll, PollProblem, Receipt, TITLE_MAX};
    pub use announcement::{Attached, OPTION_MAX, OPTIONS, Vote};
    pub use errors::{AnnouncementRefusal, DelegationRefusal, LineRefusal, StructureRefusal, ZoneRefusal};
    pub use events::{ANNOUNCED, AuditAction, AuditEntry, CHANGED, LINE_CHANGED, TIME_ZONE_CHANGED};
    pub use people::{Field, Person, same_name};
    pub use policies::{department_in_use, department_refusal, holders, position_refusal};
    pub use reporting::{
        Approval, Delegation, LineKind, NewDelegation, NewLine, ReportingLine, Route, RouteProblem, RouteStep,
        holds_until, manager_on, prorates, reporting_to, route, would_cycle,
    };
    pub use structure::{Branch, Department, DepartmentDetails, Position, PositionDetails};
}

mod infrastructure {
    pub mod bell_notices;
    pub mod branch_audience;
    pub mod mappers;
    pub mod postgres_announcement_repository;
    pub mod postgres_place_repository;
    pub mod postgres_reporting_repository;
    pub mod postgres_structure_repository;
    pub mod postgres_time_zone_repository;
    pub mod private_files;
    pub mod records;
    pub mod registered_pay_calendar;
    pub mod registered_people;
    pub mod tenant_directory;
    pub mod tenant_journal;
}

use infrastructure::bell_notices::BellNotices;
use infrastructure::postgres_announcement_repository::PostgresAnnouncementRepository;
use infrastructure::postgres_place_repository::PostgresPlaceRepository;
use infrastructure::postgres_reporting_repository::PostgresReportingRepository;
use infrastructure::postgres_structure_repository::PostgresStructureRepository;
use infrastructure::postgres_time_zone_repository::PostgresTimeZoneRepository;
use infrastructure::private_files::SealedFiles;
use infrastructure::registered_pay_calendar::RegisteredPayCalendar;
use infrastructure::registered_people::RegisteredPeople;
use infrastructure::tenant_directory::TenantDirectory;
use infrastructure::tenant_journal::TenantJournal;

pub use infrastructure::branch_audience::BranchAudience;

pub use application::ports::{
    Answering, Directory, Files, Journal, NameKeepers, NamedRecords, Notices, PayCalendar, People, Ports,
};
pub use application::services::{
    manage_announcements, manage_delegations, manage_reporting, manage_structure, manage_time_zone, read_announcements,
    report_organization,
};
pub use domain::repositories::{
    AnnouncementRepository, PlaceRepository, ReportingRepository, StructureRepository, TimeZoneRepository,
};
pub use domain::{
    Announcement, AnnouncementRefusal, Audience, BODY_MAX, NewAnnouncement, Receipt, TITLE_MAX, ZoneRefusal,
};
pub use domain::{
    Approval, Branch, Delegation, DelegationRefusal, Department, DepartmentDetails, Field, LineKind, LineRefusal,
    NewDelegation, NewLine, Person, Position, PositionDetails, ReportingLine, Route, RouteProblem, RouteStep,
    StructureRefusal, manager_on, prorates, reporting_to, route, same_name, would_cycle,
};
pub use domain::{Attached, OPTION_MAX, OPTIONS, Poll, PollProblem, Vote};

/// The tables, for tests that set rows up. The application goes through the repositories.
pub mod records {
    pub use super::infrastructure::records::{ApprovalDelegation, Department, Position, ReportingLine};
}

impl Default for OrganizationPorts {
    fn default() -> Self {
        ports()
    }
}

/// The ports the use cases work through, against the tenant's database.
pub fn ports() -> OrganizationPorts {
    OrganizationPorts {
        places: PostgresPlaceRepository,
        structure: PostgresStructureRepository,
        zones: PostgresTimeZoneRepository,
        reporting: PostgresReportingRepository,
        people: RegisteredPeople,
        pay: RegisteredPayCalendar,
        journal: TenantJournal,
        notices: BellNotices,
        announcements: PostgresAnnouncementRepository,
        files: SealedFiles,
        directory: TenantDirectory,
    }
}

/// The real ports, named so that a domain that uses this one can hold them among its own.
pub struct OrganizationPorts {
    places: PostgresPlaceRepository,
    structure: PostgresStructureRepository,
    zones: PostgresTimeZoneRepository,
    reporting: PostgresReportingRepository,
    people: RegisteredPeople,
    pay: RegisteredPayCalendar,
    journal: TenantJournal,
    notices: BellNotices,
    announcements: PostgresAnnouncementRepository,
    files: SealedFiles,
    directory: TenantDirectory,
}

impl Ports for OrganizationPorts {
    type Places = PostgresPlaceRepository;
    type Structure = PostgresStructureRepository;
    type Zones = PostgresTimeZoneRepository;
    type Reporting = PostgresReportingRepository;
    type People = RegisteredPeople;
    type Pay = RegisteredPayCalendar;
    type Journal = TenantJournal;
    type Notices = BellNotices;
    type Announcements = PostgresAnnouncementRepository;
    type Files = SealedFiles;
    type Directory = TenantDirectory;

    fn places(&self) -> &Self::Places {
        &self.places
    }

    fn structure(&self) -> &Self::Structure {
        &self.structure
    }

    fn zones(&self) -> &Self::Zones {
        &self.zones
    }

    fn reporting(&self) -> &Self::Reporting {
        &self.reporting
    }

    fn people(&self) -> &Self::People {
        &self.people
    }

    fn pay(&self) -> &Self::Pay {
        &self.pay
    }

    fn journal(&self) -> &Self::Journal {
        &self.journal
    }

    fn notices(&self) -> &Self::Notices {
        &self.notices
    }

    fn announcements(&self) -> &Self::Announcements {
        &self.announcements
    }

    fn files(&self) -> &Self::Files {
        &self.files
    }

    fn directory(&self) -> &Self::Directory {
        &self.directory
    }
}

#[cfg(test)]
mod tests {
    mod announcement_tests;
    mod api_tests;
    mod common;
    mod isolation_tests;
    mod notice_tests;
    mod report_tests;
    mod reporting_rules_tests;
    mod reporting_tests;
    mod repository_tests;
    mod service_tests;
    mod structure_tests;
    mod time_zone_tests;
}
