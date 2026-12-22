//! The ports to storage. Each method answers one question a use case asks; there is no general
//! query. Tenant data is read and written inside `tenancy::run`, and the `TenantScope` each method
//! takes is that of the verified workspace.

use std::collections::{HashMap, HashSet};

use laravel::pagination::Paginator;
use laravel::time::Timestamp;

use super::{
    AccessChange, AccessRecord, AccessStatus, Account, Asset, AssetDetails, AssetStatus, CompanyAsset, Decision,
    Difference, Document, DocumentDetails, DocumentKind, Employee, EmployeeCriteria, EmployeeDetails, EmployeeIdentity,
    EmploymentChange, EmploymentTerms, FieldChange, Handover, HistoryEntry, IdentityRequest, ImportRun, Issue,
    LoginAccess, Member, Note, Reminder, RowError, Source, StatusCounts, Wanted,
};
use super::{Evidence, ProfileChange, ProfileRequest, ProfileRequestState};
use super::{SignatureRequest, SignatureState, Template, TemplateDetails};
use crate::domains::employees::domain::{OffboardingItem, Tick};
use crate::domains::organization::Approval;
use crate::shared::tenancy::branch_access::Seen;
use crate::shared::tenancy::{Tenant, TenantScope};
use laravel::time::civil::Date;

