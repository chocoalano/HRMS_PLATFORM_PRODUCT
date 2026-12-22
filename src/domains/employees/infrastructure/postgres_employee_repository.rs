use laravel::db::{self, Builder, Condition};
use laravel::model::{create, update};
use laravel::pagination::Paginator;

use super::records::Employee as Row;
use crate::domains::employees::domain::repositories::EmployeeRepository;
use crate::domains::employees::domain::{Employee, EmployeeCriteria, EmployeeDetails, EmployeeStatus, StatusCounts};
use crate::shared::tenancy::TenantScope;
use crate::shared::tenancy::branch_access;

pub struct PostgresEmployeeRepository;

/// Employees of the tenant that have not been deleted. Every read of live employees starts here.
fn live(scope: TenantScope) -> Condition {
    Row::tenant_id.eq(scope.id()) & Row::deleted_at.is_null()
}

/// Those of them the person asking may see, when limited to branches.
fn shown() -> Option<Condition> {
    branch_access::limit().map(|ids| Row::id.is_in(ids))
}

fn here(scope: TenantScope) -> Condition {
    live(scope) & Row::status.ne(EmployeeStatus::Terminated) & Row::status.ne(EmployeeStatus::Resigned)
}

fn filtered(scope: TenantScope, criteria: &EmployeeCriteria) -> Builder<Row> {
    let matching = criteria
        .q
        .as_deref()
        .filter(|term| !term.trim().is_empty())
        .map(|term| Row::employee_number.contains(term) | Row::full_name.contains(term) | Row::email.contains(term));

    Row::query()
        .filter(live(scope))
        .filter(shown())
        .filter(matching)
        .filter(criteria.status.map(|status| Row::status.eq(status)))
        .filter(
            criteria
                .department
                .as_deref()
                .map(|name| db::raw!("lower(department) = lower({name})")),
        )
        .order_by(Row::employee_number.asc())
        .order_by(Row::id.asc())
}

fn entities(rows: impl IntoIterator<Item = Row>) -> Vec<Employee> {
    rows.into_iter().map(Employee::from).collect()
}

/// The row behind a live employee of the tenant, to write through.
async fn row(scope: TenantScope, employee: &Employee) -> laravel::Result<Row> {
    Row::query()
        .filter(live(scope) & Row::id.eq(employee.id))
        .first_or_fail()
        .await
}

impl EmployeeRepository for PostgresEmployeeRepository {
    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Employee>> {
        let found = Row::query()
            .filter(live(scope) & Row::id.eq(id))
            .filter(shown())
            .first()
            .await?;

        Ok(found.map(Employee::from))
    }

    async fn list_page(
        &self,
        scope: TenantScope,
        criteria: &EmployeeCriteria,
        per_page: u64,
        page: Option<u64>,
    ) -> laravel::Result<Paginator<Employee>> {
        let found = filtered(scope, criteria).paginate(per_page).page(page).await?;

        Ok(found.map(Employee::from))
    }

    async fn matching(&self, scope: TenantScope, criteria: &EmployeeCriteria) -> laravel::Result<Vec<Employee>> {
        Ok(entities(filtered(scope, criteria).get().await?))
    }

    async fn status_counts(&self, scope: TenantScope) -> laravel::Result<StatusCounts> {
        let count = async |status: EmployeeStatus| {
            Row::query()
                .filter(live(scope) & Row::status.eq(status))
                .filter(shown())
                .count()
                .await
        };
        let active = count(EmployeeStatus::Active).await?;
        let inactive = count(EmployeeStatus::Inactive).await?;
        let terminated = count(EmployeeStatus::Terminated).await?;
        let resigned = count(EmployeeStatus::Resigned).await?;
        let incoming = count(EmployeeStatus::Incoming).await?;

        Ok(StatusCounts {
            all: active + inactive + terminated + resigned,
            active,
            inactive,
            terminated,
            resigned,
            incoming,
        })
    }

    async fn everyone(&self, scope: TenantScope) -> laravel::Result<Vec<Employee>> {
        let found = Row::query()
            .filter(live(scope))
            .order_by(Row::employee_number.asc())
            .get()
            .await?;

        Ok(entities(found))
    }

