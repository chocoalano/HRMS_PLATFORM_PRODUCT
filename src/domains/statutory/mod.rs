//! BPJS, PPh 21 and THR: the rates the law sets with the day each starts, what is kept about each
//! employee (their tax status, who is left out of which contribution, whose tax the company pays),
//! the holidays THR is paid for, and the arithmetic itself. Payroll asks it for every person of a
//! period, and keeps what it answers in the snapshot together with the rate rows it used.
//!
//! The figures are the ones the stored rates give. They are not tax advice, and the data for the
//! withholding slip is not a document of the tax office.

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
        pub mod assess_period;
        pub mod manage_employees;
        pub mod manage_rates;
        pub mod manage_settings;
        pub mod manage_thr;
        pub mod report_withholding;
    }
}

mod domain {
    mod assessment;
    mod defaults;
    pub mod errors;
    mod events;
    pub mod policies;
    mod profile;
    mod rates;
    pub mod repositories;
    mod slip;

    pub use assessment::{Blocked, Holiday, Kept, Lent, Month, Note, Outcome, Tax, Worker, assess, is_last};
    pub use defaults::defaults;
    pub use errors::StatutoryRefusal;
    pub use events::{AuditAction, AuditEntry};
    pub use policies::{
        Annual, Contribution, ContributionKind, LoanBenefit, Method, Pph21, Taxable, Ytd, art26, category,
        completed_months, contributions, gross_up, loan_benefit, pph21, surcharge, tax_on, thr,
    };
    pub use profile::{Exclusion, Profile, Residency, Settings, Taxpayer, ThrEvent};
    pub use rates::{Missing, PTKP_STATUSES, Rate, RateKind, RateSet};
    pub use slip::{SLIP_COLUMNS, Slip, slip_note};
}

mod infrastructure {
    pub mod employee_taxpayers;
    pub mod mappers;
    pub mod postgres_statutory_repository;
    pub mod records;
    pub mod tenant_journal;
}

use infrastructure::employee_taxpayers::EmployeeTaxpayers;
use infrastructure::postgres_statutory_repository::PostgresStatutoryRepository;
use infrastructure::tenant_journal::TenantJournal;

use crate::domains::organization::OrganizationPorts;

pub use application::commands::{EmployeeCommand, NewHoliday, NewRate, NewTable};
pub use application::ports::{Journal, Ports, TaxIds, Taxpayers};
pub use application::services::assess_period::{Assessment, Request, assess_period, enabled, month_of};
pub use application::services::{manage_employees, manage_rates, manage_settings, manage_thr, report_withholding};
pub use domain::repositories::StatutoryRepository;
pub use domain::{
    Annual, AuditAction, AuditEntry, Blocked, Contribution, ContributionKind, Exclusion, Holiday, Kept, Lent,
    LoanBenefit, Method, Missing, Month, Note, Outcome, PTKP_STATUSES, Pph21, Profile, Rate, RateKind, RateSet,
    Residency, SLIP_COLUMNS, Settings, Slip, StatutoryRefusal, Tax, Taxable, Taxpayer, ThrEvent, Worker, Ytd, art26,
    assess, category, completed_months, contributions, defaults, gross_up, is_last, loan_benefit, pph21, slip_note,
    surcharge, tax_on, thr,
};

/// The ports the use cases work through: the tenant's database and the other domains'.
pub fn ports() -> impl Ports {
    Wired {
        repository: PostgresStatutoryRepository,
        taxpayers: EmployeeTaxpayers,
        journal: TenantJournal,
        organization: crate::domains::organization::ports(),
    }
}

struct Wired {
    repository: PostgresStatutoryRepository,
    taxpayers: EmployeeTaxpayers,
    journal: TenantJournal,
    organization: OrganizationPorts,
}

impl Ports for Wired {
    type Repository = PostgresStatutoryRepository;
    type Taxpayers = EmployeeTaxpayers;
    type Journal = TenantJournal;

    fn statutes(&self) -> &Self::Repository {
        &self.repository
    }

    fn taxpayers(&self) -> &Self::Taxpayers {
        &self.taxpayers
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
    mod policy_tests;
    mod repository_tests;
    mod service_tests;
}