/// The employees of a tenant. "Live" means not deleted.
pub trait EmployeeRepository: Send + Sync {
    /// A live employee.
    fn find(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Employee>>> + Send;

    /// A page of the live employees that match, ordered by number.
    fn list_page(
        &self,
        scope: TenantScope,
        criteria: &EmployeeCriteria,
        per_page: u64,
        page: Option<u64>,
    ) -> impl Future<Output = laravel::Result<Paginator<Employee>>> + Send;

    /// Every live employee that matches, ordered by number.
    fn matching(
        &self,
        scope: TenantScope,
        criteria: &EmployeeCriteria,
    ) -> impl Future<Output = laravel::Result<Vec<Employee>>> + Send;

    fn status_counts(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<StatusCounts>> + Send;

    /// Every live employee of the tenant, whatever branches the person asking is limited to, ordered
    /// by number. For telling whether somebody is on record already.
    fn everyone(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Employee>>> + Send;

    /// Whether another employee has the number, deleted ones included.
    fn number_taken(
        &self,
        scope: TenantScope,
        number: &str,
        except: Option<u64>,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Whether another live employee who has not left has the email.
    fn email_taken(
        &self,
        scope: TenantScope,
        email: Option<&str>,
        except: Option<u64>,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn insert(
        &self,
        scope: TenantScope,
        details: &EmployeeDetails,
    ) -> impl Future<Output = laravel::Result<Employee>> + Send;

    /// Writes the details and brings `employee` up to what is stored.
    fn save(
        &self,
        scope: TenantScope,
        employee: &mut Employee,
        details: &EmployeeDetails,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Writes the two fields a person keeps up to date themselves.
    fn save_contact(
        &self,
        scope: TenantScope,
        employee: &mut Employee,
        phone: Option<String>,
        address: Option<String>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Marks the employee deleted and lets go of their account.
    /// Moves the record to a branch.
    fn place(
        &self,
        scope: TenantScope,
        employee: &mut Employee,
        branch_id: u64,
        branch: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn delete(&self, scope: TenantScope, employee: &mut Employee) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The live employees among these ids, ordered by number.
    fn by_ids(&self, scope: TenantScope, ids: Vec<u64>) -> impl Future<Output = laravel::Result<Vec<Employee>>> + Send;

    /// The live employees linked to any of these accounts.
    fn by_accounts(
        &self,
        scope: TenantScope,
        user_ids: Vec<u64>,
    ) -> impl Future<Output = laravel::Result<Vec<Employee>>> + Send;

    /// The employees that have any of these numbers, deleted ones included.
    fn by_numbers(
        &self,
        scope: TenantScope,
        numbers: Vec<String>,
    ) -> impl Future<Output = laravel::Result<Vec<Employee>>> + Send;

    /// The live employees who have not left and hold any of these emails.
    fn holding_emails(
        &self,
        scope: TenantScope,
        emails: Vec<String>,
    ) -> impl Future<Output = laravel::Result<Vec<Employee>>> + Send;

    /// The live employees who have not left, have an email and no account, ordered by number.
    fn without_account(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Employee>>> + Send;

    /// The live, unlinked employee with this email who has not left, and from whom HR did not take
    /// this account off; the oldest of several.
    fn unlinked_with_email(
        &self,
        scope: TenantScope,
        email: &str,
        user_id: u64,
    ) -> impl Future<Output = laravel::Result<Option<Employee>>> + Send;

    /// Whether HR took this account off the employee by hand.
    fn was_unlinked(
        &self,
        scope: TenantScope,
        id: u64,
        user_id: u64,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Remembers that HR took this account off the employee.
    fn remember_unlinked(
        &self,
        scope: TenantScope,
        id: u64,
        user_id: u64,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Writes the link only if the employee is still free and not deleted, and says whether it did.
    fn attach_account(
        &self,
        scope: TenantScope,
        id: u64,
        user_id: u64,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Takes the account off only if the employee still holds it, and says whether it did.
    fn detach_account(
        &self,
        scope: TenantScope,
        id: u64,
        user_id: u64,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Takes the account off every employee of the tenant, locking them first, and returns those
    /// that held it. Call it in a transaction.
    fn release_account(
        &self,
        scope: TenantScope,
        user_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Employee>>> + Send;

    /// The accounts that employees of the tenant hold, deleted employees included.
    fn linked_accounts(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<u64>>> + Send;

    /// Whether the account has an employee, deleted ones included: the database allows one.
    fn holds_account(&self, scope: TenantScope, user_id: u64) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Whether another live employee who has not left holds the account, or the account's email.
    fn another_holds_account(
        &self,
        scope: TenantScope,
        except: u64,
        user_id: u64,
        account_email: &str,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Whether another live employee who has not left has the email.
    fn another_has_email(
        &self,
        scope: TenantScope,
        except: u64,
        email: &str,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// The deleted employees among these ids, ordered by number.
    fn deleted_among(
        &self,
        scope: TenantScope,
        ids: Vec<u64>,
    ) -> impl Future<Output = laravel::Result<Vec<Employee>>> + Send;
}

/// Where the tenant's employees' logins stand.
pub trait AccessRepository: Send + Sync {
    /// The rows of these employees, by employee.
    fn of_employees(
        &self,
        scope: TenantScope,
        ids: Vec<u64>,
    ) -> impl Future<Output = laravel::Result<HashMap<u64, LoginAccess>>> + Send;

    /// The employees that were asked for and whose request did not fail.
    fn asked_for(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<HashSet<u64>>> + Send;

    fn with_status(
        &self,
        scope: TenantScope,
        statuses: [AccessStatus; 2],
    ) -> impl Future<Output = laravel::Result<Vec<LoginAccess>>> + Send;

    /// Creates or replaces the employee's row.
    fn record(
        &self,
        scope: TenantScope,
        employee_id: u64,
        change: AccessChange,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Changes only the message of a row.
    fn note(&self, scope: TenantScope, id: u64, message: String) -> impl Future<Output = laravel::Result<()>> + Send;

    fn remove(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    fn exists(&self, scope: TenantScope, employee_id: u64) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn is_revoking(&self, scope: TenantScope, employee_id: u64) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Ends a revocation that is still under way as revoked.
    fn revoked(&self, scope: TenantScope, employee_id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Ends a revocation that is still under way as not done.
    fn revoke_failed(
        &self,
        scope: TenantScope,
        employee_id: u64,
        why: String,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Drops the row of a revocation that is still under way.
    fn forget_revoking(&self, scope: TenantScope, employee_id: u64)
    -> impl Future<Output = laravel::Result<()>> + Send;
}

/// The accounts of people the platform lets into a tenant. They are central, not the tenant's.
pub trait AccountDirectory: Send + Sync {
    /// A live account.
    fn find(&self, user_id: u64) -> impl Future<Output = laravel::Result<Option<Account>>> + Send;

    /// An account by the platform's id of the person, deleted ones included.
    fn by_sub(&self, sub: &str) -> impl Future<Output = laravel::Result<Option<Account>>> + Send;

    /// The live, verified accounts with this email, lowercased.
    fn verified_with_email(&self, email: &str) -> impl Future<Output = laravel::Result<Vec<Account>>> + Send;

    /// Whether the person may be told things of the tenant now: let in, and able to sign in.
    fn may_be_told(&self, scope: TenantScope, user_id: u64) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Whether the platform still lets the person into the tenant.
    fn is_member(&self, scope: TenantScope, user_id: u64) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// The lowercased emails of the tenant's live, verified members.
    fn member_emails(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<HashSet<String>>> + Send;

    /// Live members of the tenant other than `taken`, by name.
    fn members_except(
        &self,
        scope: TenantScope,
        taken: Vec<u64>,
        limit: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Account>>> + Send;

    /// The person, if a live member of the tenant and not among `taken`.
    fn member_except(
        &self,
        scope: TenantScope,
        taken: Vec<u64>,
        user_id: u64,
    ) -> impl Future<Output = laravel::Result<Option<Account>>> + Send;

    /// Every tenant known here, for work that goes through them all.
    fn tenants(&self) -> impl Future<Output = laravel::Result<Vec<Tenant>>> + Send;

    /// A tenant known here, by the id its rows carry.
    fn tenant(&self, id: u64) -> impl Future<Output = laravel::Result<Tenant>> + Send;

    /// A tenant known here, by the platform's id of it.
    fn tenant_by_public_id(&self, public_id: &str) -> impl Future<Output = laravel::Result<Tenant>> + Send;
}

/// Who is in a tenant and what each may do there.
pub trait PermissionRepository: Send + Sync {
    /// The people the platform lets into the tenant, by name.
    fn members(
        &self,
        tenant: &Tenant,
        page: Option<u64>,
        per_page: u64,
    ) -> impl Future<Output = laravel::Result<Paginator<Member>>> + Send;

    /// `None` for someone of another tenant, who left it or was deleted.
    fn member(&self, tenant: &Tenant, id: u64) -> impl Future<Output = laravel::Result<Option<Member>>> + Send;

    /// The tenant's people who hold the permission there and whose account is not suspended.
    fn holding(&self, tenant: &Tenant, permission: &str) -> impl Future<Output = laravel::Result<Vec<Account>>> + Send;

    /// The same, with those limited to some branches, each with the employees they see.
    fn holding_anywhere(
        &self,
        tenant: &Tenant,
        permission: &str,
    ) -> impl Future<Output = laravel::Result<Vec<(Account, Seen)>>> + Send;

    /// Makes the tenant ready to hold access. Call it before the transaction that changes it.
    fn prepare(&self, tenant: &Tenant) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Makes whoever else changes this person wait until this transaction ends.
    fn take_turn(&self, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    fn replace(
        &self,
        tenant: &Tenant,
        id: u64,
        roles: &[String],
        permissions: &[String],
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// The identity and pay numbers of a tenant's employees.
pub trait IdentityRepository: Send + Sync {
    fn of_employee(
        &self,
        scope: TenantScope,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Option<EmployeeIdentity>>> + Send;

    /// Every employee's numbers, by employee.
    fn all(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<HashMap<u64, EmployeeIdentity>>> + Send;

    /// `false` when there were none.
    fn remove(&self, scope: TenantScope, employee_id: u64) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Creates or replaces the employee's numbers.
    fn save(
        &self,
        scope: TenantScope,
        employee_id: u64,
        identity: &EmployeeIdentity,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The employees, still here or not, whose numbers hold this NIK.
    fn holding_nik(&self, scope: TenantScope, nik: &str) -> impl Future<Output = laravel::Result<Vec<u64>>> + Send;

    /// Makes others who write this NIK wait until the transaction ends.
    fn take_nik(&self, scope: TenantScope, nik: &str) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// The changes to the employment of a tenant's employees. Rows are never removed.
pub trait EmploymentRepository: Send + Sync {
    /// Every change of one employee, the latest day first.
    fn of_employee(
        &self,
        scope: TenantScope,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<EmploymentChange>>> + Send;

    fn add(
        &self,
        scope: TenantScope,
        employee_id: u64,
        terms: &EmploymentTerms,
        recorded_by: &str,
        approval: Approval,
    ) -> impl Future<Output = laravel::Result<EmploymentChange>> + Send;

    fn find(
        &self,
        scope: TenantScope,
        id: u64,
    ) -> impl Future<Output = laravel::Result<Option<EmploymentChange>>> + Send;

    /// Those asked for and not yet decided, the earliest day first.
    fn pending(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<EmploymentChange>>> + Send;

    /// The latest decided, approved or not, the latest first.
    fn decided(
        &self,
        scope: TenantScope,
        limit: u64,
    ) -> impl Future<Output = laravel::Result<Vec<EmploymentChange>>> + Send;

    /// Records the decision on a pending change, with the approval route as it then stood.
    fn decide(
        &self,
        scope: TenantScope,
        id: u64,
        approval: Approval,
        decided_by: &str,
        note: Option<&str>,
        route_snapshot: Option<&str>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The approved changes still waiting whose day has come, the earliest first.
    fn due(
        &self,
        scope: TenantScope,
        today: Date,
    ) -> impl Future<Output = laravel::Result<Vec<EmploymentChange>>> + Send;

    /// Moves a change that still waits to another day, and says whether there was one to move.
    fn redate(&self, scope: TenantScope, id: u64, day: Date) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Marks the change applied. `false` when it was no longer waiting.
    fn mark_applied(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Cancels a change still waiting. `false` when it was not.
    fn cancel(&self, scope: TenantScope, id: u64, reason: &str) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Every change of the tenant that has not been cancelled, waiting ones included.
    fn kept(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<EmploymentChange>>> + Send;

    /// Every change of the tenant that has been applied and not cancelled.
    fn applied(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<EmploymentChange>>> + Send;
}

/// Which notices have gone out.
pub trait ReminderRepository: Send + Sync {
    fn was_sent(&self, scope: TenantScope, reminder: &Reminder) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn mark_sent(&self, scope: TenantScope, reminder: &Reminder) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// What the company has put in employees' hands.
pub trait AssetRepository: Send + Sync {
    /// The latest handover first.
    fn of_employee(
        &self,
        scope: TenantScope,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Asset>>> + Send;

    /// Everything not yet returned, with who holds it.
    fn unreturned(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<(u64, Asset)>>> + Send;

    /// Writes the handover of this thing of the inventory.
    fn add(
        &self,
        scope: TenantScope,
        employee_id: u64,
        item: &CompanyAsset,
        handover: &Handover,
        recorded_by: &str,
    ) -> impl Future<Output = laravel::Result<Asset>> + Send;

    /// Makes whoever else writes to the inventory wait until this transaction ends.
    fn take_inventory(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The whole inventory, by code.
    fn inventory(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<CompanyAsset>>> + Send;

    /// Adds a thing to the inventory.
    fn register(
        &self,
        scope: TenantScope,
        code: &str,
        details: &AssetDetails,
        status: AssetStatus,
    ) -> impl Future<Output = laravel::Result<CompanyAsset>> + Send;

    fn update_item(
        &self,
        scope: TenantScope,
        id: u64,
        details: &AssetDetails,
        status: AssetStatus,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn set_status(
        &self,
        scope: TenantScope,
        id: u64,
        status: AssetStatus,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// `false` when it had already come back.
    fn take_back(
        &self,
        scope: TenantScope,
        id: u64,
        on: Date,
        condition: Option<&str>,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;
}

/// The papers of employees. A removed one is in none of the answers.
pub trait DocumentRepository: Send + Sync {
    /// The newest first.
    fn of_employee(
        &self,
        scope: TenantScope,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Document>>> + Send;

    /// Who holds which kind of paper.
    fn kinds_held(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<(u64, DocumentKind)>>> + Send;

    /// Every one of the tenant that has a last day.
    fn expiring(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Document>>> + Send;

    fn add(
        &self,
        scope: TenantScope,
        employee_id: u64,
        details: &DocumentDetails,
        uploaded_by: &str,
    ) -> impl Future<Output = laravel::Result<Document>> + Send;

    /// `false` when it was already removed.
    fn remove(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Every one of the employee's, the removed ones too: their files are still kept.
    fn every_of(
        &self,
        scope: TenantScope,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<Document>>> + Send;

    /// Takes the record itself away, for good.
    fn erase(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// What has been confirmed about those who left.
pub trait OffboardingRepository: Send + Sync {
    fn ticks(&self, scope: TenantScope, employee_id: u64) -> impl Future<Output = laravel::Result<Vec<Tick>>> + Send;

    /// `false` when it was ticked already.
    fn tick(
        &self,
        scope: TenantScope,
        employee_id: u64,
        item: OffboardingItem,
        by_sub: &str,
        by_name: &str,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// `false` when it was not ticked.
    fn untick(
        &self,
        scope: TenantScope,
        employee_id: u64,
        item: OffboardingItem,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Forgets the ticks of someone who came back.
    fn clear(&self, scope: TenantScope, employee_id: u64) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// What each master record was and became. Rows are only added.
pub trait HistoryRepository: Send + Sync {
    fn add(
        &self,
        scope: TenantScope,
        employee_id: u64,
        changes: &[FieldChange],
        note: &Note,
        actor_sub: Option<&str>,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The latest first.
    fn of_employee(
        &self,
        scope: TenantScope,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<HistoryEntry>>> + Send;
}

/// What is checked after the fact: the trail of confidential data, the imports and the differences.
pub trait OversightRepository: Send + Sync {
    /// A page of the audit entries with one of these actions, the latest first.
    fn access_log(
        &self,
        scope: TenantScope,
        actions: Vec<String>,
        per_page: u64,
        page: Option<u64>,
    ) -> impl Future<Output = laravel::Result<Paginator<AccessRecord>>> + Send;

    fn add_import_run(
        &self,
        scope: TenantScope,
        file_name: &str,
        actor_sub: &str,
        written: (u64, u64),
        errors: &[RowError],
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// The latest first.
    fn import_runs(
        &self,
        scope: TenantScope,
        limit: u64,
    ) -> impl Future<Output = laravel::Result<Vec<ImportRun>>> + Send;

    /// Makes another comparison of this source wait until the transaction ends.
    fn take_source(&self, scope: TenantScope, source: Source) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Those not settled, the soonest due first.
    fn open_issues(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Issue>>> + Send;

    fn open_issue(
        &self,
        scope: TenantScope,
        source: Source,
        difference: &Difference,
        due_on: Date,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Brings an open one up to what the list says now.
    fn update_values(
        &self,
        scope: TenantScope,
        id: u64,
        difference: &Difference,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    /// `false` when there is no such open one.
    fn assign(
        &self,
        scope: TenantScope,
        id: u64,
        owner_sub: Option<&str>,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// `false` when there is no such open one.
    fn settle(
        &self,
        scope: TenantScope,
        id: u64,
        resolution: &str,
        by_sub: Option<&str>,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;
}

/// Requests for the identity file.
pub trait ExportRequestRepository: Send + Sync {
    fn add(
        &self,
        scope: TenantScope,
        by_sub: &str,
        wanted: &Wanted,
    ) -> impl Future<Output = laravel::Result<IdentityRequest>> + Send;

    fn find(
        &self,
        scope: TenantScope,
        id: u64,
    ) -> impl Future<Output = laravel::Result<Option<IdentityRequest>>> + Send;

    /// The latest first.
    fn recent(
        &self,
        scope: TenantScope,
        limit: u64,
    ) -> impl Future<Output = laravel::Result<Vec<IdentityRequest>>> + Send;

    /// Those nobody has decided, the oldest first.
    fn pending(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<IdentityRequest>>> + Send;

    /// `false` when it has been decided already.
    fn decide(
        &self,
        scope: TenantScope,
        id: u64,
        by_sub: &str,
        decision: Decision,
        expires_at: Option<Timestamp>,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;
}

/// Templates, letters and the provider's events.
pub trait SignatureRepository: Send + Sync {
    /// By name.
    fn templates(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<Template>>> + Send;

    fn template(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<Option<Template>>> + Send;

    fn add_template(
        &self,
        scope: TenantScope,
        details: &TemplateDetails,
    ) -> impl Future<Output = laravel::Result<u64>> + Send;

    fn save_template(
        &self,
        scope: TenantScope,
        id: u64,
        details: &TemplateDetails,
    ) -> impl Future<Output = laravel::Result<()>> + Send;

    fn remove_template(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Keeps a new letter; its `id` is not read.
    fn add(&self, scope: TenantScope, request: &SignatureRequest) -> impl Future<Output = laravel::Result<u64>> + Send;

    fn find(
        &self,
        scope: TenantScope,
        id: u64,
    ) -> impl Future<Output = laravel::Result<Option<SignatureRequest>>> + Send;

    fn by_reference(
        &self,
        scope: TenantScope,
        reference: &str,
    ) -> impl Future<Output = laravel::Result<Option<SignatureRequest>>> + Send;

    /// The newest first.
    fn of_employee(
        &self,
        scope: TenantScope,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<SignatureRequest>>> + Send;

    /// Sent, viewed or declined, the newest first.
    fn unsettled(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<SignatureRequest>>> + Send;

    /// Moves a draft to sent. `false` when it is no longer a draft.
    fn sent(
        &self,
        scope: TenantScope,
        id: u64,
        reference: &str,
        hr_name: &str,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    /// Moves a letter on from the state it was read in. `false` when it has moved since.
    fn move_on(
        &self,
        scope: TenantScope,
        request: &SignatureRequest,
        to: SignatureState,
        signer_name: Option<&str>,
        reason: Option<&str>,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn attach(&self, scope: TenantScope, id: u64, document_id: u64)
    -> impl Future<Output = laravel::Result<()>> + Send;

    /// Removes a draft. `false` for anything else.
    fn discard(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn seen(
        &self,
        scope: TenantScope,
        provider: &str,
        event_id: &str,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn note_event(
        &self,
        scope: TenantScope,
        provider: &str,
        event_id: &str,
    ) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Requests of people to have their own record changed.
pub trait ProfileChangeRepository: Send + Sync {
    fn add(
        &self,
        scope: TenantScope,
        employee_id: u64,
        requested_by_sub: &str,
        change: &ProfileChange,
        evidence: Option<&Evidence>,
    ) -> impl Future<Output = laravel::Result<ProfileRequest>> + Send;

    fn find(&self, scope: TenantScope, id: u64)
    -> impl Future<Output = laravel::Result<Option<ProfileRequest>>> + Send;

    /// The latest of one person, newest first.
    fn of_employee(
        &self,
        scope: TenantScope,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<ProfileRequest>>> + Send;

    /// Every request still waiting, the longest waiting first.
    fn pending(&self, scope: TenantScope) -> impl Future<Output = laravel::Result<Vec<ProfileRequest>>> + Send;

    /// Settles a waiting request; `false` when it was not waiting.
    fn settle(
        &self,
        scope: TenantScope,
        id: u64,
        state: ProfileRequestState,
        by_sub: &str,
        note: Option<&str>,
    ) -> impl Future<Output = laravel::Result<bool>> + Send;

    fn every_of(
        &self,
        scope: TenantScope,
        employee_id: u64,
    ) -> impl Future<Output = laravel::Result<Vec<ProfileRequest>>> + Send;

    fn erase(&self, scope: TenantScope, id: u64) -> impl Future<Output = laravel::Result<()>> + Send;
}
