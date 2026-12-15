//! Approvals: the turns in which a request for leave or overtime is answered.
//!
//! This is the domain's public contract, and where its ports are wired to what serves them. It knows
//! nothing of what was asked for: the owning domain applies the outcome.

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
        pub mod report_approvals;
        pub mod run_approvals;
    }
}

mod domain {
    pub mod errors;
    mod events;
    pub mod policies;
    pub mod repositories;
    mod request;

    pub use errors::ApprovalRefusal;
    pub use events::{AuditAction, AuditEntry};
    pub use policies::{MAX_HOURS, MAX_LEVELS, due, half_gone, may_decide, plan, with_extra_turns};
    pub use request::{
        Actor, Check, Extra, NewRequest, OnOverdue, Pool, Request, Rule, State, Step, Subject, Terms, Turn,
    };
}

mod infrastructure {
    pub mod bell_notices;
    pub mod mappers;
    pub mod postgres_approval_repository;
    pub mod records;
    pub mod tenant_journal;
}

use infrastructure::bell_notices::BellNotices;
use infrastructure::postgres_approval_repository::PostgresApprovalRepository;
use infrastructure::tenant_journal::TenantJournal;

use crate::domains::organization::OrganizationPorts;

pub use application::commands::{Reply, RuleChange, Submission};
pub use application::ports::{Bell, Journal, Ports};
pub use application::services::{report_approvals, run_approvals};
/// How far a request has come, as the pages of the domains that submit one show it.
pub use delivery::http::responses::ProgressView;
pub use domain::repositories::ApprovalRepository;
pub use domain::{
    Actor, ApprovalRefusal, Check, Extra, MAX_HOURS, MAX_LEVELS, OnOverdue, Pool, Request, Rule, State, Step, Subject,
    Terms, Turn, due, half_gone, may_decide, plan,
};

/// The ports the use cases work through, against the tenant's database.
pub fn ports() -> ApprovalPorts {
    ApprovalPorts {
        requests: PostgresApprovalRepository,
        journal: TenantJournal,
        bell: BellNotices,
        organization: crate::domains::organization::ports(),
    }
}

/// The real ports, for a domain that holds them next to its own.
pub struct ApprovalPorts {
    requests: PostgresApprovalRepository,
    journal: TenantJournal,
    bell: BellNotices,
    organization: OrganizationPorts,
}

impl Ports for ApprovalPorts {
    type Requests = PostgresApprovalRepository;
    type Journal = TenantJournal;
    type Bell = BellNotices;

    fn requests(&self) -> &Self::Requests {
        &self.requests
    }

    fn journal(&self) -> &Self::Journal {
        &self.journal
    }

    fn bell(&self) -> &Self::Bell {
        &self.bell
    }

    fn organization(&self) -> &OrganizationPorts {
        &self.organization
    }
}

#[cfg(test)]
mod tests {
    mod report_tests;
    mod repository_tests;
    mod service_tests;
}
