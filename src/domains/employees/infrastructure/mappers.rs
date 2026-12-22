//! Rows to domain types.

use super::records;
use crate::domains::employees::domain::{
    Account, Asset, AssetDetails, CompanyAsset, Document, DocumentDetails, Employee, EmployeeIdentity,
    EmploymentChange, EmploymentTerms, Evidence, Handover, LoginAccess, ProfileRequest,
};
use crate::shared::auth::User;

impl From<records::Employee> for Employee {
    fn from(row: records::Employee) -> Self {
        Self {
            id: row.id,
            tenant_id: row.tenant_id,
            employee_number: row.employee_number,
            full_name: row.full_name,
            email: row.email,
            phone: row.phone,
            birth_date: row.birth_date,
            gender: row.gender,
            department: row.department,
            position: row.position,
            hire_date: row.hire_date,
            status: row.status,
            address: row.address,
            user_id: row.user_id,
            branch_id: row.branch_id,
            branch: row.branch,
            deleted_at: row.deleted_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

impl From<records::EmployeeAccess> for LoginAccess {
    fn from(row: records::EmployeeAccess) -> Self {
        Self {
            id: row.id,
            employee_id: row.employee_id,
            email: row.email,
            sub: row.sub,
            status: row.status,
            message: row.message,
        }
    }
}

impl From<User> for Account {
    fn from(user: User) -> Self {
        Self {
            id: user.id,
            sub: user.sub,
            name: user.name,
            email: user.email,
        }
    }
}

impl From<records::Sealed> for EmployeeIdentity {
    fn from(sealed: records::Sealed) -> Self {
        Self {
            nik: sealed.nik,
            npwp: sealed.npwp,
            bpjs_health: sealed.bpjs_health,
            bpjs_employment: sealed.bpjs_employment,
            ptkp_status: sealed.ptkp_status,
            bank_name: sealed.bank_name,
            bank_account: sealed.bank_account,
            bank_holder: sealed.bank_holder,
        }
    }
}

impl From<&EmployeeIdentity> for records::Sealed {
    fn from(identity: &EmployeeIdentity) -> Self {
        let identity = identity.clone();

        Self {
            nik: identity.nik,
            npwp: identity.npwp,
            bpjs_health: identity.bpjs_health,
            bpjs_employment: identity.bpjs_employment,
            ptkp_status: identity.ptkp_status,
            bank_name: identity.bank_name,
            bank_account: identity.bank_account,
            bank_holder: identity.bank_holder,
        }
    }
}

impl From<records::EmploymentChange> for EmploymentChange {
    fn from(row: records::EmploymentChange) -> Self {
        Self {
            id: row.id,
            employee_id: row.employee_id,
            approval: row.approval,
            recorded_by_sub: row.recorded_by_sub,
            decision_note: row.decision_note,
            terms: EmploymentTerms {
                movement: row.movement,
                branch_id: row.branch_id,
                branch: row.branch,
                manager_id: row.manager_id,
                employment_type: row.employment_type,
                position: row.position,
                department: row.department,
                contract_end: row.contract_end,
                effective_date: row.effective_date,
                reason: row.reason,
                affects_salary: row.affects_salary,
                document_id: row.document_id,
                never_started: row.never_started,
            },
            applied_at: row.applied_at,
            cancelled_at: row.cancelled_at,
            cancel_reason: row.cancel_reason,
        }
    }
}

impl From<records::EmployeeAsset> for Asset {
    fn from(row: records::EmployeeAsset) -> Self {
        Self {
            id: row.id,
            company_asset_id: row.company_asset_id,
            handover: Handover {
                code: None,
                kind: row.kind,
                name: row.name,
                serial: row.serial,
                condition: row.condition,
                handed_over_on: row.handed_over_on,
            },
            returned_on: row.returned_on,
            return_condition: row.return_condition,
        }
    }
}

impl From<records::EmployeeDocument> for Document {
    fn from(row: records::EmployeeDocument) -> Self {
        Self {
            id: row.id,
            employee_id: row.employee_id,
            details: DocumentDetails {
                kind: row.kind,
                name: row.name,
                mime: row.mime,
                size: row.size,
                sha256: row.sha256,
                path: row.path,
                expires_on: row.expires_on,
            },
        }
    }
}

impl From<records::CompanyAsset> for CompanyAsset {
    fn from(row: records::CompanyAsset) -> Self {
        Self {
            id: row.id,
            code: row.code,
            details: AssetDetails {
                kind: row.kind,
                name: row.name,
                serial: row.serial,
            },
            status: row.status,
        }
    }
}

impl From<records::ProfileChangeRequest> for ProfileRequest {
    fn from(row: records::ProfileChangeRequest) -> Self {
        let evidence = row
            .evidence_path
            .zip(row.evidence_name)
            .zip(row.evidence_mime)
            .map(|((path, name), mime)| Evidence { path, name, mime });

        Self {
            id: row.id,
            employee_id: row.employee_id,
            requested_by_sub: row.requested_by_sub,
            change: row.data.map(|data| data.into_inner().change).unwrap_or_default(),
            evidence,
            state: row.state,
            note: row.note,
            decided_by_sub: row.decided_by_sub,
            decided_at: row.decided_at,
            created_at: row.created_at,
        }
    }
}
