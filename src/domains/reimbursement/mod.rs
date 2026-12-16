//! Reimbursement: what employees spent for the company, and its repayment.
//!
//! This is the domain's public contract, and where its ports are wired to what serves them. It asks
//! approvals who answers a claim, and tells payroll which approved claims wait to be paid.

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
        pub mod read_receipt;
        pub mod request_reimbursement;
    }
}

mod domain {
    mod category;
    mod claim;
    pub mod errors;
    mod events;
    pub mod policies;
    mod reading;
    pub mod repositories;

    pub use category::{Category, CategoryDetails};
    pub use claim::{Claim, ClaimStatus};
    pub use errors::ReimbursementRefusal;
    pub use events::{AuditAction, AuditEntry};
    pub use policies::{
        GAP_WARNING_PERCENT, MAX_AGE_DAYS, MAX_AMOUNT, MAX_RECEIPT_BYTES, check_approved, check_date, check_limits,
        eligible, gap_exceeds,
    };
    pub use reading::{ReceiptReading, Unreadable};
}

mod infrastructure {
    pub mod mappers;
    pub mod postgres_reimbursement_repository;
    pub mod private_files;
    pub mod receipt_reader;
    pub mod records;
    pub mod tenant_journal;
}

use infrastructure::postgres_reimbursement_repository::PostgresReimbursementRepository;
use infrastructure::private_files::SealedFiles;
use infrastructure::receipt_reader::ReceiptReaders;
use infrastructure::tenant_journal::TenantJournal;

use crate::domains::approvals::ApprovalPorts;
use crate::domains::organization::OrganizationPorts;

pub use application::commands::{Asking, Receipt};
pub use application::ports::{Journal, Ports, PrivateFiles, Reader};
pub use application::services::{read_receipt, request_reimbursement};
pub use domain::repositories::ReimbursementRepository;
pub use domain::{
    Category, CategoryDetails, Claim, ClaimStatus, GAP_WARNING_PERCENT, MAX_AGE_DAYS, MAX_AMOUNT, MAX_RECEIPT_BYTES,
    ReceiptReading, ReimbursementRefusal, Unreadable, check_approved, check_date, check_limits, eligible, gap_exceeds,
};

/// The ports the use cases work through: the tenant's database and the other domains'.
pub fn ports() -> impl Ports {
    Wired {
        reimbursement: PostgresReimbursementRepository,
        journal: TenantJournal,
        files: SealedFiles,
        reader: ReceiptReaders,
        approvals: crate::domains::approvals::ports(),
        organization: crate::domains::organization::ports(),
    }
}

struct Wired {
    reimbursement: PostgresReimbursementRepository,
    journal: TenantJournal,
    files: SealedFiles,
    reader: ReceiptReaders,
    approvals: ApprovalPorts,
    organization: OrganizationPorts,
}

impl Ports for Wired {
    type Reimbursement = PostgresReimbursementRepository;
    type Journal = TenantJournal;
    type Files = SealedFiles;
    type Reader = ReceiptReaders;

    fn reimbursement(&self) -> &Self::Reimbursement {
        &self.reimbursement
    }

    fn journal(&self) -> &Self::Journal {
        &self.journal
    }

    fn files(&self) -> &Self::Files {
        &self.files
    }

    fn reader(&self) -> &Self::Reader {
        &self.reader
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
    mod receipt_reading_tests;
    mod repository_tests;
    mod service_tests;
}
