//! The domain's rules on their own: no application, no database.

use crate::domains::employees::{
    AccessStatus, AuditAction, Employee, EmployeeDetails, EmployeeStatus, EventName, LoginAccess, access_state,
    email_problem,
};
use laravel::time::Timestamp;

fn employee(email: Option<&str>) -> Employee {
    Employee {
        id: 1,
        tenant_id: 1,
        employee_number: "E-001".to_owned(),
        full_name: "Andi".to_owned(),
        email: email.map(str::to_owned),
        phone: None,
        birth_date: None,
        gender: None,
        department: None,
        position: None,
        hire_date: None,
        status: EmployeeStatus::Active,
        address: None,
        user_id: None,
        branch_id: None,
        branch: None,
        deleted_at: None,
        created_at: Timestamp::UNIX_EPOCH,
        updated_at: Timestamp::UNIX_EPOCH,
    }
}

fn access(status: AccessStatus) -> LoginAccess {
    LoginAccess {
        id: 1,
        employee_id: 1,
        email: "andi@example.test".to_owned(),
        sub: None,
        status,
        message: None,
    }
}

fn details(employee: &Employee) -> EmployeeDetails {
    EmployeeDetails {
        employee_number: employee.employee_number.clone(),
        full_name: employee.full_name.clone(),
        email: employee.email.clone(),
        phone: employee.phone.clone(),
        birth_date: employee.birth_date,
        gender: employee.gender.clone(),
        department: employee.department.clone(),
        position: employee.position.clone(),
        hire_date: employee.hire_date,
        status: employee.status,
        address: employee.address.clone(),
    }
}

#[test]
fn an_email_is_needed_and_must_be_ones_own_while_still_here() {
    assert_eq!(email_problem(&employee(None), 0), Some("missing"));
    assert_eq!(email_problem(&employee(Some("  ")), 0), Some("missing"));
    assert_eq!(email_problem(&employee(Some("a@example.test")), 1), None);
    assert_eq!(email_problem(&employee(Some("a@example.test")), 2), Some("duplicate"));

    let mut left = employee(Some("a@example.test"));
    left.status = EmployeeStatus::Terminated;
    assert_eq!(email_problem(&left, 2), None);
}

/// A linked account means they signed in, unless what happened to the access since says otherwise.
#[test]
fn access_reads_by_what_happened_last() {
    let never = employee(None);
    let mut linked = employee(None);
    linked.user_id = Some(7);

    assert_eq!(access_state(&never, None), "none");
    assert_eq!(access_state(&linked, None), "active");
    assert_eq!(access_state(&never, Some(&access(AccessStatus::Invited))), "invited");
    assert_eq!(access_state(&linked, Some(&access(AccessStatus::Invited))), "active");
    assert_eq!(access_state(&linked, Some(&access(AccessStatus::Revoking))), "revoking");
    assert_eq!(access_state(&linked, Some(&access(AccessStatus::Revoked))), "revoked");
    assert_eq!(access_state(&linked, Some(&access(AccessStatus::Failed))), "failed");
    assert_eq!(
        access_state(&linked, Some(&access(AccessStatus::RevokeFailed))),
        "revoke_failed"
    );
}

#[test]
fn a_change_is_the_fields_that_differ_and_no_others() {
    let employee = employee(Some("a@example.test"));
    let mut changed = details(&employee);
    assert!(changed.changes(&employee).is_empty());

    changed.full_name = "Andi Pratama".to_owned();
    changed.email = None;

    assert_eq!(changed.changes(&employee), ["full_name", "email"]);
}

#[test]
fn only_the_moment_employment_ends_is_told_as_terminated() {
    use EmployeeStatus::{Active, Inactive, Terminated};

    assert_eq!(EventName::of_change(Active, Terminated), EventName::Terminated);
    assert_eq!(EventName::of_change(Inactive, Terminated), EventName::Terminated);
    assert_eq!(EventName::of_change(Terminated, Terminated), EventName::Updated);
    assert_eq!(EventName::of_change(Terminated, Active), EventName::Updated);
}

/// Consumers and reports read these names: changing one is a new version, not an edit.
#[test]
fn the_names_kept_and_published_stay_as_they_are() {
    assert_eq!(EventName::Created.as_str(), "hrms.employee.created.v1");
    assert_eq!(EventName::Updated.as_str(), "hrms.employee.updated.v1");
    assert_eq!(EventName::Terminated.as_str(), "hrms.employee.terminated.v1");

    let actions = [
        AuditAction::Created,
        AuditAction::Updated,
        AuditAction::Deleted,
        AuditAction::Imported,
        AuditAction::Exported,
        AuditAction::ProfileUpdated,
        AuditAction::AccountLinked,
        AuditAction::AccountUnlinked,
    ];
    assert_eq!(
        actions.map(AuditAction::as_str),
        [
            "employee.created",
            "employee.updated",
            "employee.deleted",
            "employee.imported",
            "employee.exported",
            "profile.updated",
            "employee.account_linked",
            "employee.account_unlinked",
        ]
    );
}
