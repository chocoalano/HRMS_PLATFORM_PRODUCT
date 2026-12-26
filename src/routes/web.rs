use laravel::auth::Authenticate;
use laravel::http::middleware::{CacheHeaders, LimitUploads, Timeout};
use laravel::prelude::*;
use laravel::routing::resource;
use laravel::time::ToSpan;
use sso_sas::Verify;

use crate::domains::analytics::delivery::http::handlers::{
    analytics_settings, anomaly_findings, audit_chains, audit_corrections, audit_legal_holds, audit_retention,
    audit_trails, dashboards, export_logs, metric_certifications, metric_details, metric_owners, privilege_audits,
    report_approvals, report_exports, report_previews, report_runs, report_shares, reports as analytics_reports,
    run_files,
};
use crate::domains::approvals::delivery::http::handlers::{
    approval_limits, approval_reports, approval_rules, approvals as approval_inbox,
};
use crate::domains::ats::delivery::http::handlers::{
    application_moves, application_offers, application_shared_cvs, application_withdrawals, applications,
    candidate_consent_evidence, candidate_consents, candidate_cvs, candidate_data_requests, candidate_import_templates,
    candidate_imports, candidate_merges, candidate_searches, candidate_shared_cvs, candidate_talent_pool, candidates,
    conversions, interview_calendars, interviews, my_interviews, offer_decisions, offer_dispatches, offer_letters,
    offer_responses, offer_submissions, offer_withdrawals, offers, onboarding_activations, onboarding_invitations,
    onboarding_task_completions, onboarding_task_evidence, onboarding_task_owners, onboarding_tasks,
    onboarding_templates, onboardings, pipeline_stage_orders, pipeline_stages, pipelines, recruitment_report_files,
    recruitment_reports, requisition_channel_posts, requisition_closures, requisition_decisions, requisition_status,
    requisition_submissions, requisitions, retention_settings, scorecards, source_costs, talent_pool,
};
use crate::domains::attendance::delivery::http::handlers::{
    approvals, attendance, clock_ins, clock_outs, company_networks, correction_evidence, corrections, faces, holidays,
    kiosk_tokens, kiosks, machine_log_previews, machine_log_profiles, machine_logs, machine_pins, machine_resends,
    machines, punch_reviews, punch_selfies, report_recaps, reports as attendance_reports,
    retention as attendance_retention, roster_copies, roster_entries, rosters, setup, shifts, site_assignments, sites,
    swap_decisions, swaps, work_week,
};
use crate::domains::cash_advance::delivery::http::handlers::{
    cash_advance_decisions, cash_advance_disbursements, cash_advance_policies, cash_advance_postponements,
    cash_advance_requests, cash_advance_settlements, cash_advance_waivers, cash_advances,
};
use crate::domains::earned_wage::delivery::http::handlers::{
    earned_wage_closures, earned_wage_confirmations, earned_wage_consents, earned_wage_exceptions,
    earned_wage_exposure, earned_wage_exposure_exports, earned_wage_refreshes, earned_wage_settings,
    earned_wage_withdrawals, earned_wages,
};
use crate::domains::employees::delivery::http::handlers::{
    asset_returns, assets, company_assets, document_templates, documents, employee_access, employee_access_logs,
    employee_accounts, employee_exports, employee_identities, employee_import_templates, employee_imports,
    employee_invitations, employee_reconciliations, employee_reports, employee_retention, employee_revocations,
    employees, employment_approvals, employment_changes, identity_export_files, identity_export_requests, offboarding,
    own_documents, own_profile_changes, own_signature_refusals, own_signature_requests, own_signatures, people,
    profile_change_decisions, profile_change_evidence, profile_changes, profiles, signature_dispatches,
    signature_requests,
};
use crate::domains::integrations::delivery::http::handlers::{
    accounting_deliveries, accounting_delivery_resends, accounting_endpoint_tests, accounting_endpoints,
    dead_letter_resends, dead_letters, incident_acknowledgements, incident_mitigations, incident_resolutions,
    incidents, integration_health, receipt_readers, reconciliation_redeliveries, reconciliations, sla_targets,
    subscription_activations, subscription_secrets, subscriptions,
};
use crate::domains::leave::delivery::http::handlers::{
    time_off, time_off_admin, time_off_attachments, time_off_calendar, time_off_collective_days, time_off_decisions,
    time_off_grants, time_off_requests, time_off_types,
};
use crate::domains::lms::delivery::http::handlers::{
    assignment_rules, certificate_files, certificates, chapter_positions, chapters, course_archivals,
    course_publications, course_quizzes, course_settings, course_versions, courses, enrollments, extra_attempts,
    heartbeats, learning, learning_reports, lesson_completions, lesson_files, lesson_positions, lessons, my_learning,
    question_archivals, questions, quiz, quiz_attempts, quiz_submissions, version_moves,
};
use crate::domains::organization::delivery::http::handlers::{
    announcement_attachments, announcement_publications, announcement_reads, announcement_votes, announcements,
};
use crate::domains::organization::delivery::http::handlers::{
    charts, delegations, departments, organization, positions, reporting_line_decisions, reporting_lines, reports,
    team, time_zones,
};
use crate::domains::overtime::delivery::http::handlers::{
    overtime, overtime_decisions, overtime_requests, overtime_rules,
};
use crate::domains::payroll::delivery::http::handlers::{
    payroll, payroll_acknowledgements, payroll_bpa1_files, payroll_cutoff_exports, payroll_cutoffs, payroll_exceptions,
    payroll_export_files, payroll_exports, payroll_locks, payroll_reconciliation_files, payroll_reconciliations,
    payroll_reopenings, payroll_report_files, payroll_reports, payroll_salaries, payroll_settings,
    payroll_unsent_deliveries, payroll_withholding_files, payroll_withholdings, payslips,
};
use crate::domains::performance::delivery::http::handlers::{
    action_item_statuses, action_items, calibration, checkin_evidence, checkins, committee_members, competencies,
    cycle_advancements, cycle_competencies, cycle_participants, cycle_results, cycles, feedback, goals, kudos,
    meeting_statuses, my_goals, my_result, my_reviews, nine_box, one_on_ones, peer_proposals, performance_reports,
    plan_decisions, plan_submissions, potentials, private_notes, result_acknowledgements, review_submissions, reviews,
    team_goals,
};
use crate::domains::reimbursement::delivery::http::handlers::{
    reimbursement_categories, reimbursement_claims, reimbursement_decisions, reimbursement_payments,
    reimbursement_receipt_readings, reimbursement_receipts, reimbursements,
};
use crate::domains::statutory::delivery::http::handlers::{
    statutory_default_rates, statutory_employees, statutory_holidays, statutory_rate_tables, statutory_rates,
    statutory_settings,
};
use crate::shared::auth::User;
use crate::shared::auth::handlers::{sessions, welcomes};
use crate::shared::auth::inertia::share_auth;
use crate::shared::notifications::handlers::{
    notification_delivery_retries, notification_preferences, notification_reads, notification_settings,
    notification_templates, notifications,
};
use crate::shared::tenancy::handlers::workspaces;
use crate::shared::tenancy::middleware::resolve_workspace;

