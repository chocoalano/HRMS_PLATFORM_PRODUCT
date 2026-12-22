//! Leave: the types a tenant gives, everyone's balances, and requests for time off.
//!
//! This is the domain's public contract, and where its ports are wired to what serves them. It asks
//! attendance which days are worked, and approvals who answers a request.

// The folders below are declared here, so that they hold only what the architecture draws.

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
        pub mod accrue_leave;
        pub mod collective_leave;
        pub mod keep_leave;
        pub mod report_leave;
        pub mod request_leave;
        pub mod share_figures;
        pub mod team_calendar;
    }
}

mod domain {
    pub mod errors;
    mod events;
    mod leave;
    pub mod policies;
    pub mod repositories;

    pub use errors::LeaveRefusal;
    pub use events::{APPROVED, AuditAction, AuditEntry, CANCELLED, REJECTED, REQUESTED};
    pub use leave::{
        Accrual, CollectiveDay, Days, EntryKind, LeaveRequest, LeaveStatus, LeaveType, LedgerEntry, Portion,
        TypeDetails,
    };
    pub use policies::{
        BACKDATE_DAYS, Due, Ineligible, available, clashes, default_types, due, expiring, ineligibility,
        lapsing_before, monthly_share, months_of_service, overlaps, working_days,
    };
}

mod infrastructure {
    pub mod attendance_calendar;
    pub mod mappers;
    pub mod postgres_leave_repository;
    pub mod private_files;
    pub mod records;
    pub mod tenant_directory;
    pub mod tenant_journal;
    pub mod time_off;
}

use infrastructure::attendance_calendar::AttendanceCalendar;
use infrastructure::postgres_leave_repository::PostgresLeaveRepository;
use infrastructure::private_files::SealedFiles;
use infrastructure::tenant_directory::TenantDirectory;
use infrastructure::tenant_journal::TenantJournal;

use crate::domains::approvals::ApprovalPorts;
use crate::domains::organization::OrganizationPorts;

pub use application::commands::{Asking, Attachment, Declaring, Granting};
pub use application::ports::{Calendar, Directory, Journal, Ports, PrivateFiles};
pub use application::services::{
    accrue_leave, collective_leave, keep_leave, report_leave, request_leave, share_figures, team_calendar,
};
pub use domain::repositories::LeaveRepository;
pub use domain::{
    Accrual, CollectiveDay, Days, Due, EntryKind, Ineligible, LeaveRefusal, LeaveRequest, LeaveStatus, LeaveType,
    LedgerEntry, Portion, TypeDetails, available, clashes, default_types, due, expiring, ineligibility, monthly_share,
    months_of_service, overlaps, working_days,
};
pub use infrastructure::time_off::LeaveTimeOff;

/// The ports the use cases work through: the tenant's database and the other domains'.
pub fn ports() -> impl Ports {
    Wired {
        leave: PostgresLeaveRepository,
        calendar: AttendanceCalendar,
        journal: TenantJournal,
        directory: TenantDirectory,
        files: SealedFiles,
        approvals: crate::domains::approvals::ports(),
        organization: crate::domains::organization::ports(),
    }
}

struct Wired {
    leave: PostgresLeaveRepository,
    calendar: AttendanceCalendar,
    journal: TenantJournal,
    directory: TenantDirectory,
    files: SealedFiles,
    approvals: ApprovalPorts,
    organization: OrganizationPorts,
}

impl Ports for Wired {
    type Leave = PostgresLeaveRepository;
    type Calendar = AttendanceCalendar;
    type Journal = TenantJournal;
    type Files = SealedFiles;
    type Directory = TenantDirectory;

    fn leave(&self) -> &Self::Leave {
        &self.leave
    }

    fn calendar(&self) -> &Self::Calendar {
        &self.calendar
    }

    fn journal(&self) -> &Self::Journal {
        &self.journal
    }

    fn directory(&self) -> &Self::Directory {
        &self.directory
    }

    fn files(&self) -> &Self::Files {
        &self.files
    }

    fn approvals(&self) -> &ApprovalPorts {
        &self.approvals
    }

    fn organization(&self) -> &OrganizationPorts {
        &self.organization
    }
}

#[cfg(test)]
mod tests {
    mod api_tests;
    mod carry_tests;
    mod deadline_tests;
    mod departed_tests;
    mod event_tests;
    mod extra_turn_tests;
    mod flow_tests;
    mod inbox_tests;
    mod repository_tests;
    mod service_tests;
    mod share_figures_tests;
}
