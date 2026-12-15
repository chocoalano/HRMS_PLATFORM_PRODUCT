//! Which steps someone new is shown, in the order they have to be taken.

use serde::Serialize;

/// What the person may do.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rights {
    pub manage_permissions: bool,
    pub add_employees: bool,
    pub change_records: bool,
    pub manage_attendance: bool,
    pub own_record: bool,
}

/// What is already there.
#[derive(Clone, Copy, Debug, Default)]
pub struct Facts {
    pub has_structure: bool,
    pub has_employees: bool,
    pub has_site: bool,
    pub has_shift: bool,
    pub has_assignment: bool,
    /// Their account is linked to the record of someone still working.
    pub linked: bool,
    pub own_site: bool,
    pub punched: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Step {
    pub key: &'static str,
    pub done: bool,
    /// The person may do it themselves; otherwise they wait for someone who may.
    pub allowed: bool,
    /// The application works without it.
    pub optional: bool,
}

/// Setting up is shown to whoever may hand out roles or add people, locked where they may not yet;
/// everyone with a record of their own is shown the steps to clocking in.
pub fn steps(rights: Rights, facts: Facts) -> Vec<Step> {
    let sets_up = rights.manage_permissions || rights.add_employees;
    let step = |key, done, allowed| Step {
        key,
        done,
        allowed,
        optional: false,
    };
    let optional = |key, done, allowed| Step {
        key,
        done,
        allowed,
        optional: true,
    };
    let mut steps = Vec::new();
    if rights.manage_permissions {
        steps.push(step("roles", rights.add_employees, true));
    }
    if sets_up || rights.change_records {
        steps.push(optional("structure", facts.has_structure, rights.change_records));
    }
    if sets_up {
        steps.push(step("employees", facts.has_employees, rights.add_employees));
    }
    if sets_up || rights.manage_attendance {
        steps.push(step("sites", facts.has_site, rights.manage_attendance));
        steps.push(optional("shifts", facts.has_shift, rights.manage_attendance));
        steps.push(step("assignments", facts.has_assignment, rights.manage_attendance));
    }
    if rights.own_record {
        steps.push(step("linked", facts.linked, rights.add_employees));
        steps.push(step("my_site", facts.own_site, rights.manage_attendance));
        steps.push(step("first_punch", facts.punched, facts.linked && facts.own_site));
    }

    steps
}
