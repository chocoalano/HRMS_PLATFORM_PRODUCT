//! Analytics: the dashboard and the list of where to start, and the catalog of metrics with what each
//! tenant decided about it: who answers for a metric, which version of it was certified, and the few
//! settings of analytics. It reads the other domains' datasets (`Feeds`) through the view the server
//! derives for each reader (`Audiences`), and works the metrics out of the rows.
//!
//! The catalog is code (`domain/metrics.rs`). A figure is certified against a version of its formula;
//! money and the law are not shown as figures, and cannot be exported, until they are.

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
        pub mod audit_privileges;
        pub mod build_dashboard;
        pub mod compute_metrics;
        pub mod derive_audience;
        pub mod export_reports;
        pub mod get_started;
        pub mod govern_audit;
        pub mod manage_catalog;
        pub mod manage_reports;
        pub mod manage_settings;
        pub mod read_dataset;
        pub mod read_export_log;
        pub mod read_trail;
        pub mod run_reports;
        pub mod scan_access;
    }
}

mod domain {
    pub mod anomaly;
    pub mod audience;
    pub mod certification;
    pub mod dashboard;
    pub mod dataset;
    pub mod datasets;
    pub mod errors;
    pub mod events;
    pub mod export;
    pub mod export_log;
    pub mod fields;
    pub mod governance;
    pub mod lineage;
    pub mod metrics;
    pub mod policies;
    pub mod privacy;
    pub mod report;
    pub mod repositories;
    pub mod run;
    pub mod settings;
    pub mod taxonomy;
    pub mod trail;

    pub use audience::{Audience, Reach, audience_of};
    pub use certification::{
        CertState, Certification, Standing, effective_state, is_official, may_certify, may_export, standing,
    };
    pub use dashboard::Persona;
    pub use dataset::{
        ATS_PIPELINE, ATS_REQUISITIONS, ATTENDANCE_MONTHLY, Condition, DatasetSpec, EMPLOYEES_MOVEMENTS,
        EMPLOYEES_ROSTER, Feed, FeedQuery, FieldKind, FieldSpec, Filter, LEAVE_BALANCES, LEAVE_REQUESTS,
        LMS_ENROLLMENTS, OVERTIME_MONTHLY, PAYROLL_PEOPLE, PAYROLL_PERIODS, PERFORMANCE_GOALS, PERFORMANCE_RESULTS,
        PERFORMANCE_REVIEWS, Period, ROW_LIMIT, Row, TOO_MANY_ROWS, Value, dataset, datasets,
    };
    pub use datasets::{Allowlist, allowlist, allowlists};
    pub use errors::AnalyticsRefusal;
    pub use events::{AuditAction, AuditEntry};
    pub use export::{
        DOWNLOADS, ExportFormat, ExportRefusal, Gate, Grant, GrantState, HOURS_TO_DOWNLOAD, Holds, NewGrant, Verdict,
        gate,
    };
    pub use fields::{Classification, Field, highest};
    pub use lineage::Lineage;
    pub use metrics::{
        Aggregate, Freshness, MetricClass, MetricDefinition, MetricKey, OwnerRole, Sensitivity, catalog, definition,
    };
    pub use privacy::{Cell, Shown, suppress};
    pub use report::{
        AggregateFn, Aggregation, Checked, Definition, Direction, NewReport, Operand, Order, Report, ReportFilter,
        ReportRefusal, ReportSpec, Version, Visibility, check_filters, class_of, validate,
    };
    pub use repositories::{
        CertificationRepository, GrantRepository, ReportRepository, RunRepository, SettingsRepository,
    };
    pub use run::{
        EffectiveScope, Label, NewRun, Outcome, PREVIEW_ROWS, Run, RunKind, RunParams, RunPeriod, RunRefusal,
        RunStatus, STUCK_AFTER_MINUTES, Table, between, label_of, shape,
    };
    pub use settings::{AccessWatch, Settings, WorkingHours};
}

mod infrastructure {
    pub mod ats_feed;
    pub mod attendance_feed;
    pub mod audiences;
    pub mod bell_team;
    pub mod employees_feed;
    pub mod feeds;
    pub mod leave_feed;
    pub mod lms_feed;
    pub mod mappers;
    pub mod overtime_feed;
    pub mod payroll_feed;
    pub mod performance_feed;
    pub mod permission_holders;
    pub mod platform_accounts;
    pub mod postgres_anomaly_repository;
    pub mod postgres_audit_reader;
    pub mod postgres_certification_repository;
    pub mod postgres_governance_repository;
    pub mod postgres_grant_repository;
    pub mod postgres_report_repository;
    pub mod postgres_run_repository;
    pub mod postgres_settings_repository;
    pub mod records;
    pub mod run_files;
    pub mod tenant_journal;
    pub mod viewers;
}

