//! Earned wage: what an employee has already earned and may draw before payday, through the
//! company's own provider. HRMS is not a provider and holds no money: it works out what may be
//! drawn, asks the provider to pay once for each withdrawal, keeps what was agreed to, and has
//! payroll take back what was drawn.
//!
//! This is the domain's public contract, and where its ports are wired to what serves them. Payroll
//! figures where pay stands (`Accrual`), which the application registers, and takes the repayment
//! (`repay_by_payroll`); this domain does not know payroll.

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
        pub mod manage_policy;
        pub mod repay_by_payroll;
        pub mod report_exposure;
        pub mod request_withdrawal;
    }
}

mod domain {
    pub mod errors;
    mod events;
    pub mod policies;
    mod policy;
    pub mod provider;
    pub mod repositories;
    mod standing;
    mod withdrawal;

    pub use errors::EarnedWageRefusal;
    pub use events::{AuditAction, AuditEntry};
    pub use policies::{
        Limit, check_amount, check_policy, fee_for, following, largest, limit, months_between, owed_for, rupiah,
        terms_lines,
    };
    pub use policy::{DECLARATION, FeeBearer, FeeKind, Policy, ProviderKind, Sandbox};
    pub use provider::{
        Checked, Disbursed, Disbursement, PROVIDER_CONTRACT, ProviderTarget, parse_checked, parse_disbursed,
    };
    pub use standing::Standing;
    pub use withdrawal::{Repayment, Withdrawal, WithdrawalStatus};
}

mod infrastructure {
    pub mod bell_notices;
    pub mod mappers;
    pub mod postgres_earned_wage_repository;
    pub mod providers;
    pub mod records;
    pub mod registered_accrual;
    pub mod tenant_directory;
    pub mod tenant_journal;
}

use infrastructure::bell_notices::BellNotices;
use infrastructure::postgres_earned_wage_repository::PostgresEarnedWageRepository;
use infrastructure::providers::Providers;
use infrastructure::registered_accrual::RegisteredAccrual;
use infrastructure::tenant_directory::TenantDirectory;
use infrastructure::tenant_journal::TenantJournal;

use crate::domains::organization::OrganizationPorts;

pub use application::commands::{Drawing, Found, PolicyCommand};
pub use application::ports::{Accrual, Bell, Journal, Ports, Provider};
pub use application::services::{manage_policy, repay_by_payroll, report_exposure, request_withdrawal};
pub use domain::repositories::EarnedWageRepository;
pub use domain::{
    AuditAction, AuditEntry, Checked, DECLARATION, Disbursed, Disbursement, EarnedWageRefusal, FeeBearer, FeeKind,
    Limit, PROVIDER_CONTRACT, Policy, ProviderKind, ProviderTarget, Repayment, Sandbox, Standing, Withdrawal,
    WithdrawalStatus, check_amount, check_policy, fee_for, following, largest, limit, months_between, owed_for,
    parse_checked, parse_disbursed, rupiah, terms_lines,
};

/// The ports the use cases work through: the tenant's database, payroll's figures, and the provider.
pub fn ports() -> impl Ports {
    ports_with(laravel::config().app.env.is_production())
}

/// The ports with the network told how strictly to treat addresses, for a test that has none.
pub fn ports_with(strict: bool) -> impl Ports {
    Wired {
        earned_wage: PostgresEarnedWageRepository,
        journal: TenantJournal,
        accrual: RegisteredAccrual,
        provider: Providers { strict },
        directory: TenantDirectory,
        bell: BellNotices,
        organization: crate::domains::organization::ports(),
        strict,
    }
}

struct Wired {
    earned_wage: PostgresEarnedWageRepository,
    journal: TenantJournal,
    accrual: RegisteredAccrual,
    provider: Providers,
    directory: TenantDirectory,
    bell: BellNotices,
    organization: OrganizationPorts,
    strict: bool,
}

impl Ports for Wired {
    type EarnedWage = PostgresEarnedWageRepository;
    type Journal = TenantJournal;
    type Accrual = RegisteredAccrual;
    type Provider = Providers;
    type Directory = TenantDirectory;
    type Bell = BellNotices;

    fn earned_wage(&self) -> &Self::EarnedWage {
        &self.earned_wage
    }

    fn journal(&self) -> &Self::Journal {
        &self.journal
    }

    fn accrual(&self) -> &Self::Accrual {
        &self.accrual
    }

    fn provider(&self) -> &Self::Provider {
        &self.provider
    }

    fn directory(&self) -> &Self::Directory {
        &self.directory
    }

    fn bell(&self) -> &Self::Bell {
        &self.bell
    }

    fn organization(&self) -> &OrganizationPorts {
        &self.organization
    }

    fn strict(&self) -> bool {
        self.strict
    }
}

#[cfg(test)]
mod tests {
    mod api_tests;
    mod flow_tests;
    mod policy_tests;
    mod provider_tests;
    mod repository_tests;
    mod service_tests;
}
