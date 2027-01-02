//! Routes for other systems, which call with an access token from the platform, and for attendance
//! machines. The platform's events arrive through the routes `sso-sas` registers itself.

use laravel::http::middleware::Throttle;
use laravel::routing::Router;

use crate::domains::analytics::delivery::http::handlers::{api_report_exports, api_report_runs};
use crate::domains::approvals::delivery::http::handlers::api_approvals;
use crate::domains::attendance::delivery::http::handlers::{
    api_attendance, api_attendance_approvals, api_clock_ins, api_clock_outs, api_correction_decisions,
    api_correction_withdrawals, api_corrections, api_kiosk, api_kiosk_codes, api_kiosk_punches, api_machine_punches,
    api_punch_reviews, api_swap_answers, api_swap_decisions, api_swaps, correction_evidence,
    devices as attendance_devices, punch_selfies,
};
use crate::domains::earned_wage::delivery::http::handlers::{
    api_earned_wage, api_earned_wage_consents, api_earned_wage_withdrawals,
};
use crate::domains::employees::delivery::http::handlers::{
    api_employee_app_access, api_employee_app_access_revocations, api_employee_exports, api_employee_imports,
    api_employees, api_employment_changes, api_profile, api_profile_changes, api_support_operations,
};
use crate::domains::integrations::delivery::http::handlers::inbound_webhooks;
use crate::domains::leave::delivery::http::handlers::{
    api_collective_days, api_time_off_balances, api_time_off_calendar, api_time_off_decisions, api_time_off_requests,
    api_time_off_types, time_off_attachments,
};
use crate::domains::organization::delivery::http::handlers::{
    announcement_attachments, api_announcement_reads, api_announcement_votes, api_announcements, api_reporting_lines,
};
use crate::domains::overtime::delivery::http::handlers::{api_overtime_decisions, api_overtime_requests};
use crate::domains::payroll::delivery::http::handlers::api_payroll_acknowledgements;
use crate::domains::reimbursement::delivery::http::handlers::api_receipt_readings;
use crate::shared::auth::support::verify_support_call;
use crate::shared::errors::api_errors;
use crate::shared::notifications::handlers::{api_notification_preferences, api_notification_reads, api_notifications};
use crate::shared::tenancy::handlers::contexts;
use crate::shared::tenancy::middleware::resolve_bearer_workspace;

/// The addresses a machine that sends on its own calls. It fixes them itself, so they have no
/// prefix, and it has neither session nor token: each call is admitted by its serial number.
pub fn devices(route: &mut Router) {
    route
        .middleware(Throttle::per_minute(1200).bucket("iclock"))
        .group(|route| {
            route.get("/iclock/cdata", attendance_devices::greeting);
            route.post("/iclock/cdata", attendance_devices::table);
            route.get("/iclock/getrequest", attendance_devices::poll);
            route.post("/iclock/devicecmd", attendance_devices::result);
            // Some firmware asks for the same pages with `.aspx`.
            route.get("/iclock/cdata.aspx", attendance_devices::greeting);
            route.post("/iclock/cdata.aspx", attendance_devices::table);
            route.get("/iclock/getrequest.aspx", attendance_devices::poll);
            route.post("/iclock/devicecmd.aspx", attendance_devices::result);
        });
}

