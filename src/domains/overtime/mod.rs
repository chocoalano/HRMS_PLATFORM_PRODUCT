//! Overtime: what is asked for outside the usual hours, and what of it is paid.
//!
//! This is the domain's public contract, and where its ports are wired to what serves them. It asks
//! attendance which days are worked and who was there, and approvals who answers a request.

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
        pub mod report_overtime;
        pub mod request_overtime;
        pub mod share_figures;
    }
}

mod domain {
    pub mod errors;
    mod events;
    mod overtime;
    pub mod policies;
    pub mod repositories;

    pub use errors::OvertimeRefusal;
    pub use events::{APPROVED, AuditAction, AuditEntry, CANCELLED, REJECTED, REQUESTED};
    pub use overtime::{OvertimeRequest, OvertimeRules, OvertimeStatus};
    pub use policies::{
        AHEAD_DAYS, BACKDATE_DAYS, DAY_MINUTES, DayType, Flag, WEEK_MINUTES, counted, day_type, limit_refusal,
        minutes_between, weighted_half_minutes,
    };
}

mod infrastructure {
    pub mod attendance_adapter;
    pub mod mappers;
    pub mod postgres_overtime_repository;
    pub mod records;
    pub mod tenant_journal;
}

use infrastructure::attendance_adapter::AttendanceAdapter;
use infrastructure::postgres_overtime_repository::PostgresOvertimeRepository;
use infrastructure::tenant_journal::TenantJournal;

use crate::domains::approvals::ApprovalPorts;
use crate::domains::organization::OrganizationPorts;

pub use application::commands::Asking;
pub use application::ports::{Attendance, Journal, Ports, Seen};
pub use application::services::{report_overtime, request_overtime, share_figures};
pub use domain::repositories::OvertimeRepository;
pub use domain::{
    AHEAD_DAYS, DayType, Flag, OvertimeRefusal, OvertimeRequest, OvertimeRules, OvertimeStatus, counted, day_type,
    limit_refusal, minutes_between, weighted_half_minutes,
};

/// The ports the use cases work through: the tenant's database and the other domains'.
pub fn ports() -> impl Ports {
    Wired {
        overtime: PostgresOvertimeRepository,
        attendance: AttendanceAdapter,
        journal: TenantJournal,
        approvals: crate::domains::approvals::ports(),
        organization: crate::domains::organization::ports(),
    }
}

struct Wired {
    overtime: PostgresOvertimeRepository,
    attendance: AttendanceAdapter,
    journal: TenantJournal,
    approvals: ApprovalPorts,
    organization: OrganizationPorts,
}

impl Ports for Wired {
    type Overtime = PostgresOvertimeRepository;
    type Attendance = AttendanceAdapter;
    type Journal = TenantJournal;

    fn overtime(&self) -> &Self::Overtime {
        &self.overtime
    }

    fn attendance(&self) -> &Self::Attendance {
        &self.attendance
    }

    fn journal(&self) -> &Self::Journal {
        &self.journal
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
    mod event_tests;
    mod flow_tests;
    mod repository_tests;
    mod service_tests;
    mod share_figures_tests;
}
