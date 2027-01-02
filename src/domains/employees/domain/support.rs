//! The named operations the platform's support staff may have done in a tenant, and what each one
//! owes: the audit it writes, whether it tells the rest of the platform, and whether a second
//! person must have agreed to it. Nothing here knows of HTTP or storage.

use super::{AuditAction, EventName, PermissionRefusal};

/// What an operation decides about the event it may leave for the rest of the platform. It must
/// decide: there is no default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventDecision {
    Publishes(EventName),
    NoneBecause(&'static str),
}

/// What an operation owes.
#[derive(Debug)]
pub struct Spec {
    /// The audit entries it writes.
    pub audit: &'static [AuditAction],
    pub event: EventDecision,
    /// Whether the platform asks a second person to agree first; the order then carries the
    /// agreement, and HRMS refuses one that does not.
    pub approval: bool,
}

const NO_EVENT_FOR_ACCESS: &str = "use case izin dan akses karyawan tidak menerbitkan event outbox hari ini";

const ROLES_AND_PERMISSIONS: Spec = Spec {
    audit: &[AuditAction::PermissionsUpdated],
    event: EventDecision::NoneBecause(NO_EVENT_FOR_ACCESS),
    approval: false,
};
const RAISING_RIGHTS: Spec = Spec {
    approval: true,
    ..ROLES_AND_PERMISSIONS
};
const ACCESS: Spec = Spec {
    audit: &[AuditAction::AccessRevocationRequested],
    event: EventDecision::NoneBecause(NO_EVENT_FOR_ACCESS),
    approval: false,
};

/// The permissions support can neither give nor take, whoever asks: who may manage permissions and the
/// trail is for the platform's administrators and the tenant to say.
pub const NOT_FOR_SUPPORT: [&str; 2] = ["permissions.manage", "audit.manage"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    AddRole,
    RemoveRole,
    GrantPermission,
    RevokePermission,
    RevokeAccess,
}

impl Operation {
    pub const ALL: [Self; 5] = [
        Self::AddRole,
        Self::RemoveRole,
        Self::GrantPermission,
        Self::RevokePermission,
        Self::RevokeAccess,
    ];

    /// The name the platform's catalog and the route know it by.
    pub const fn name(self) -> &'static str {
        match self {
            Self::AddRole => "employees.role.add",
            Self::RemoveRole => "employees.role.remove",
            Self::GrantPermission => "employees.permission.grant",
            Self::RevokePermission => "employees.permission.revoke",
            Self::RevokeAccess => "employees.access.revoke",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|operation| operation.name() == name)
    }

    pub const fn spec(self) -> &'static Spec {
        match self {
            Self::AddRole | Self::GrantPermission => &RAISING_RIGHTS,
            Self::RemoveRole | Self::RevokePermission => &ROLES_AND_PERMISSIONS,
            Self::RevokeAccess => &ACCESS,
        }
    }

    /// What an order must carry for this operation, and for no other.
    pub fn permission(self) -> String {
        format!("support.operate:{}", self.name())
    }
}

/// What an operation did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupportOutcome {
    /// `false` when it was already as asked: that is no error.
    pub changed: bool,
    pub summary: &'static str,
}

/// Why an operation was not done. Each is a refusal of a rule, not a failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupportRefusal {
    /// No live employee of the tenant has the number.
    UnknownEmployee,
    /// The employee has no account that is a member of the tenant.
    NoAccount,
    UnknownRole,
    UnknownPermission,
    NotForSupport,
    Permission(PermissionRefusal),
    /// The access is held by another employee, or there is nothing to take away.
    AccessNotRevocable,
}

impl SupportRefusal {
    /// The word a caller acts on.
    pub const fn code(self) -> &'static str {
        match self {
            Self::UnknownEmployee => "employee_not_found",
            Self::NoAccount => "no_account",
            Self::UnknownRole => "unknown_role",
            Self::UnknownPermission => "unknown_permission",
            Self::NotForSupport | Self::Permission(_) => "not_for_support",
            Self::AccessNotRevocable => "access_not_revocable",
        }
    }

    /// The HTTP status it is answered with.
    pub const fn status(self) -> u16 {
        match self {
            Self::UnknownEmployee => 404,
            _ => 422,
        }
    }

    pub const fn message(self) -> &'static str {
        match self {
            Self::UnknownEmployee => "Karyawan dengan nomor itu tidak ditemukan di tenant ini.",
            Self::NoAccount => "Karyawan ini belum punya akun yang pernah masuk ke tenant ini.",
            Self::UnknownRole => "Peran itu tidak dikenal.",
            Self::UnknownPermission => "Izin itu tidak dikenal.",
            Self::NotForSupport | Self::Permission(_) => "Izin ini tidak boleh diberi atau dicabut oleh dukungan.",
            Self::AccessNotRevocable => {
                "Akses ini tidak dapat dicabut: tidak ada email atau akun, atau dipakai karyawan lain yang masih bekerja."
            }
        }
    }
}
