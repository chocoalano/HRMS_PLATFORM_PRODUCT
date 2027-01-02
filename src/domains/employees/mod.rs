//! Employees: their records, import and export, the accounts linked to them and their login access.
//!
//! This is the domain's public contract, and where its ports are wired to what serves them.

// The folders below are declared here, so that they hold only what the architecture draws.

/// HTTP: parse and authorize, call a use case, answer.
pub mod delivery {
    pub mod http {
        pub mod handlers;
        pub mod requests;
        pub mod responses;
    }
}

/// The use cases: what happens, in which order and in which transaction. No pages, no requests.
mod application {
    pub mod commands;
    pub mod jobs;
    pub mod ports;

    pub mod services {
        pub mod browse_employees;
        pub mod change_profile;
        pub mod create_employee;
        pub mod delete_employee;
        pub mod export_employees;
        pub mod export_identities;
        pub mod import_employees;
        pub mod link_account;
        pub mod manage_access;
        pub mod manage_assets;
        pub mod manage_documents;
        pub mod manage_employment;
        pub mod manage_identity;
        pub mod manage_offboarding;
        pub mod manage_permissions;
        pub mod manage_signatures;
        pub mod manage_templates;
        pub mod purge_former;
        pub mod reconcile;
        pub mod report_attention;
        pub mod report_turnover;
        pub mod review_history;
        pub mod send_reminders;
        pub mod share_figures;
        pub mod start_incoming;
        pub mod update_employee;

        pub mod support {
            pub mod add_role;
            pub mod catalog;
            pub mod grant_permission;
            pub mod remove_role;
            pub mod revoke_access;
            pub mod revoke_permission;
        }
    }
}

/// What an employee is and the rules about them, apart from HTTP and storage.
mod domain {
    mod access;
    mod account;
    mod asset;
    mod document;
    mod employee;
    mod employment;
    mod errors;
    mod events;
    mod export;
    mod history;
    mod identity;
    mod offboarding;
    mod oversight;
    mod policies;
    mod profile_change;
    pub mod reminder;
    pub mod repositories;
    mod signature;
    mod support;

    pub use access::{AccessChange, AccessStatus, LoginAccess};
    pub use account::{Account, Member};
    pub use asset::{Asset, AssetDetails, AssetKind, AssetRefusal, AssetStatus, CompanyAsset, Handover, Return};
    pub use document::{Document, DocumentDetails, DocumentKind};
    pub use employee::{Employee, EmployeeCriteria, EmployeeDetails};
    pub use employment::{
        ChangeRefusal, ContractEndProblem, EmployeeStatus, EmploymentChange, EmploymentTerms, EmploymentType, Movement,
        StatusCounts,
    };
    pub use errors::{Conflict, DeletionRefusal, LinkRefusal, PermissionRefusal};
    pub use events::{AuditAction, AuditEntry, EmployeeEvent, EventName, MovementFacts, Snapshot};
    pub use export::{Decision, HOURS_TO_DOWNLOAD, IdentityRequest, RequestState, Wanted};
    pub use history::{FieldChange, HistoryEntry, HistorySource, Note};
    pub use identity::EmployeeIdentity;
    pub use offboarding::{OffboardingItem, OffboardingLine, Tick, access_gone, checklist};
    pub use oversight::{
        AccessRecord, COMPARED, Difference, Duplicate, ImportRun, Issue, MISSING_IN_HRMS, MISSING_IN_SOURCE, RowError,
        SENSITIVE_ACTIONS, SENSITIVE_ELSEWHERE, Source, SourceRow, compare, duplicates,
    };
    pub use policies::{
        ALREADY_WORKING, START_PASSED, access_state, address, conflicts, email_problem, incoming_problem, may_invite,
        movement_only, movement_only_message, nik_taken,
    };
    pub use profile_change::{Evidence, ProfileChange, ProfileRefusal, ProfileRequest, ProfileRequestState};
    pub use reminder::{AGREEMENT_STEPS, ESCALATE_FROM, Reminder, ReminderLine, STEPS, step};
    pub use signature::{
        Applied, LetterValues, PLACEHOLDERS, SignatureReport, SignatureRequest, SignatureState, Template,
        TemplateDetails, fill, placeholders,
    };
    pub use support::{EventDecision, NOT_FOR_SUPPORT, Operation, Spec, SupportOutcome, SupportRefusal};
}