pub fn routes(route: &mut Router) {
    // The signature provider has no token: what it signs is checked instead.
    route
        .middleware((api_errors, Throttle::per_minute(60).bucket("esign")))
        .group(|route| {
            route.post("/v1/hrms/integrations/webhooks/{provider}", inbound_webhooks::store);
        });
    // Nor has an attendance machine: its own secret signs what it sends.
    route
        .middleware((api_errors, Throttle::per_minute(60).bucket("machines")))
        .group(|route| {
            route.post(
                "/v1/hrms/attendance/machines/{machine}/punches",
                api_machine_punches::store,
            );
        });
    // Nor has a kiosk an account: its own token is checked before anything is read.
    route
        .middleware((api_errors, Throttle::per_minute(600).bucket("kiosk")))
        .group(|route| {
            route.get("/v1/hrms/kiosk", api_kiosk::show);
            route.post("/v1/hrms/kiosk/punches", api_kiosk_punches::store);
        });
    // Nor has the platform's support staff: an order the platform signed is checked before anything is read.
    route
        .middleware((
            api_errors,
            Throttle::per_minute(30).bucket("support"),
            verify_support_call,
        ))
        .group(|route| {
            route.post("/v1/hrms/support/operations/{operation}", api_support_operations::store);
        });
    route
        .middleware((
            api_errors,
            Throttle::per_minute(60).bucket("api"),
            resolve_bearer_workspace,
        ))
        .group(|route| {
            route.get("/v1/hrms/context", contexts::show);
            route.get("/v1/hrms/attendance/kiosk-code", api_kiosk_codes::show);
            route.post("/v1/hrms/attendance/clock-in", api_clock_ins::store);
            route.post("/v1/hrms/attendance/clock-out", api_clock_outs::store);
            route.post("/v1/hrms/attendance/corrections", api_corrections::store);
            route.get("/v1/hrms/attendance", api_attendance::index);
            route.get("/v1/hrms/attendance/approvals", api_attendance_approvals::index);
            route.delete(
                "/v1/hrms/attendance/corrections/{id}",
                api_correction_withdrawals::destroy,
            );
            route.put(
                "/v1/hrms/attendance/corrections/{id}/decision",
                api_correction_decisions::update,
            );
            route.get(
                "/v1/hrms/attendance/corrections/{id}/evidence",
                correction_evidence::show,
            );
            route.put("/v1/hrms/attendance/punches/{id}/review", api_punch_reviews::update);
            route.get("/v1/hrms/attendance/punches/{id}/selfie", punch_selfies::show);
            route.get("/v1/hrms/attendance/shift-swaps", api_swaps::index);
            route.post("/v1/hrms/attendance/shift-swaps", api_swaps::store);
            route.delete("/v1/hrms/attendance/shift-swaps/{id}", api_swaps::destroy);
            route.put("/v1/hrms/attendance/shift-swaps/{id}/answer", api_swap_answers::update);
            route.put(
                "/v1/hrms/attendance/shift-swaps/{id}/decision",
                api_swap_decisions::update,
            );
            route.get("/v1/hrms/approvals", api_approvals::index);
            route.post("/v1/hrms/reports/{report}/runs", api_report_runs::store);
            route.get("/v1/hrms/reports/{report}/runs/{run}", api_report_runs::show);
            route.post(
                "/v1/hrms/reports/{report}/runs/{run}/exports",
                api_report_exports::store,
            );
            route.put(
                "/v1/hrms/reports/{report}/runs/{run}/exports/{export}",
                api_report_exports::update,
            );
            route.get(
                "/v1/hrms/reports/{report}/runs/{run}/exports/{export}/file",
                api_report_exports::show,
            );
            route.get("/v1/hrms/profile", api_profile::index);
            route.put("/v1/hrms/profile", api_profile::update);
            route.post("/v1/hrms/profile-changes", api_profile_changes::store);
            route.delete("/v1/hrms/profile-changes/{id}", api_profile_changes::destroy);
            route.get("/v1/hrms/announcements", api_announcements::index);
            route.put("/v1/hrms/announcements/{id}/read", api_announcement_reads::update);
            route.put("/v1/hrms/announcements/{id}/vote", api_announcement_votes::update);
            route.get("/v1/hrms/announcements/{id}/attachment", announcement_attachments::show);
            route.get("/v1/hrms/notifications", api_notifications::index);
            route.get("/v1/hrms/notification-preferences", api_notification_preferences::index);
            route.put(
                "/v1/hrms/notification-preferences",
                api_notification_preferences::update,
            );
            route.put(
                "/v1/hrms/notifications/{notification}/read",
                api_notification_reads::update,
            );
            route.put("/v1/hrms/notification-reads", api_notification_reads::store);
            route.get("/v1/hrms/time-off/types", api_time_off_types::index);
            route.get("/v1/hrms/time-off/balances", api_time_off_balances::index);
            route.get("/v1/hrms/time-off/calendar", api_time_off_calendar::index);
            route.get("/v1/hrms/time-off/collective-days", api_collective_days::index);
            route.get("/v1/hrms/time-off/requests", api_time_off_requests::index);
            route.post("/v1/hrms/time-off/requests", api_time_off_requests::store);
            route.delete("/v1/hrms/time-off/requests/{id}", api_time_off_requests::destroy);
            route.put(
                "/v1/hrms/time-off/requests/{id}/decision",
                api_time_off_decisions::update,
            );
            route.get("/v1/hrms/time-off/requests/{id}/attachment", time_off_attachments::show);
            route.get("/v1/hrms/overtime/requests", api_overtime_requests::index);
            route.post("/v1/hrms/overtime/requests", api_overtime_requests::store);
            route.delete("/v1/hrms/overtime/requests/{id}", api_overtime_requests::destroy);
            route.put(
                "/v1/hrms/overtime/requests/{id}/decision",
                api_overtime_decisions::update,
            );
            route.post(
                "/v1/hrms/payroll/exports/{key}/acknowledgement",
                api_payroll_acknowledgements::store,
            );
            route.get("/v1/hrms/earned-wage", api_earned_wage::show);
            route.post("/v1/hrms/earned-wage/consents", api_earned_wage_consents::store);
            route.get("/v1/hrms/earned-wage/withdrawals", api_earned_wage_withdrawals::index);
            route.post("/v1/hrms/earned-wage/withdrawals", api_earned_wage_withdrawals::store);
            route.get(
                "/v1/hrms/earned-wage/withdrawals/{id}",
                api_earned_wage_withdrawals::show,
            );
            route.post("/v1/hrms/reimbursements/receipt-readings", api_receipt_readings::store);
            route.post("/v1/hrms/organization/reporting-lines", api_reporting_lines::store);
            route.post(
                "/v1/hrms/employees/{employee}/employment-changes",
                api_employment_changes::store,
            );
            route.get("/v1/hrms/employees", api_employees::index);
            route.post("/v1/hrms/employees", api_employees::store);
            route.post("/v1/hrms/employees/imports", api_employee_imports::store);
            route.post("/v1/hrms/employees/exports", api_employee_exports::store);
            route.get("/v1/hrms/employees/{employee}", api_employees::show);
            route.patch("/v1/hrms/employees/{employee}", api_employees::update);
            route.delete("/v1/hrms/employees/{employee}", api_employees::destroy);
            route.post(
                "/v1/hrms/employees/{employee}/app-access",
                api_employee_app_access::store,
            );
            route.post(
                "/v1/hrms/employees/{employee}/app-access/revoke",
                api_employee_app_access_revocations::store,
            );
        });
}