use infrastructure::audiences::ReaderAudiences;
use infrastructure::bell_team::BellTeam;
use infrastructure::feeds::SourceFeeds;
use infrastructure::permission_holders::PermissionHolders;
use infrastructure::platform_accounts::PlatformAccounts;
use infrastructure::postgres_anomaly_repository::PostgresAnomalyRepository;
use infrastructure::postgres_audit_reader::PostgresAuditReader;
use infrastructure::postgres_certification_repository::PostgresCertificationRepository;
use infrastructure::postgres_governance_repository::PostgresGovernanceRepository;
use infrastructure::postgres_grant_repository::PostgresGrantRepository;
use infrastructure::postgres_report_repository::PostgresReportRepository;
use infrastructure::postgres_run_repository::PostgresRunRepository;
use infrastructure::postgres_settings_repository::PostgresSettingsRepository;
use infrastructure::run_files::SealedOutputs;
use infrastructure::tenant_journal::TenantJournal;
use infrastructure::viewers::ReaderViewers;

pub use application::commands::DecideFinding;
pub use application::commands::{
    AssignOwner, Certify, Correct, DecideExport, PlaceHold, ReleaseHold, RequestExport, Ruling, RunReport, SaveReport,
    SetRetention, TakeExport,
};
pub use application::jobs::{RunReportJob, ScanTenantJob};
pub use application::ports::{Accounts, Audiences, Feeds, Holders, Journal, Outputs, Ports, Scoped, Team, Viewers};
pub use application::services::compute_metrics::{
    BranchFigure, BranchReading, DepartmentReading, Figure, FunnelStage, Reader, Reading, Slice, Variance,
};
pub use application::services::export_reports::Taken;
pub use application::services::manage_catalog::Entry;
pub use application::services::read_dataset::Dataset;
pub use application::services::run_reports::Previewed;
pub use application::services::scan_access::Scanned;
pub use application::services::{audit_privileges, scan_access};
pub use application::services::{
    build_dashboard, compute_metrics, derive_audience, export_reports, govern_audit, manage_catalog, manage_reports,
    manage_settings, read_dataset, read_export_log, read_trail, run_reports,
};
pub use domain::Persona;
pub use domain::anomaly::{
    AccessSample, AnomalyRefusal, Finding, Hit, Privilege, PrivilegeReport, Route, Rule, Severity,
    Status as FindingStatus, Thresholds,
};
pub use domain::export_log::{
    Entry as LogEntry, Kind as ExportKind, Log, LogRefusal, Query as LogQuery, RequestRow, Source as LogSource,
    TrailRow,
};
pub use domain::governance::{
    AuditRefusal, Correction, CorrectionKind, Disposable, DisposableReport, Hold, HoldScope, MAX_RETENTION_YEARS,
    MIN_RETENTION_YEARS, NewCorrection, NewHold, Release, Retention,
};
pub use domain::repositories::AnomalyRepository;
pub use domain::repositories::{AuditReader, GovernanceRepository};
pub use domain::taxonomy::{
    Category, Classified, GATED_EXPORTS, OUTSIDE_EVENTS, Object, SENSITIVE_ACTIONS, SENSITIVE_ELSEWHERE,
    SENSITIVE_EXPORTS_ALSO, actions_of, category_of, classify, is_sensitive, known_actions, label_of as action_label,
    leaves_without_gate, object_of,
};
pub use domain::trail::{
    Actor, Chain, Directory, Entry as TrailEntry, Hop, HopSource, Page, Raw, RawHop, Staff, Subject, TrailFilter,
    TrailRefusal, Viewer, mask,
};
pub use domain::{
    ATS_PIPELINE, ATS_REQUISITIONS, ATTENDANCE_MONTHLY, AccessWatch, Aggregate, AnalyticsRefusal, Audience,
    AuditAction, AuditEntry, Cell, CertState, Certification, CertificationRepository, Condition, DatasetSpec,
    EMPLOYEES_MOVEMENTS, EMPLOYEES_ROSTER, Feed, FeedQuery, FieldKind, FieldSpec, Filter, Freshness, LEAVE_BALANCES,
    LEAVE_REQUESTS, LMS_ENROLLMENTS, Lineage, MetricClass, MetricDefinition, MetricKey, OVERTIME_MONTHLY, OwnerRole,
    PAYROLL_PEOPLE, PAYROLL_PERIODS, PERFORMANCE_GOALS, PERFORMANCE_RESULTS, PERFORMANCE_REVIEWS, Period, ROW_LIMIT,
    Reach, Row, Sensitivity, Settings, SettingsRepository, Shown, Standing, TOO_MANY_ROWS, Value, WorkingHours,
    audience_of, catalog, dataset, datasets, definition, effective_state, is_official, may_certify, may_export,
    standing, suppress,
};
pub use domain::{
    AggregateFn, Aggregation, Allowlist, Checked, Classification, Definition, Direction, Field, NewReport, Operand,
    Order, Report, ReportFilter, ReportRefusal, ReportRepository, ReportSpec, Version, Visibility, allowlist,
    allowlists, check_filters, class_of, highest, validate,
};
pub use domain::{
    DOWNLOADS, ExportFormat, ExportRefusal, Gate, Grant, GrantRepository, GrantState, HOURS_TO_DOWNLOAD, Holds,
    NewGrant, Verdict, gate,
};
pub use domain::{
    EffectiveScope, Label, NewRun, Outcome, PREVIEW_ROWS, Run, RunKind, RunParams, RunPeriod, RunRefusal,
    RunRepository, RunStatus, STUCK_AFTER_MINUTES, Table, between, label_of, shape,
};