/// How the ports are served: PostgreSQL for storage, HTTP for the platform.
mod infrastructure {
    pub mod encrypted_disk;
    pub mod esign_consumer;
    pub mod mail_notices;
    pub mod mappers;
    pub mod org_people;
    pub mod postgres_access_repository;
    pub mod postgres_account_directory;
    pub mod postgres_asset_repository;
    pub mod postgres_document_repository;
    pub mod postgres_employee_repository;
    pub mod postgres_employment_repository;
    pub mod postgres_export_repository;
    pub mod postgres_history_repository;
    pub mod postgres_identity_repository;
    pub mod postgres_offboarding_repository;
    pub mod postgres_oversight_repository;
    pub mod postgres_permission_repository;
    pub mod postgres_profile_change_repository;
    pub mod postgres_reminder_repository;
    pub mod postgres_signature_repository;
    pub mod records;
    pub mod registered_no_shows;
    pub mod registered_signatures;
    pub mod simulated_signatures;
    pub mod sso_app_access;
    pub mod tenant_journal;
}

#[cfg(test)]
mod tests {
    mod access_tests;
    mod api_tests;
    mod approval_notice_tests;
    mod asset_tests;
    mod audit_tests;
    mod common;
    mod document_tests;
    mod employee_tests;
    mod employment_tests;
    mod export_tests;
    mod history_tests;
    mod identity_tests;
    mod import_tests;
    mod incoming_tests;
    mod linking_tests;
    mod model_tests;
    mod movement_api_tests;
    mod movement_tests;
    mod offboarding_tests;
    mod oversight_tests;
    mod permission_tests;
    mod policy_tests;
    mod profile_change_tests;
    mod profile_tests;
    mod reminder_tests;
    mod report_tests;
    mod repository_tests;
    mod retention_tests;
    mod routes_contract_tests;
    mod service_tests;
    mod share_figures_tests;
    mod signature_tests;
    mod stored_names_tests;
    mod structure_edit_tests;
    mod support_contract_tests;
    mod support_operation_tests;
}

use infrastructure::encrypted_disk::EncryptedDisk;
use infrastructure::mail_notices::MailNotices;
use infrastructure::postgres_access_repository::PostgresAccessRepository;
use infrastructure::postgres_account_directory::PostgresAccountDirectory;
use infrastructure::postgres_asset_repository::PostgresAssetRepository;
use infrastructure::postgres_document_repository::PostgresDocumentRepository;
use infrastructure::postgres_employee_repository::PostgresEmployeeRepository;
use infrastructure::postgres_employment_repository::PostgresEmploymentRepository;
use infrastructure::postgres_export_repository::PostgresExportRepository;
use infrastructure::postgres_history_repository::PostgresHistoryRepository;
use infrastructure::postgres_identity_repository::PostgresIdentityRepository;
use infrastructure::postgres_offboarding_repository::PostgresOffboardingRepository;
use infrastructure::postgres_oversight_repository::PostgresOversightRepository;
use infrastructure::postgres_permission_repository::PostgresPermissionRepository;
use infrastructure::postgres_profile_change_repository::PostgresProfileChangeRepository;
use infrastructure::postgres_reminder_repository::PostgresReminderRepository;
use infrastructure::postgres_signature_repository::PostgresSignatureRepository;
use infrastructure::registered_no_shows::RegisteredNoShows;
use infrastructure::registered_signatures::RegisteredSignatures;
use infrastructure::simulated_signatures::SimulatedSignatures;
use infrastructure::sso_app_access::SsoAppAccess;
use infrastructure::tenant_journal::TenantJournal;

use crate::domains::organization::OrganizationPorts;

