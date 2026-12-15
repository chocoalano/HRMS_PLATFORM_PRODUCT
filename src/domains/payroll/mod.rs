//! Payroll: salaries and grades, and a simulation of what a period would pay. It pays nothing and
//! issues no payslip.
//!
//! This is the domain's public contract, and where its ports are wired to what serves them. It reads
//! attendance, leave and overtime through their roots.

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
    pub mod ports;

    pub mod services {
        pub mod run_payroll;
    }
}

mod domain {
    pub mod errors;
    mod events;
    pub mod policies;
    pub mod repositories;
    mod salary;

    pub use errors::PayrollRefusal;
    pub use events::{AuditAction, AuditEntry};
    pub use policies::{Inputs, LATEST_CUTOFF, Pay, Unpaid, compute, period, salary_on, wage_base};
    pub use salary::Salary;
}

mod infrastructure {
    pub mod domain_records;
    pub mod mappers;
    pub mod pay_calendar;
    pub mod postgres_payroll_repository;
    pub mod records;
    pub mod tenant_journal;
}

use infrastructure::domain_records::DomainRecords;
use infrastructure::postgres_payroll_repository::PostgresPayrollRepository;
use infrastructure::tenant_journal::TenantJournal;

use crate::domains::organization::OrganizationPorts;

pub use application::commands::SalaryCommand;
pub use application::ports::{Journal, Overtime, Ports, Records, Worked};
pub use application::services::run_payroll;
pub use domain::repositories::PayrollRepository;
pub use domain::{Inputs, LATEST_CUTOFF, Pay, PayrollRefusal, Salary, Unpaid, compute, period, salary_on, wage_base};
pub use infrastructure::pay_calendar::PayrollCalendar;

/// The ports the use cases work through: the tenant's database and the other domains'.
pub fn ports() -> impl Ports {
    Wired {
        payroll: PostgresPayrollRepository,
        records: DomainRecords,
        journal: TenantJournal,
        organization: crate::domains::organization::ports(),
    }
}

struct Wired {
    payroll: PostgresPayrollRepository,
    records: DomainRecords,
    journal: TenantJournal,
    organization: OrganizationPorts,
}

impl Ports for Wired {
    type Payroll = PostgresPayrollRepository;
    type Records = DomainRecords;
    type Journal = TenantJournal;

    fn payroll(&self) -> &Self::Payroll {
        &self.payroll
    }

    fn records(&self) -> &Self::Records {
        &self.records
    }

    fn journal(&self) -> &Self::Journal {
        &self.journal
    }

    fn organization(&self) -> &OrganizationPorts {
        &self.organization
    }
}

#[cfg(test)]
mod tests {
    mod flow_tests;
    mod repository_tests;
    mod service_tests;
}
