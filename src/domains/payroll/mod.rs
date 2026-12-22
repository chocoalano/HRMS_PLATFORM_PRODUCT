//! Payroll: salaries and grades, a simulation of what a period would pay, and the bridge that fixes a
//! period for finance: a snapshot of every amount and where it came from, a lock that takes two
//! people, an export that is the same however often it is asked for, its acknowledgement and
//! reconciliation, and the exception that opens a locked period again. A period previewed while
//! `statutory` is switched on also carries BPJS, PPh 21 and THR, figured by that domain, and what
//! it gives an employee is then a payslip; an older period is a breakdown. It pays nothing.
//!
//! This is the domain's public contract, and where its ports are wired to what serves them. It reads
//! attendance, leave, overtime and statutory through their roots, and ties the claims of reimbursement and the
//! installments of cash advances to the period that carries them.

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
        pub mod bridge_export;
        pub mod figure_accrual;
        pub mod figure_statutory;
        pub mod reconcile_accounting;
        pub mod report_payroll;
        pub mod run_cutoff;
        pub mod run_payroll;
        pub mod share_figures;
    }
}

mod domain {
    mod cutoff;
    pub mod errors;
    mod events;
    pub mod policies;
    pub mod repositories;
    mod salary;
    mod snapshot;

    pub use cutoff::{Cutoff, CutoffState, idempotency_key, next_allowed, previous_period};
    pub use errors::PayrollRefusal;
    pub use events::{AuditAction, AuditEntry};
    pub use policies::{
        EXPORT_CONTRACT, EXPORT_CONTRACT_EWA, EXPORT_CONTRACT_STATUTORY, EXPORT_CONTRACT_TAX, Inputs, LATEST_CUTOFF,
        Pay, RULE_VERSION, RULE_VERSION_EWA, RULE_VERSION_STATUTORY, RULE_VERSION_TAX, Unpaid, compute, contract_of,
        is_statutory, may_lock, period, salary_on, spoken_date, spoken_period, wage_base, window,
    };
    pub use salary::Salary;
    pub use snapshot::{
        Component, Exception, ExceptionKind, ExceptionStatus, Export, Line, Resolution, Snapshot, SnapshotState,
    };
}

mod infrastructure {
    pub mod accounting_deliveries;
    pub mod delivery_outcomes;
    pub mod domain_records;
    pub mod early_wages;
    pub mod figured_accrual;
    pub mod lent_advances;
    pub mod mappers;
    pub mod pay_calendar;
    pub mod payroll_wages;
    pub mod postgres_cutoff_repository;
    pub mod postgres_payroll_repository;
    pub mod records;
    pub mod reimbursed_claims;
    pub mod statutory_rules;
    pub mod tenant_journal;
}

use infrastructure::accounting_deliveries::AccountingDeliveries;
use infrastructure::domain_records::DomainRecords;
use infrastructure::early_wages::EarlyWages;
use infrastructure::lent_advances::LentAdvances;
use infrastructure::postgres_cutoff_repository::PostgresCutoffRepository;
use infrastructure::postgres_payroll_repository::PostgresPayrollRepository;
use infrastructure::reimbursed_claims::ReimbursedClaims;
use infrastructure::statutory_rules::StatutoryRules;
use infrastructure::tenant_journal::TenantJournal;

use crate::domains::organization::OrganizationPorts;

pub use application::commands::SalaryCommand;
pub use application::ports::{
    Advances, CategoryUse, Claims, Deliveries, EarnedWages, Endpoint, Journal, Overtime, Ports, Records, Statutory,
    Worked,
};
pub use application::services::{
    bridge_export, reconcile_accounting, report_payroll, run_cutoff, run_payroll, share_figures,
};
pub use domain::repositories::{CutoffRepository, PayrollRepository};
pub use domain::{
    Component, Cutoff, CutoffState, EXPORT_CONTRACT, EXPORT_CONTRACT_EWA, EXPORT_CONTRACT_STATUTORY,
    EXPORT_CONTRACT_TAX, Exception, ExceptionKind, ExceptionStatus, Export, Inputs, LATEST_CUTOFF, Line, Pay,
    PayrollRefusal, RULE_VERSION, RULE_VERSION_EWA, RULE_VERSION_STATUTORY, RULE_VERSION_TAX, Resolution, Salary,
    Snapshot, SnapshotState, Unpaid, compute, contract_of, idempotency_key, is_statutory, may_lock, next_allowed,
    period, previous_period, salary_on, spoken_date, spoken_period, wage_base,
};
pub use infrastructure::delivery_outcomes::PayrollOutcomes;
pub use infrastructure::figured_accrual::PayrollAccrual;
pub use infrastructure::pay_calendar::PayrollCalendar;
pub use infrastructure::payroll_wages::PayrollWages;

/// The ports the use cases work through: the tenant's database and the other domains'.
pub fn ports() -> impl Ports {
    Wired {
        payroll: PostgresPayrollRepository,
        cutoffs: PostgresCutoffRepository,
        records: DomainRecords,
        journal: TenantJournal,
        claims: ReimbursedClaims,
        advances: LentAdvances,
        early_wages: EarlyWages,
        deliveries: AccountingDeliveries,
        statutory: StatutoryRules,
        organization: crate::domains::organization::ports(),
    }
}

struct Wired {
    payroll: PostgresPayrollRepository,
    cutoffs: PostgresCutoffRepository,
    records: DomainRecords,
    journal: TenantJournal,
    claims: ReimbursedClaims,
    advances: LentAdvances,
    early_wages: EarlyWages,
    deliveries: AccountingDeliveries,
    statutory: StatutoryRules,
    organization: OrganizationPorts,
}

impl Ports for Wired {
    type Payroll = PostgresPayrollRepository;
    type Cutoffs = PostgresCutoffRepository;
    type Records = DomainRecords;
    type Journal = TenantJournal;
    type Claims = ReimbursedClaims;
    type Advances = LentAdvances;
    type EarnedWages = EarlyWages;
    type Deliveries = AccountingDeliveries;
    type Statutory = StatutoryRules;

    fn payroll(&self) -> &Self::Payroll {
        &self.payroll
    }

    fn cutoffs(&self) -> &Self::Cutoffs {
        &self.cutoffs
    }

    fn records(&self) -> &Self::Records {
        &self.records
    }

    fn journal(&self) -> &Self::Journal {
        &self.journal
    }

    fn claims(&self) -> &Self::Claims {
        &self.claims
    }

    fn advances(&self) -> &Self::Advances {
        &self.advances
    }

    fn early_wages(&self) -> &Self::EarnedWages {
        &self.early_wages
    }

    fn deliveries(&self) -> &Self::Deliveries {
        &self.deliveries
    }

    fn statutory(&self) -> &Self::Statutory {
        &self.statutory
    }

    fn organization(&self) -> &OrganizationPorts {
        &self.organization
    }
}

#[cfg(test)]
mod tests {
    mod accounting_delivery_tests;
    mod bridge_flow_tests;
    mod bridge_tests;
    mod closed_period_tests;
    mod common;
    mod cutoff_tests;
    mod earned_wage_tests;
    mod flow_tests;
    mod repository_tests;
    mod service_tests;
    mod share_figures_tests;
    mod statutory_tests;
    mod zone_tests;
}
