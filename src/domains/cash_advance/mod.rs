//! Cash advances: what the company lends an employee against their pay, and how it is taken back.
//!
//! This is the domain's public contract, and where its ports are wired to what serves them. It asks
//! approvals who answers a request, and payroll takes the installments that fall in a period.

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
        pub mod request_cash_advance;
    }
}

mod domain {
    mod advance;
    pub mod errors;
    mod events;
    pub mod policies;
    mod policy;
    pub mod repositories;

    pub use advance::{Advance, AdvanceStatus, Installment, InstallmentStatus, Payoff, Payout, Planned};
    pub use errors::CashAdvanceRefusal;
    pub use events::{AuditAction, AuditEntry};
    pub use policies::{
        MAX_PRINCIPAL, ceiling, deduction_cap, following, interest_total, owed_principal, payoff, period_after,
        schedule,
    };
    pub use policy::{INTEREST_BPS_CEILING, Policy};
}

mod infrastructure {
    pub mod mappers;
    pub mod postgres_cash_advance_repository;
    pub mod records;
    pub mod registered_wages;
    pub mod tenant_journal;
}

use infrastructure::postgres_cash_advance_repository::PostgresCashAdvanceRepository;
use infrastructure::registered_wages::RegisteredWages;
use infrastructure::tenant_journal::TenantJournal;

use crate::domains::approvals::ApprovalPorts;
use crate::domains::organization::OrganizationPorts;

pub use application::commands::{Asking, Disbursing};
pub use application::ports::{Journal, Ports, Wages};
pub use application::services::request_cash_advance;
pub use domain::repositories::CashAdvanceRepository;
pub use domain::{
    Advance, AdvanceStatus, CashAdvanceRefusal, INTEREST_BPS_CEILING, Installment, InstallmentStatus, MAX_PRINCIPAL,
    Payoff, Payout, Planned, Policy, ceiling, deduction_cap, following, interest_total, payoff, period_after, schedule,
};

/// The ports the use cases work through: the tenant's database and the other domains'.
pub fn ports() -> impl Ports {
    Wired {
        cash_advance: PostgresCashAdvanceRepository,
        journal: TenantJournal,
        wages: RegisteredWages,
        approvals: crate::domains::approvals::ports(),
        organization: crate::domains::organization::ports(),
    }
}

struct Wired {
    cash_advance: PostgresCashAdvanceRepository,
    journal: TenantJournal,
    wages: RegisteredWages,
    approvals: ApprovalPorts,
    organization: OrganizationPorts,
}

impl Ports for Wired {
    type CashAdvance = PostgresCashAdvanceRepository;
    type Journal = TenantJournal;
    type Wages = RegisteredWages;

    fn cash_advance(&self) -> &Self::CashAdvance {
        &self.cash_advance
    }

    fn journal(&self) -> &Self::Journal {
        &self.journal
    }

    fn wages(&self) -> &Self::Wages {
        &self.wages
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
    mod flow_tests;
    mod policy_tests;
    mod repository_tests;
    mod service_tests;
}
