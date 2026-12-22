//! The employee records, through the employees domain's own use cases.

use crate::domains::ats::application::ports::Staff;
use crate::domains::employees::{
    self, Conflict, DocumentKind, Employee, EmployeeDetails, EmployeeIdentity, HistorySource, Invitation, Note,
    Starting, access_state, browse_employees, create_employee, manage_access, manage_documents, manage_identity,
    start_incoming,
};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

pub struct EmployeeRecords;

impl Staff for EmployeeRecords {
    async fn everyone(&self, scope: TenantScope) -> laravel::Result<Vec<Employee>> {
        browse_employees::everyone(&employees::ports(), scope).await
    }

    async fn nik_holders(&self, scope: TenantScope, nik: &str) -> laravel::Result<Vec<u64>> {
        manage_identity::holders_of_nik(&employees::ports(), scope, nik).await
    }

    async fn of_account(&self, scope: TenantScope, user_id: u64) -> laravel::Result<Option<Employee>> {
        browse_employees::of_account(&employees::ports(), scope, user_id).await
    }

    async fn create(
        &self,
        tenant: &Tenant,
        actor: &User,
        details: EmployeeDetails,
        starting: Starting,
    ) -> laravel::Result<Result<Employee, Conflict>> {
        create_employee::run(&employees::ports(), tenant, actor, details, starting).await
    }

    async fn keep_nik(
        &self,
        tenant: &Tenant,
        actor: &User,
        employee: &Employee,
        nik: &str,
    ) -> laravel::Result<Result<(), Conflict>> {
        let identity = EmployeeIdentity {
            nik: Some(nik.to_owned()),
            ..EmployeeIdentity::default()
        };
        let note = Note {
            reason: "Konversi kandidat".to_owned(),
            effective_date: tenancy::today(),
            source: HistorySource::Form,
        };

        manage_identity::update(&employees::ports(), tenant, actor, employee, identity, note).await
    }

    async fn keep_cv(
        &self,
        tenant: &Tenant,
        actor: &User,
        employee: &Employee,
        name: String,
        mime: String,
        contents: Vec<u8>,
    ) -> laravel::Result<()> {
        let upload = manage_documents::Upload {
            kind: DocumentKind::Cv,
            name,
            mime,
            expires_on: None,
            contents,
        };

        manage_documents::add(&employees::ports(), tenant, actor, employee, upload).await
    }

    async fn start(&self, tenant: &Tenant, actor: &User, employee_id: u64) -> laravel::Result<bool> {
        start_incoming::now(&employees::ports(), tenant, Some(actor), employee_id).await
    }

    async fn invite(
        &self,
        tenant: &Tenant,
        actor: &User,
        token: Option<String>,
        employee: Employee,
    ) -> laravel::Result<Invitation> {
        manage_access::invite(&employees::ports(), tenant, actor, token, vec![employee]).await
    }

    async fn access_state(&self, scope: TenantScope, employee: &Employee) -> laravel::Result<&'static str> {
        let rows = manage_access::rows(&employees::ports(), scope, vec![employee.id]).await?;

        Ok(access_state(employee, rows.get(&employee.id)))
    }
}