pub use application::commands::{COLUMNS, EmployeeFilters, EmployeeForm, IDENTITY_FIELDS, IdentityForm, PTKP_STATUSES};
pub use application::commands::{Starting, SupportCommand};
pub use application::jobs::RevokeAccess;
pub use application::ports::{
    Answer, AppAccess, Files, Journal, NoShows, Notices, OtherSignatures, Ports, SignatureProvider,
};
pub use application::services::export_employees::Employed;
pub use application::services::manage_access::Invitation;
pub use application::services::share_figures::{MovementRow, RosterRow};
pub use application::services::{
    browse_employees, change_profile, create_employee, delete_employee, export_employees, export_identities,
    import_employees, link_account, manage_access, manage_assets, manage_documents, manage_employment, manage_identity,
    manage_offboarding, manage_permissions, manage_signatures, manage_templates, purge_former, reconcile,
    report_attention, report_turnover, review_history, send_reminders, share_figures, start_incoming, support,
    update_employee,
};
pub use domain::repositories::{
    AccessRepository, AccountDirectory, AssetRepository, DocumentRepository, EmployeeRepository, EmploymentRepository,
    ExportRequestRepository, HistoryRepository, IdentityRepository, OffboardingRepository, OversightRepository,
    PermissionRepository, ProfileChangeRepository, ReminderRepository, SignatureRepository,
};
pub use domain::{ALREADY_WORKING, START_PASSED};
pub use domain::{
    AccessChange, AccessRecord, AccessStatus, Account, Applied, Asset, AssetDetails, AssetKind, AssetRefusal,
    AssetStatus, AuditAction, AuditEntry, COMPARED, ChangeRefusal, CompanyAsset, Conflict, ContractEndProblem,
    Decision, DeletionRefusal, Difference, Document, DocumentDetails, DocumentKind, Duplicate, ESCALATE_FROM, Employee,
    EmployeeCriteria, EmployeeDetails, EmployeeEvent, EmployeeIdentity, EmployeeStatus, EmploymentChange,
    EmploymentTerms, EmploymentType, EventName, FieldChange, HOURS_TO_DOWNLOAD, Handover, HistoryEntry, HistorySource,
    IdentityRequest, ImportRun, Issue, LetterValues, LinkRefusal, LoginAccess, MISSING_IN_HRMS, MISSING_IN_SOURCE,
    Member, Movement, MovementFacts, Note, PLACEHOLDERS, PermissionRefusal, Reminder, ReminderLine, RequestState,
    Return, RowError, SENSITIVE_ACTIONS, SENSITIVE_ELSEWHERE, SignatureReport, SignatureRequest, SignatureState,
    Snapshot, Source, SourceRow, StatusCounts, Template, TemplateDetails, Wanted, access_state, compare, conflicts,
    duplicates, email_problem, fill, incoming_problem, may_invite, movement_only, movement_only_message,
};
pub use domain::{EventDecision, NOT_FOR_SUPPORT, Operation, Spec, SupportOutcome, SupportRefusal};
pub use domain::{Evidence, ProfileChange, ProfileRefusal, ProfileRequest, ProfileRequestState};
pub use domain::{OffboardingItem, OffboardingLine, Tick};
pub use infrastructure::esign_consumer::ESignConsumer;
pub use infrastructure::mail_notices::ReminderDigest;
pub use infrastructure::org_people::OrgPeople;
pub use infrastructure::simulated_signatures::ESignWebhook;

/// The tables, for tests that set rows up or look at them. The application goes through the
/// repositories.
pub mod records {
    pub use super::infrastructure::records::{
        CompanyAsset, DocumentTemplate, Employee, EmployeeAccess, EmployeeAsset, EmployeeDocument, EmploymentChange,
        ExportRequest, ImportRun, OffboardingTick, ReconciliationIssue, ReminderSent, SignatureEvent, SignatureRequest,
    };
}

/// The ports the use cases work through: the tenant's database, the central accounts and the
/// platform.
pub fn ports() -> impl Ports {
    Wired {
        employees: PostgresEmployeeRepository,
        access: PostgresAccessRepository,
        accounts: PostgresAccountDirectory,
        platform: SsoAppAccess,
        journal: TenantJournal,
        permissions: PostgresPermissionRepository,
        identities: PostgresIdentityRepository,
        profile_changes: PostgresProfileChangeRepository,
        employments: PostgresEmploymentRepository,
        reminders: PostgresReminderRepository,
        notices: MailNotices,
        assets: PostgresAssetRepository,
        documents: PostgresDocumentRepository,
        files: EncryptedDisk,
        history: PostgresHistoryRepository,
        oversight: PostgresOversightRepository,
        export_requests: PostgresExportRepository,
        signatures: PostgresSignatureRepository,
        provider: SimulatedSignatures,
        others: RegisteredSignatures,
        offboarding: PostgresOffboardingRepository,
        no_shows: RegisteredNoShows,
        organization: crate::domains::organization::ports(),
    }
}