    async fn number_taken(&self, scope: TenantScope, number: &str, except: Option<u64>) -> laravel::Result<bool> {
        Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::employee_number.eq(number))
            .filter(except.map(|id| Row::id.ne(id)))
            .exists()
            .await
    }

    async fn email_taken(&self, scope: TenantScope, email: Option<&str>, except: Option<u64>) -> laravel::Result<bool> {
        Row::query()
            .filter(here(scope) & Row::email.eq(email.map(str::to_owned)))
            .filter(except.map(|id| Row::id.ne(id)))
            .exists()
            .await
    }

    async fn insert(&self, scope: TenantScope, details: &EmployeeDetails) -> laravel::Result<Employee> {
        let details = details.clone();
        let row = create!(Row {
            tenant_id: scope.id(),
            employee_number: details.employee_number,
            full_name: details.full_name,
            email: details.email,
            phone: details.phone,
            birth_date: details.birth_date,
            gender: details.gender,
            department: details.department,
            position: details.position,
            hire_date: details.hire_date,
            status: details.status,
            address: details.address,
        })
        .await?;

        Ok(row.into())
    }

    async fn save(
        &self,
        scope: TenantScope,
        employee: &mut Employee,
        details: &EmployeeDetails,
    ) -> laravel::Result<()> {
        let mut row = row(scope, employee).await?;
        let details = details.clone();
        update!(row {
            employee_number: details.employee_number,
            full_name: details.full_name,
            email: details.email,
            phone: details.phone,
            birth_date: details.birth_date,
            gender: details.gender,
            department: details.department,
            position: details.position,
            hire_date: details.hire_date,
            status: details.status,
            address: details.address,
        })
        .await?;
        *employee = row.into();

        Ok(())
    }

    async fn save_contact(
        &self,
        scope: TenantScope,
        employee: &mut Employee,
        phone: Option<String>,
        address: Option<String>,
    ) -> laravel::Result<()> {
        let mut row = row(scope, employee).await?;
        update!(row {
            phone: phone,
            address: address,
        })
        .await?;
        *employee = row.into();

        Ok(())
    }

    async fn place(
        &self,
        scope: TenantScope,
        employee: &mut Employee,
        branch_id: u64,
        branch: &str,
    ) -> laravel::Result<()> {
        let mut row = row(scope, employee).await?;
        update!(row {
            branch_id: Some(branch_id),
            branch: Some(branch.to_owned()),
        })
        .await?;
        *employee = row.into();

        Ok(())
    }

    async fn delete(&self, scope: TenantScope, employee: &mut Employee) -> laravel::Result<()> {
        let mut row = row(scope, employee).await?;
        update!(row {
            deleted_at: laravel::now().timestamp(),
            user_id: None::<u64>,
        })
        .await?;
        *employee = row.into();

        Ok(())
    }

    async fn by_ids(&self, scope: TenantScope, ids: Vec<u64>) -> laravel::Result<Vec<Employee>> {
        let found = Row::query()
            .filter(live(scope) & Row::id.is_in(ids))
            .filter(shown())
            .order_by(Row::employee_number.asc())
            .get()
            .await?;

        Ok(entities(found))
    }

    async fn by_accounts(&self, scope: TenantScope, user_ids: Vec<u64>) -> laravel::Result<Vec<Employee>> {
        let found = Row::query()
            .filter(live(scope) & Row::user_id.is_in(user_ids))
            .get()
            .await?;

        Ok(entities(found))
    }

    async fn by_numbers(&self, scope: TenantScope, numbers: Vec<String>) -> laravel::Result<Vec<Employee>> {
        let found = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::employee_number.is_in(numbers))
            .get()
            .await?;

        Ok(entities(found))
    }

    async fn holding_emails(&self, scope: TenantScope, emails: Vec<String>) -> laravel::Result<Vec<Employee>> {
        let emails: Vec<Option<String>> = emails.into_iter().map(Some).collect();
        let found = Row::query()
            .filter(here(scope) & Row::email.is_in(emails))
            .get()
            .await?;

        Ok(entities(found))
    }

    async fn without_account(&self, scope: TenantScope) -> laravel::Result<Vec<Employee>> {
        let found = Row::query()
            .filter(here(scope) & Row::user_id.is_null() & !Row::email.is_null())
            .order_by(Row::employee_number.asc())
            .get()
            .await?;

        Ok(entities(found))
    }

    async fn unlinked_with_email(
        &self,
        scope: TenantScope,
        email: &str,
        user_id: u64,
    ) -> laravel::Result<Option<Employee>> {
        let not_taken_off = Row::unlinked_user_id.is_null() | Row::unlinked_user_id.ne(user_id);
        let found = Row::query()
            .filter(here(scope) & Row::user_id.is_null() & Row::email.eq(email) & not_taken_off)
            .order_by(Row::id.asc())
            .first()
            .await?;

        Ok(found.map(Employee::from))
    }

    async fn was_unlinked(&self, scope: TenantScope, id: u64, user_id: u64) -> laravel::Result<bool> {
        Row::query()
            .filter(live(scope) & Row::id.eq(id) & Row::unlinked_user_id.eq(user_id))
            .exists()
            .await
    }

    async fn remember_unlinked(&self, scope: TenantScope, id: u64, user_id: u64) -> laravel::Result<()> {
        update!(Row::query().filter(live(scope) & Row::id.eq(id)) {
            unlinked_user_id: Some(user_id)
        })
        .await?;

        Ok(())
    }

    async fn attach_account(&self, scope: TenantScope, id: u64, user_id: u64) -> laravel::Result<bool> {
        let changed = update!(Row::query().filter(live(scope) & Row::id.eq(id) & Row::user_id.is_null()) {
            user_id: Some(user_id)
        })
        .await?;

        Ok(changed == 1)
    }

    async fn detach_account(&self, scope: TenantScope, id: u64, user_id: u64) -> laravel::Result<bool> {
        let mine = Row::tenant_id.eq(scope.id()) & Row::id.eq(id) & Row::user_id.eq(user_id);
        let changed = update!(Row::query().filter(mine) { user_id: None::<u64> }).await?;

        Ok(changed != 0)
    }

    async fn release_account(&self, scope: TenantScope, user_id: u64) -> laravel::Result<Vec<Employee>> {
        let mine = Row::tenant_id.eq(scope.id()) & Row::user_id.eq(user_id);
        let linked = Row::query().filter(mine.clone()).lock_for_update().get().await?;
        update!(Row::query().filter(mine) { user_id: None::<u64> }).await?;

        Ok(entities(linked))
    }

    async fn linked_accounts(&self, scope: TenantScope) -> laravel::Result<Vec<u64>> {
        let linked: Vec<Option<u64>> = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & !Row::user_id.is_null())
            .pluck(Row::user_id)
            .await?;

        Ok(linked.into_iter().flatten().collect())
    }

    async fn holds_account(&self, scope: TenantScope, user_id: u64) -> laravel::Result<bool> {
        Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::user_id.eq(user_id))
            .exists()
            .await
    }

    async fn another_holds_account(
        &self,
        scope: TenantScope,
        except: u64,
        user_id: u64,
        account_email: &str,
    ) -> laravel::Result<bool> {
        let theirs = Row::user_id.eq(Some(user_id)) | Row::email.eq(Some(account_email.to_owned()));

        Row::query()
            .filter(here(scope) & Row::id.ne(except) & theirs)
            .exists()
            .await
    }

    async fn another_has_email(&self, scope: TenantScope, except: u64, email: &str) -> laravel::Result<bool> {
        Row::query()
            .filter(here(scope) & Row::id.ne(except) & Row::email.eq(Some(email.to_owned())))
            .exists()
            .await
    }

    async fn deleted_among(&self, scope: TenantScope, ids: Vec<u64>) -> laravel::Result<Vec<Employee>> {
        let found = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.is_in(ids) & !Row::deleted_at.is_null())
            .order_by(Row::employee_number.asc())
            .get()
            .await?;

        Ok(entities(found))
    }
}
