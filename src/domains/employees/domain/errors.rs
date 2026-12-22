/// A value another employee of the tenant already holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conflict {
    Number,
    Email,
    Nik,
    /// The company keeps a structure, so this field moves only by an approved movement.
    MovementOnly(&'static str),
    /// A record waits to start only for a day that has not passed.
    StartDate,
    /// Someone who already works, or once did, does not wait to start.
    AlreadyWorking,
}

/// Why an account was not linked to an employee.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkRefusal {
    /// The employee holds an account already.
    AlreadyLinked,
    /// The account may not be linked here.
    Unavailable,
}

/// Why a change to someone's permissions was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionRefusal {
    /// Who may manage permissions is for the platform's administrators to say.
    ManageOnlyByAdmins,
}

/// Why a record can't be removed yet: something of it would be left with nobody to deal with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeletionRefusal {
    HoldsAssets,
    ChangeWaiting,
}