pub fn routes(route: &mut Router) {
    route.get("/", welcomes::show);
    route.get("/login", sessions::login);

    // What a signed-in person sees is theirs alone: no browser keeps a copy once they sign out.
    let signed_in = (
        Authenticate,
        Verify::<User>::new(),
        share_auth,
        CacheHeaders::new().private().no_store(),
    );
    route.middleware(signed_in).group(|route| {
        route.get("/workspaces", workspaces::index);
        route.post("/workspace", workspaces::store);

        // Everything below works on a tenant's data, so it needs the tenant the platform allows.
        route.middleware(resolve_workspace).group(|route| {
            route.get("/dashboard", dashboards::show);
            route.get("/analytics/metrics/{metric}", metric_details::show);
            route.get("/analytics/catalog", metric_certifications::index);
            route.put("/analytics/catalog/{metric}", metric_certifications::update);
            route.put("/analytics/catalog/{metric}/owner", metric_owners::update);

            route.get("/analytics/reports", analytics_reports::index);
            route.post("/analytics/reports", analytics_reports::store);
            route.get("/analytics/reports/{report}", analytics_reports::show);
            route.put("/analytics/reports/{report}", analytics_reports::update);
            route.delete("/analytics/reports/{report}", analytics_reports::destroy);
            route.put("/analytics/reports/{report}/visibility", report_shares::update);
            route.post("/analytics/reports/{report}/previews", report_previews::store);
            route.post("/analytics/reports/{report}/runs", report_runs::store);
            route.get("/analytics/approvals", report_approvals::index);
            route.get("/analytics/settings", analytics_settings::show);
            route.put("/analytics/settings", analytics_settings::update);
            route.get("/analytics/runs/{run}", report_runs::show);
            route.get("/analytics/runs/{run}/file", run_files::show);
            route.post("/analytics/runs/{run}/exports", report_exports::store);
            route.put("/analytics/runs/{run}/exports/{export}", report_exports::update);
            route.get("/audit/exports", export_logs::index);
            route.get("/audit/trail", audit_trails::index);
            route.get("/audit/trail/chain/{correlation}", audit_chains::show);
            route.post("/audit/trail/{event}/corrections", audit_corrections::store);
            route.get("/audit/anomalies", anomaly_findings::index);
            route.put("/audit/anomalies/{finding}", anomaly_findings::update);
            route.get("/audit/privileges", privilege_audits::index);
            route.get("/audit/retention", audit_retention::index);
            route.put("/audit/retention/{category}", audit_retention::update);
            route.post("/audit/retention/holds", audit_legal_holds::store);
            route.put("/audit/retention/holds/{hold}", audit_legal_holds::update);

            route.get("/notifications", notifications::index);
            route.put("/notifications/{notification}", notifications::update);
            route.put("/notification-preferences", notification_preferences::update);
            route.put("/notification-settings", notification_settings::update);
            route.put("/notification-templates/{kind}", notification_templates::update);
            route.post(
                "/notification-deliveries/{delivery}/retry",
                notification_delivery_retries::store,
            );
            route.put("/notification-deliveries/retry", notification_delivery_retries::update);
            route.post("/notification-reads", notification_reads::store);

            resource!(employees);
            route.post("/employees/{employee}/employment-changes", employment_changes::store);
            route.delete(
                "/employees/{employee}/employment-changes/{change}",
                employment_changes::destroy,
            );
            route.post("/employees/{employee}/documents", documents::store);
            route.get("/employees/{employee}/documents/{document}", documents::show);
            route.delete("/employees/{employee}/documents/{document}", documents::destroy);
            route.post("/employees/{employee}/offboarding/{item}", offboarding::store);
            route.delete("/employees/{employee}/offboarding/{item}", offboarding::destroy);
            route.post("/employees/{employee}/assets", assets::store);
            route.post("/employees/{employee}/assets/{asset}/return", asset_returns::store);
            route.get("/company-assets", company_assets::index);
            route.post("/company-assets", company_assets::store);
            route.put("/company-assets/{asset}", company_assets::update);
            route.put("/employees/{employee}/account", employee_accounts::update);
            route.delete("/employees/{employee}/account", employee_accounts::destroy);
            route.post("/employees/{employee}/access", employee_access::store);
            route.delete("/employees/{employee}/access", employee_access::destroy);
            route.get("/employees/{employee}/identity/edit", employee_identities::edit);
            route.put("/employees/{employee}/identity", employee_identities::update);
            route.post("/employee-access", employee_invitations::store);
            route.post("/employee-revocations", employee_revocations::store);

            route.get("/employee-exports", employee_exports::index);
            route.post("/identity-export-requests", identity_export_requests::store);
            route.put("/identity-export-requests/{request}", identity_export_requests::update);
            route.get("/identity-export-requests/{request}/file", identity_export_files::show);
            route.get("/employee-reports", employee_reports::index);
            route.put("/employee-reports/retention", employee_retention::update);
            route.get("/employee-access-logs", employee_access_logs::index);
            route.get("/employee-reconciliations", employee_reconciliations::index);
            route.post("/employee-reconciliations", employee_reconciliations::store);
            route.put("/employee-reconciliations/{issue}", employee_reconciliations::update);
            route.get("/employee-imports/create", employee_imports::create);
            route.post("/employee-imports", employee_imports::store);
            route.get("/employee-import-templates", employee_import_templates::index);

            route.get("/announcements", announcements::index);
            route.post("/announcements", announcements::store);
            route.put("/announcements/{announcement}", announcements::update);
            route.delete("/announcements/{announcement}", announcements::destroy);
            route.post(
                "/announcements/{announcement}/publish",
                announcement_publications::store,
            );
            route.put("/announcements/{announcement}/read", announcement_reads::update);
            route.put("/announcements/{announcement}/vote", announcement_votes::update);
            route.get(
                "/announcements/{announcement}/attachment",
                announcement_attachments::show,
            );
            route.get("/organization", organization::index);
            route.get("/organization/chart", charts::index);
            route.get("/organization/reports", reports::index);
            route.get("/organization/time-zone", time_zones::show);
            route.put("/organization/time-zone", time_zones::update);
            route.get("/team", team::index);
            route.get("/employment-approvals", employment_approvals::index);
            route.put("/employment-approvals/{change}", employment_approvals::update);
            route.post("/organization/departments", departments::store);
            route.put("/organization/departments/{department}", departments::update);
            route.delete("/organization/departments/{department}", departments::destroy);
            route.post("/organization/positions", positions::store);
            route.put("/organization/positions/{position}", positions::update);
            route.delete("/organization/positions/{position}", positions::destroy);
            route.post("/organization/reporting-lines", reporting_lines::store);
            route.put("/organization/reporting-lines/{line}", reporting_lines::update);
            route.put(
                "/organization/reporting-line-decisions/{line}",
                reporting_line_decisions::update,
            );
            route.post("/organization/delegations", delegations::store);
            route.delete("/organization/delegations/{delegation}", delegations::destroy);

            route.get("/approvals", approval_inbox::index);
            route.put("/approval-rules", approval_rules::update);
            route.put("/approval-limits", approval_limits::update);
            route.get("/approval-reports", approval_reports::index);

            route.get("/time-off", time_off::index);
            route.get("/time-off/calendar", time_off_calendar::index);
            route.post("/time-off/requests", time_off_requests::store);
            route.delete("/time-off/requests/{request}", time_off_requests::destroy);
            route.get("/time-off/requests/{request}/attachment", time_off_attachments::show);
            route.put("/time-off/request-decisions/{request}", time_off_decisions::update);
            route.get("/time-off/admin", time_off_admin::index);
            route.post("/time-off/types", time_off_types::store);
            route.put("/time-off/types/{type}", time_off_types::update);
            route.delete("/time-off/types/{type}", time_off_types::destroy);
            route.post("/time-off/default-types", time_off_types::defaults::store);
            route.post("/time-off/grants", time_off_grants::store);
            route.post("/time-off/collective-days", time_off_collective_days::store);
            route.delete("/time-off/collective-days/{day}", time_off_collective_days::destroy);

            route.get("/overtime", overtime::index);
            route.post("/overtime/requests", overtime_requests::store);
            route.delete("/overtime/requests/{request}", overtime_requests::destroy);
            route.put("/overtime/request-decisions/{request}", overtime_decisions::update);
            route.put("/overtime/rules", overtime_rules::update);

            route.get("/reimbursements", reimbursements::index);
            route.post("/reimbursements/claims", reimbursement_claims::store);
            route.delete("/reimbursements/claims/{claim}", reimbursement_claims::destroy);
            route.get("/reimbursements/receipts/{claim}", reimbursement_receipts::show);
            route.post(
                "/reimbursements/receipt-readings",
                reimbursement_receipt_readings::store,
            );
            route.put(
                "/reimbursements/request-decisions/{claim}",
                reimbursement_decisions::update,
            );
            route.post("/reimbursements/payments/{claim}", reimbursement_payments::store);
            route.post("/reimbursements/categories", reimbursement_categories::store);
            route.put(
                "/reimbursements/categories/{category}",
                reimbursement_categories::update,
            );
            route.delete(
                "/reimbursements/categories/{category}",
                reimbursement_categories::destroy,
            );

            route.get("/cash-advances", cash_advances::index);
            route.post("/cash-advances/requests", cash_advance_requests::store);
            route.delete("/cash-advances/requests/{request}", cash_advance_requests::destroy);
            route.put(
                "/cash-advances/request-decisions/{request}",
                cash_advance_decisions::update,
            );
            route.post(
                "/cash-advances/disbursements/{request}",
                cash_advance_disbursements::store,
            );
            route.post("/cash-advances/settlements/{request}", cash_advance_settlements::store);
            route.post(
                "/cash-advances/postponements/{installment}",
                cash_advance_postponements::store,
            );
            route.post("/cash-advances/waivers/{installment}", cash_advance_waivers::store);
            route.put("/cash-advances/policy", cash_advance_policies::update);

            route.get("/ats/requisitions", requisitions::index);
            route.get("/ats/requisitions/{requisition}", requisitions::show);
            route.post("/ats/requisitions", requisitions::store);
            route.put("/ats/requisitions/{requisition}", requisitions::update);
            route.post(
                "/ats/requisitions/{requisition}/submission",
                requisition_submissions::store,
            );
            route.put(
                "/ats/requisition-decisions/{requisition}",
                requisition_decisions::update,
            );
            route.post("/ats/requisition-status/{requisition}", requisition_status::store);
            route.get("/ats/candidates", candidates::index);
            route.get("/ats/candidates/{candidate}", candidates::show);
            route.post("/ats/candidates", candidates::store);
            route.put("/ats/candidates/{candidate}", candidates::update);
            route.post("/ats/candidate-searches", candidate_searches::store);
            route.get("/ats/candidates/{candidate}/cv", candidate_cvs::show);
            route.post("/ats/candidates/{candidate}/cv", candidate_cvs::store);
            route.post("/ats/candidates/{candidate}/consents", candidate_consents::store);
            route.get(
                "/ats/candidates/{candidate}/consents/{consent}/evidence",
                candidate_consent_evidence::show,
            );
            route.put("/ats/candidates/{candidate}/talent-pool", candidate_talent_pool::update);
            route.post("/ats/candidates/{candidate}/merges", candidate_merges::store);
            route.get("/ats/candidate-imports", candidate_imports::create);
            route.get("/ats/candidate-imports/template", candidate_import_templates::show);
            route.post("/ats/candidate-imports", candidate_imports::store);
            route.get("/ats/pipelines/{requisition}", pipelines::show);
            route.post("/ats/pipelines/{requisition}/stages", pipeline_stages::store);
            route.put("/ats/pipelines/{requisition}/stages/{stage}", pipeline_stages::update);
            route.delete("/ats/pipelines/{requisition}/stages/{stage}", pipeline_stages::destroy);
            route.put(
                "/ats/pipelines/{requisition}/stage-order",
                pipeline_stage_orders::update,
            );
            route.post("/ats/applications", applications::store);
            route.get("/ats/applications/{application}", applications::show);
            route.post("/ats/applications/{application}/moves", application_moves::store);
            route.post(
                "/ats/applications/{application}/withdrawals",
                application_withdrawals::store,
            );
            route.post("/ats/applications/{application}/interviews", interviews::store);
            route.put("/ats/interviews/{interview}", interviews::update);
            route.delete("/ats/interviews/{interview}", interviews::destroy);
            route.get("/ats/interviews/{interview}/calendar", interview_calendars::show);
            route.post("/ats/interviews/{interview}/scorecard", scorecards::store);
            route.get("/ats/my-interviews", my_interviews::index);
            route.get("/ats/talent-pool", talent_pool::index);
            route.post("/ats/applications/{application}/offers", application_offers::store);
            route.put("/ats/offers/{offer}", offers::update);
            route.post("/ats/offers/{offer}/submission", offer_submissions::store);
            route.put("/ats/offer-decisions/{offer}", offer_decisions::update);
            route.post("/ats/offers/{offer}/dispatch", offer_dispatches::store);
            route.post("/ats/offers/{offer}/response", offer_responses::store);
            route.post("/ats/offers/{offer}/withdrawal", offer_withdrawals::store);
            route.get("/ats/offers/{offer}/letter", offer_letters::show);
            route.get("/ats/applications/{application}/conversion", conversions::create);
            route.post("/ats/applications/{application}/conversion", conversions::store);
            route.get("/ats/onboarding", onboardings::index);
            route.get("/ats/onboarding/{conversion}", onboardings::show);
            route.post("/ats/onboarding/{conversion}/activation", onboarding_activations::store);
            route.post("/ats/onboarding/{conversion}/invitation", onboarding_invitations::store);
            route.get("/ats/onboarding-tasks", onboarding_tasks::index);
            route.put("/ats/onboarding-tasks/{task}/owner", onboarding_task_owners::update);
            route.post(
                "/ats/onboarding-tasks/{task}/completion",
                onboarding_task_completions::store,
            );
            route.get("/ats/onboarding-tasks/{task}/evidence", onboarding_task_evidence::show);
            route.get("/ats/onboarding-templates", onboarding_templates::index);
            route.post("/ats/onboarding-templates", onboarding_templates::store);
            route.delete("/ats/onboarding-templates/{template}", onboarding_templates::destroy);
            route.get("/ats/reports", recruitment_reports::index);
            route.get("/ats/report-files/{section}", recruitment_report_files::show);
            route.post("/ats/source-costs", source_costs::store);
            route.delete("/ats/source-costs/{cost}", source_costs::destroy);
            route.get("/ats/retention-settings", retention_settings::show);
            route.put("/ats/retention-settings", retention_settings::update);
            route.post(
                "/ats/candidates/{candidate}/data-requests",
                candidate_data_requests::store,
            );
            route.delete(
                "/ats/candidates/{candidate}/data-requests/{request}",
                candidate_data_requests::destroy,
            );
            route.get("/ats/candidates/{candidate}/shared-cv", candidate_shared_cvs::show);
            route.post("/ats/candidates/{candidate}/shared-cv", candidate_shared_cvs::store);
            route.delete("/ats/candidates/{candidate}/shared-cv", candidate_shared_cvs::destroy);
            route.get(
                "/ats/applications/{application}/shared-cv",
                application_shared_cvs::show,
            );
            route.post(
                "/ats/requisitions/{requisition}/channel-posts",
                requisition_channel_posts::store,
            );
            route.delete(
                "/ats/requisitions/{requisition}/channel-posts/{post}",
                requisition_channel_posts::destroy,
            );
            route.post("/ats/requisitions/{requisition}/closures", requisition_closures::store);

            route.get("/earned-wage", earned_wages::index);
            route.post("/earned-wage/consents", earned_wage_consents::store);
            route.post("/earned-wage/withdrawals", earned_wage_withdrawals::store);
            route.get("/earned-wage/withdrawals/{withdrawal}", earned_wage_withdrawals::show);
            route.post(
                "/earned-wage/withdrawals/{withdrawal}/refresh",
                earned_wage_refreshes::store,
            );
            route.post(
                "/earned-wage/withdrawals/{withdrawal}/confirmations",
                earned_wage_confirmations::store,
            );
            route.post(
                "/earned-wage/withdrawals/{withdrawal}/closures",
                earned_wage_closures::store,
            );
            route.get("/earned-wage/settings", earned_wage_settings::show);
            route.put("/earned-wage/settings", earned_wage_settings::update);
            route.get("/earned-wage/exceptions", earned_wage_exceptions::index);
            route.get("/earned-wage/exposure", earned_wage_exposure::show);
            route.get("/earned-wage/exposure/export", earned_wage_exposure_exports::show);

            route.get("/payroll", payroll::index);
            route.get("/payroll/export", payroll_exports::show);
            route.post("/payroll/salaries", payroll_salaries::store);
            route.put("/payroll/settings", payroll_settings::update);
            route.get("/payroll/reports", payroll_reports::index);
            route.get("/payroll/reports/export", payroll_report_files::show);
            route.get("/payroll/reconciliation", payroll_reconciliations::index);
            route.get("/payroll/reconciliation/export", payroll_reconciliation_files::show);
            route.post("/payroll/reconciliation/deliveries", payroll_unsent_deliveries::store);
            route.post("/payroll/cutoffs", payroll_cutoffs::store);
            route.get("/payroll/cutoffs/{period}", payroll_cutoffs::show);
            route.post("/payroll/cutoffs/{period}/lock", payroll_locks::store);
            route.post("/payroll/cutoffs/{period}/export", payroll_cutoff_exports::store);
            route.get("/payroll/cutoffs/{period}/export", payroll_export_files::show);
            route.post(
                "/payroll/cutoffs/{period}/acknowledgement",
                payroll_acknowledgements::store,
            );
            route.post("/payroll/cutoffs/{period}/reopening", payroll_reopenings::store);
            route.put("/payroll/exceptions/{exception}", payroll_exceptions::update);
            route.get("/payroll/withholding", payroll_withholdings::index);
            route.get("/payroll/withholding/file", payroll_withholding_files::show);
            route.get("/payroll/withholding/bpa1", payroll_bpa1_files::show);
            route.get("/statutory/rates", statutory_rates::index);
            route.post("/statutory/rates", statutory_rates::store);
            route.post("/statutory/rate-tables", statutory_rate_tables::store);
            route.post("/statutory/default-rates", statutory_default_rates::store);
            route.put("/statutory/settings", statutory_settings::update);
            route.get("/statutory/employees", statutory_employees::index);
            route.put("/statutory/employees/{employee}", statutory_employees::update);
            route.get("/statutory/holidays", statutory_holidays::index);
            route.post("/statutory/holidays", statutory_holidays::store);
            route.delete("/statutory/holidays/{holiday}", statutory_holidays::destroy);
            route.get("/integrations/accounting", accounting_endpoints::show);
            route.put("/integrations/accounting", accounting_endpoints::update);
            route.post("/integrations/accounting/test", accounting_endpoint_tests::store);
            route.get("/integrations/receipts", receipt_readers::show);
            route.put("/integrations/receipts", receipt_readers::update);
            route.get("/integrations/deliveries", accounting_deliveries::index);
            route.post(
                "/integrations/deliveries/{delivery}/resend",
                accounting_delivery_resends::store,
            );
            route.get("/integrations/subscriptions", subscriptions::index);
            route.post("/integrations/subscriptions", subscriptions::store);
            route.put("/integrations/subscriptions/{subscription}", subscriptions::update);
            route.post(
                "/integrations/subscriptions/{subscription}/activation",
                subscription_activations::store,
            );
            route.delete(
                "/integrations/subscriptions/{subscription}/activation",
                subscription_activations::destroy,
            );
            route.put(
                "/integrations/subscriptions/{subscription}/secret",
                subscription_secrets::update,
            );
            route.get("/integrations/dead-letters", dead_letters::index);
            route.get("/integrations/dead-letters/{source}/{item}", dead_letters::show);
            route.delete("/integrations/dead-letters/{source}/{item}", dead_letters::destroy);
            route.post(
                "/integrations/dead-letters/{source}/{item}/resend",
                dead_letter_resends::store,
            );
            route.post("/integrations/dead-letters/{source}/resends", dead_letter_resends::bulk);
            route.get("/integrations/reconciliation", reconciliations::index);
            route.post("/integrations/reconciliation", reconciliations::store);
            route.get("/integrations/reconciliation/{run}", reconciliations::show);
            route.post(
                "/integrations/reconciliation/{run}/redelivery",
                reconciliation_redeliveries::store,
            );
            route.get("/integrations/health", integration_health::show);
            route.get("/integrations/incidents", incidents::index);
            route.post("/integrations/incidents", incidents::store);
            route.post(
                "/integrations/incidents/{incident}/acknowledgement",
                incident_acknowledgements::store,
            );
            route.post(
                "/integrations/incidents/{incident}/mitigation",
                incident_mitigations::store,
            );
            route.post(
                "/integrations/incidents/{incident}/resolution",
                incident_resolutions::store,
            );
            route.put("/integrations/sla-targets/{severity}", sla_targets::update);
            route.get("/payslips", payslips::index);
            route.get("/payslips/{period}", payslips::show);

            route.get("/attendance", attendance::index);
            route.post("/attendance/clock-in", clock_ins::store);
            route.post("/attendance/clock-out", clock_outs::store);
            route.post("/attendance/corrections", corrections::store);
            route.put("/attendance/corrections/{correction}", corrections::update);
            route.delete("/attendance/corrections/{correction}", corrections::destroy);
            route.get(
                "/attendance/corrections/{correction}/evidence",
                correction_evidence::show,
            );
            route.get("/attendance/approvals", approvals::index);
            route.get("/attendance/swaps", swaps::index);
            route.post("/attendance/swaps", swaps::store);
            route.put("/attendance/swaps/{swap}", swaps::update);
            route.delete("/attendance/swaps/{swap}", swaps::destroy);
            route.put("/attendance/swap-decisions/{swap}", swap_decisions::update);
            route.get("/attendance/reports", attendance_reports::index);
            route.get("/attendance/reports/recap.xlsx", report_recaps::show);
            route.put("/attendance/punch-reviews/{punch}", punch_reviews::update);
            route.get("/attendance/punches/{punch}/selfie", punch_selfies::show);
            route.get("/attendance/setup", setup::index);
            route.post("/attendance/machines", machines::store);
            route.put("/attendance/machines/{machine}", machines::update);
            route.delete("/attendance/machines/{machine}", machines::destroy);
            route.post("/attendance/machines/{machine}/resend", machine_resends::store);
            route.put("/attendance/machine-pins/{employee}", machine_pins::update);
            route.post("/attendance/machine-logs", machine_logs::store);
            route.post("/attendance/machine-log-previews", machine_log_previews::store);
            route.delete(
                "/attendance/machine-log-profiles/{profile}",
                machine_log_profiles::destroy,
            );
            route.post("/attendance/holidays", holidays::store);
            route.delete("/attendance/holidays/{holiday}", holidays::destroy);
            route.put("/attendance/work-week", work_week::update);
            route.put("/attendance/setup/retention", attendance_retention::update);
            route.put("/attendance/setup/networks", company_networks::update);
            route.post("/attendance/kiosks", kiosks::store);
            route.put("/attendance/kiosks/{kiosk}", kiosks::update);
            route.delete("/attendance/kiosks/{kiosk}", kiosks::destroy);
            route.post("/attendance/kiosks/{kiosk}/token", kiosk_tokens::store);
            route.post("/attendance/faces", faces::store);
            route.delete("/attendance/faces/{employee}", faces::destroy);
            route.post("/attendance/sites", sites::store);
            route.put("/attendance/sites/{site}", sites::update);
            route.delete("/attendance/sites/{site}", sites::destroy);
            route.post("/attendance/site-assignments", site_assignments::store);
            route.delete("/attendance/site-assignments/{assignment}", site_assignments::destroy);
            route.post("/attendance/shifts", shifts::store);
            route.put("/attendance/shifts/{shift}", shifts::update);
            route.delete("/attendance/shifts/{shift}", shifts::destroy);
            route.get("/attendance/roster", rosters::index);
            route.post("/attendance/roster", rosters::store);
            route.delete("/attendance/roster/{entry}", roster_entries::destroy);
            route.post("/attendance/roster-copies", roster_copies::store);

            route.get("/people", people::index);
            route.get("/people/{user}/edit", people::edit);
            route.put("/people/{user}", people::update);
            route.put("/people/{user}/branches", people::branches::update);

            route.get("/document-templates", document_templates::index);
            route.post("/document-templates", document_templates::store);
            route.put("/document-templates/{template}", document_templates::update);
            route.delete("/document-templates/{template}", document_templates::destroy);
            route.post("/employees/{employee}/signature-requests", signature_requests::store);
            route.delete("/signature-requests/{request}", signature_requests::destroy);
            route.post("/signature-requests/{request}/dispatch", signature_dispatches::store);
            route.get("/profile/signature-requests/{request}", own_signature_requests::show);
            route.post("/profile/signature-requests/{request}/signature", own_signatures::store);
            route.post(
                "/profile/signature-requests/{request}/refusal",
                own_signature_refusals::store,
            );

            route.get("/profile", profiles::show);
            route.put("/profile", profiles::update);
            route.post("/profile/changes", own_profile_changes::store);
            route.delete("/profile/changes/{change}", own_profile_changes::destroy);
            route.get("/profile-changes", profile_changes::index);
            route.get("/profile-changes/{change}", profile_changes::show);
            route.get("/profile-changes/{change}/evidence", profile_change_evidence::show);
            route.post("/profile-changes/{change}/decision", profile_change_decisions::store);
            route.get("/profile/documents/{document}", own_documents::show);
            route.get("/performance/cycles", cycles::index);
            route.post("/performance/cycles", cycles::store);
            route.get("/performance/cycles/{cycle}", cycles::show);
            route.put("/performance/cycles/{cycle}", cycles::update);
            route.delete("/performance/cycles/{cycle}", cycles::destroy);
            route.post("/performance/cycles/{cycle}/advancements", cycle_advancements::store);
            route.post("/performance/cycles/{cycle}/participants", cycle_participants::store);
            route.delete(
                "/performance/cycles/{cycle}/participants/{employee}",
                cycle_participants::destroy,
            );
            route.put("/performance/cycles/{cycle}/competencies", cycle_competencies::update);
            route.post("/performance/cycles/{cycle}/submission", plan_submissions::store);
            route.put("/performance/cycles/{cycle}/plans/{employee}", plan_decisions::update);
            route.get("/performance/competencies", competencies::index);
            route.post("/performance/competencies", competencies::store);
            route.put("/performance/competencies/{competency}", competencies::update);
            route.delete("/performance/competencies/{competency}", competencies::destroy);
            route.get("/performance/my-goals", my_goals::index);
            route.get("/performance/team-goals", team_goals::index);
            route.post("/performance/goals", goals::store);
            route.put("/performance/goals/{goal}", goals::update);
            route.delete("/performance/goals/{goal}", goals::destroy);
            route.post("/performance/goals/{goal}/checkins", checkins::store);
            route.get("/performance/checkins/{checkin}/evidence", checkin_evidence::show);
            route.get("/performance/peer-proposals", peer_proposals::index);
            route.post("/performance/cycles/{cycle}/peer-proposals", peer_proposals::store);
            route.put("/performance/peer-proposals/{proposal}", peer_proposals::update);
            route.delete("/performance/peer-proposals/{proposal}", peer_proposals::destroy);
            route.get("/performance/my-reviews", my_reviews::index);
            route.get("/performance/my-reviews/{assignment}", reviews::show);
            route.put("/performance/my-reviews/{assignment}", reviews::update);
            route.post(
                "/performance/my-reviews/{assignment}/submission",
                review_submissions::store,
            );
            route.get("/performance/cycles/{cycle}/results", cycle_results::show);
            route.post("/performance/cycles/{cycle}/committee", committee_members::store);
            route.delete(
                "/performance/cycles/{cycle}/committee/{employee}",
                committee_members::destroy,
            );
            route.put("/performance/cycles/{cycle}/potentials/{employee}", potentials::update);
            route.get("/performance/calibration", calibration::index);
            route.put(
                "/performance/cycles/{cycle}/calibrations/{employee}",
                calibration::update,
            );
            route.get("/performance/my-result", my_result::show);
            route.post(
                "/performance/my-result/{cycle}/acknowledgement",
                result_acknowledgements::store,
            );
            route.get("/performance/nine-box", nine_box::show);
            route.get("/performance/reports", performance_reports::index);
            route.get("/performance/reports/{section}", performance_reports::show);
            route.get("/performance/one-on-ones", one_on_ones::index);
            route.post("/performance/one-on-ones", one_on_ones::store);
            route.get("/performance/one-on-ones/{meeting}", one_on_ones::show);
            route.put("/performance/one-on-ones/{meeting}", one_on_ones::update);
            route.put("/performance/one-on-ones/{meeting}/status", meeting_statuses::update);
            route.put("/performance/one-on-ones/{meeting}/private-note", private_notes::update);
            route.post("/performance/one-on-ones/{meeting}/action-items", action_items::store);
            route.put("/performance/action-items/{item}", action_items::update);
            route.put("/performance/action-items/{item}/status", action_item_statuses::update);
            route.get("/performance/feedback", feedback::index);
            route.post("/performance/feedback", feedback::store);
            route.delete("/performance/feedback/{feedback}", feedback::destroy);
            route.get("/performance/kudos", kudos::index);
            route.get("/lms/courses", courses::index);
            route.post("/lms/courses", courses::store);
            route.get("/lms/courses/{course}", courses::show);
            route.put("/lms/courses/{course}", courses::update);
            route.delete("/lms/courses/{course}", courses::destroy);
            route.put("/lms/courses/{course}/settings", course_settings::update);
            route.put("/lms/courses/{course}/archival", course_archivals::update);
            route.post("/lms/courses/{course}/versions", course_versions::store);
            route.delete("/lms/courses/{course}/versions/draft", course_versions::destroy);
            route.post("/lms/courses/{course}/publication", course_publications::store);
            route.post("/lms/courses/{course}/version-moves", version_moves::store);
            route.post("/lms/courses/{course}/chapters", chapters::store);
            route.put("/lms/chapters/{chapter}", chapters::update);
            route.delete("/lms/chapters/{chapter}", chapters::destroy);
            route.put("/lms/chapters/{chapter}/position", chapter_positions::update);
            // The only two routes that take files the size of a video, with the time to send one.
            route
                .post("/lms/chapters/{chapter}/lessons", lessons::store)
                .middleware((LimitUploads::megabytes(202), Timeout::after(15.minutes())));
            route.put("/lms/lessons/{lesson}", lessons::update);
            route.delete("/lms/lessons/{lesson}", lessons::destroy);
            route.put("/lms/lessons/{lesson}/position", lesson_positions::update);
            route.get("/lms/lessons/{lesson}/file", lesson_files::show);
            route
                .post("/lms/lessons/{lesson}/file", lesson_files::store)
                .middleware((LimitUploads::megabytes(202), Timeout::after(15.minutes())));
            route.post("/lms/courses/{course}/rules", assignment_rules::store);
            route.delete("/lms/rules/{rule}", assignment_rules::destroy);
            route.post("/lms/courses/{course}/enrollments", enrollments::store);
            route.delete("/lms/enrollments/{enrollment}", enrollments::destroy);
            route.get("/lms/my-learning", my_learning::show);
            route.get("/lms/learning/{enrollment}", learning::show);
            route.get("/lms/learning/{enrollment}/quiz", quiz::show);
            route.post("/lms/learning/{enrollment}/quiz/attempts", quiz_attempts::store);
            route.post(
                "/lms/learning/{enrollment}/quiz/attempts/{attempt}/submission",
                quiz_submissions::store,
            );
            route.post("/lms/enrollments/{enrollment}/attempts", extra_attempts::store);
            route.get("/lms/question-bank", questions::index);
            route.post("/lms/question-bank", questions::store);
            route.put("/lms/questions/{question}", questions::update);
            route.put("/lms/questions/{question}/archival", question_archivals::update);
            route.put("/lms/courses/{course}/quiz", course_quizzes::update);
            route.delete("/lms/courses/{course}/quiz", course_quizzes::destroy);
            route.get("/lms/certificates", certificates::index);
            route.get("/lms/certificates/{certificate}/file", certificate_files::show);
            route.get("/lms/reports", learning_reports::index);
            route.get("/lms/reports/{section}", learning_reports::show);
            route.post(
                "/lms/learning/{enrollment}/lessons/{lesson}/heartbeats",
                heartbeats::store,
            );
            route.post(
                "/lms/learning/{enrollment}/lessons/{lesson}/completion",
                lesson_completions::store,
            );
        });
    });

    route.fallback(async || laravel::abort(404));
}