/// The ports the use cases work through: the tenant's database and the platform's permissions.
pub fn ports() -> impl Ports {
    Wired {
        certifications: PostgresCertificationRepository,
        settings: PostgresSettingsRepository,
        reports: PostgresReportRepository,
        runs: PostgresRunRepository,
        outputs: SealedOutputs,
        accounts: PlatformAccounts,
        journal: TenantJournal,
        holders: PermissionHolders,
        audiences: ReaderAudiences,
        feeds: SourceFeeds,
        grants: PostgresGrantRepository,
        team: BellTeam,
        trail: PostgresAuditReader,
        governance: PostgresGovernanceRepository,
        viewers: ReaderViewers,
        anomalies: PostgresAnomalyRepository,
    }
}

struct Wired {
    certifications: PostgresCertificationRepository,
    settings: PostgresSettingsRepository,
    reports: PostgresReportRepository,
    runs: PostgresRunRepository,
    outputs: SealedOutputs,
    accounts: PlatformAccounts,
    journal: TenantJournal,
    holders: PermissionHolders,
    audiences: ReaderAudiences,
    feeds: SourceFeeds,
    grants: PostgresGrantRepository,
    team: BellTeam,
    trail: PostgresAuditReader,
    governance: PostgresGovernanceRepository,
    viewers: ReaderViewers,
    anomalies: PostgresAnomalyRepository,
}

impl Ports for Wired {
    type Certifications = PostgresCertificationRepository;
    type Settings = PostgresSettingsRepository;
    type Definitions = PostgresReportRepository;
    type Runs = PostgresRunRepository;
    type Outputs = SealedOutputs;
    type Accounts = PlatformAccounts;
    type Journal = TenantJournal;
    type Holders = PermissionHolders;
    type Audiences = ReaderAudiences;
    type Feeds = SourceFeeds;
    type Grants = PostgresGrantRepository;
    type Team = BellTeam;
    type Trail = PostgresAuditReader;
    type Governance = PostgresGovernanceRepository;
    type Viewers = ReaderViewers;
    type Anomalies = PostgresAnomalyRepository;

    fn certifications(&self) -> &Self::Certifications {
        &self.certifications
    }

    fn settings(&self) -> &Self::Settings {
        &self.settings
    }

    fn definitions(&self) -> &Self::Definitions {
        &self.reports
    }

    fn runs(&self) -> &Self::Runs {
        &self.runs
    }

    fn outputs(&self) -> &Self::Outputs {
        &self.outputs
    }

    fn accounts(&self) -> &Self::Accounts {
        &self.accounts
    }

    fn journal(&self) -> &Self::Journal {
        &self.journal
    }

    fn holders(&self) -> &Self::Holders {
        &self.holders
    }

    fn audiences(&self) -> &Self::Audiences {
        &self.audiences
    }

    fn feeds(&self) -> &Self::Feeds {
        &self.feeds
    }

    fn grants(&self) -> &Self::Grants {
        &self.grants
    }

    fn team(&self) -> &Self::Team {
        &self.team
    }

    fn trail(&self) -> &Self::Trail {
        &self.trail
    }

    fn governance(&self) -> &Self::Governance {
        &self.governance
    }

    fn viewers(&self) -> &Self::Viewers {
        &self.viewers
    }

    fn anomalies(&self) -> &Self::Anomalies {
        &self.anomalies
    }
}

#[cfg(test)]
mod tests {
    mod anomaly_tests;
    mod ats_metric_tests;
    mod attendance_metric_tests;
    mod audience_tests;
    mod catalog_tests;
    mod dashboard_card_tests;
    mod dashboard_tests;
    mod dataset_isolation_tests;
    mod export_log_tests;
    mod export_tests;
    mod feed_tests;
    mod governance_tests;
    mod http_audit_tests;
    mod http_dashboard_tests;
    mod http_tests;
    mod leave_metric_tests;
    mod lms_metric_tests;
    mod metric_tests;
    mod overtime_metric_tests;
    mod payroll_metric_tests;
    mod performance_metric_tests;
    mod privilege_tests;
    mod report_definition_tests;
    mod repository_tests;
    mod run_tests;
    mod service_tests;
    mod settings_tests;
    mod taxonomy_tests;
    mod trail_tests;
}
