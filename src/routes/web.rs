use laravel::auth::Authenticate;
use laravel::http::middleware::CacheHeaders;
use laravel::prelude::*;
use laravel::routing::resource;
use sso_sas::Verify;

use crate::domains::analytics::delivery::http::handlers::dashboards;
use crate::domains::approvals::delivery::http::handlers::{
    approval_limits, approval_reports, approval_rules, approvals as approval_inbox,
};
use crate::domains::attendance::delivery::http::handlers::{
    approvals, attendance, clock_ins, clock_outs, correction_evidence, corrections, holidays, machine_logs,
    machine_pins, machines, punch_reviews, punch_selfies, report_recaps, reports as attendance_reports,
    retention as attendance_retention, roster_copies, roster_entries, rosters, setup, shifts, site_assignments, sites,
    swap_decisions, swaps, work_week,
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
use crate::domains::leave::delivery::http::handlers::{
    time_off, time_off_admin, time_off_attachments, time_off_calendar, time_off_collective_days, time_off_decisions,
    time_off_grants, time_off_requests, time_off_types,
};
use crate::domains::organization::delivery::http::handlers::{
    announcement_attachments, announcement_publications, announcement_reads, announcement_votes, announcements,
};
use crate::domains::organization::delivery::http::handlers::{
    charts, delegations, departments, organization, positions, reporting_line_decisions, reporting_lines, reports, team,
};
use crate::domains::overtime::delivery::http::handlers::{
    overtime, overtime_decisions, overtime_requests, overtime_rules,
};
use crate::domains::payroll::delivery::http::handlers::{payroll, payroll_exports, payroll_salaries, payroll_settings};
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

            route.get("/payroll", payroll::index);
            route.get("/payroll/export", payroll_exports::show);
            route.post("/payroll/salaries", payroll_salaries::store);
            route.put("/payroll/settings", payroll_settings::update);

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
            route.delete("/attendance/machines/{machine}", machines::destroy);
            route.put("/attendance/machine-pins/{employee}", machine_pins::update);
            route.post("/attendance/machine-logs", machine_logs::store);
            route.post("/attendance/holidays", holidays::store);
            route.delete("/attendance/holidays/{holiday}", holidays::destroy);
            route.put("/attendance/work-week", work_week::update);
            route.put("/attendance/setup/retention", attendance_retention::update);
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
        });
    });

    route.fallback(async || laravel::abort(404));
}