struct Wired {
    employees: PostgresEmployeeRepository,
    access: PostgresAccessRepository,
    accounts: PostgresAccountDirectory,
    platform: SsoAppAccess,
    journal: TenantJournal,
    permissions: PostgresPermissionRepository,
    identities: PostgresIdentityRepository,
    profile_changes: PostgresProfileChangeRepository,
    employments: PostgresEmploymentRepository,
    reminders: PostgresReminderRepository,
    notices: MailNotices,
    assets: PostgresAssetRepository,
    documents: PostgresDocumentRepository,
    files: EncryptedDisk,
    history: PostgresHistoryRepository,
    oversight: PostgresOversightRepository,
    export_requests: PostgresExportRepository,
    signatures: PostgresSignatureRepository,
    provider: SimulatedSignatures,
    others: RegisteredSignatures,
    offboarding: PostgresOffboardingRepository,
    no_shows: RegisteredNoShows,
    organization: OrganizationPorts,
}

impl Ports for Wired {
    type Employees = PostgresEmployeeRepository;
    type Access = PostgresAccessRepository;
    type Accounts = PostgresAccountDirectory;
    type Platform = SsoAppAccess;
    type Journal = TenantJournal;
    type Permissions = PostgresPermissionRepository;
    type Identities = PostgresIdentityRepository;
    type ProfileChanges = PostgresProfileChangeRepository;
    type Employments = PostgresEmploymentRepository;
    type Reminders = PostgresReminderRepository;
    type Notices = MailNotices;
    type Assets = PostgresAssetRepository;
    type Documents = PostgresDocumentRepository;
    type Files = EncryptedDisk;
    type History = PostgresHistoryRepository;
    type Oversight = PostgresOversightRepository;
    type ExportRequests = PostgresExportRepository;
    type Signatures = PostgresSignatureRepository;
    type Provider = SimulatedSignatures;
    type Others = RegisteredSignatures;
    type Offboarding = PostgresOffboardingRepository;
    type NoShows = RegisteredNoShows;

    fn employees(&self) -> &Self::Employees {
        &self.employees
    }

    fn access(&self) -> &Self::Access {
        &self.access
    }

    fn accounts(&self) -> &Self::Accounts {
        &self.accounts
    }

    fn platform(&self) -> &Self::Platform {
        &self.platform
    }

    fn journal(&self) -> &Self::Journal {
        &self.journal
    }

    fn permissions(&self) -> &Self::Permissions {
        &self.permissions
    }

    fn identities(&self) -> &Self::Identities {
        &self.identities
    }

    fn profile_changes(&self) -> &Self::ProfileChanges {
        &self.profile_changes
    }

    fn employments(&self) -> &Self::Employments {
        &self.employments
    }

    fn reminders(&self) -> &Self::Reminders {
        &self.reminders
    }

    fn notices(&self) -> &Self::Notices {
        &self.notices
    }

    fn assets(&self) -> &Self::Assets {
        &self.assets
    }

    fn documents(&self) -> &Self::Documents {
        &self.documents
    }

    fn files(&self) -> &Self::Files {
        &self.files
    }

    fn history(&self) -> &Self::History {
        &self.history
    }

    fn oversight(&self) -> &Self::Oversight {
        &self.oversight
    }

    fn export_requests(&self) -> &Self::ExportRequests {
        &self.export_requests
    }

    fn signatures(&self) -> &Self::Signatures {
        &self.signatures
    }

    fn provider(&self) -> &Self::Provider {
        &self.provider
    }

    fn others(&self) -> &Self::Others {
        &self.others
    }

    fn offboarding(&self) -> &PostgresOffboardingRepository {
        &self.offboarding
    }

    fn no_shows(&self) -> &Self::NoShows {
        &self.no_shows
    }

    fn organization(&self) -> &OrganizationPorts {
        &self.organization
    }
}
