//! The employee use cases against fake ports: what they write, what they keep in the audit trail and
//! what they tell the rest of the platform, without a tenant database.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use crate::domains::employees::{
    AccessChange, AccessRepository, AccessStatus, Account, AccountDirectory, Answer, AppAccess, Asset, AssetRepository,
    AuditAction, AuditEntry, Conflict, Document, DocumentDetails, DocumentKind, DocumentRepository, Employee,
    EmployeeCriteria, EmployeeDetails, EmployeeEvent, EmployeeIdentity, EmployeeRepository, EmployeeStatus,
    EmploymentChange, EmploymentRepository, EmploymentTerms, EventName, Files, Handover, IdentityRepository, Journal,
    LoginAccess, Member, NoShows, Notices, PermissionRefusal, PermissionRepository, Ports, Reminder, ReminderLine,
    ReminderRepository, StatusCounts, create_employee, delete_employee, manage_permissions, update_employee,
};
use crate::domains::employees::{AccessRecord, Difference, ImportRun, Issue, OversightRepository, RowError, Source};
use crate::domains::employees::{
    Applied, OtherSignatures, SignatureProvider, SignatureReport, SignatureRepository, SignatureRequest,
    SignatureState, Template, TemplateDetails,
};
use crate::domains::employees::{
    AssetDetails, AssetStatus, CompanyAsset, FieldChange, HistoryEntry, HistoryRepository, HistorySource, Note,
    Starting,
};
use crate::domains::employees::{Decision, ExportRequestRepository, IdentityRequest, Wanted};
use crate::domains::employees::{
    Evidence, ProfileChange, ProfileChangeRepository, ProfileRequest, ProfileRequestState,
};
use crate::domains::employees::{OffboardingItem, OffboardingRepository, Tick};
use crate::domains::organization::{Answering, Approval, OrganizationPorts};
use crate::shared::auth::User;
use crate::shared::notifications::Aside;
use crate::shared::notifications::deadlines::Again;
use crate::shared::tenancy::branch_access::Seen;
use crate::shared::tenancy::{Tenant, TenantScope};
use crate::testing::create as app;
use laravel::model::create;
use laravel::pagination::Paginator;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::{Value, json};

#[derive(Default)]
struct Fakes {
    employees: FakeEmployees,
    access: FakeAccess,
    accounts: NoAccounts,
    platform: NoPlatform,
    journal: FakeJournal,
    permissions: FakePermissions,
    identities: NoIdentities,
    employments: NoEmployments,
    reminders: NoReminders,
    notices: NoNotices,
    assets: NoAssets,
    documents: NoDocuments,
    files: NoFiles,
    history: FakeHistory,
    oversight: NoOversight,
    export_requests: NoExportRequests,
    signatures: NoSignatures,
    provider: NoProvider,
    others: NoOthers,
    organization: OrganizationPorts,
    offboarding: NoOffboarding,
    no_shows: UnheardNoShows,
}

impl Ports for Fakes {
    type Employees = FakeEmployees;
    type Access = FakeAccess;
    type Accounts = NoAccounts;
    type Platform = NoPlatform;
    type Journal = FakeJournal;
    type Permissions = FakePermissions;
    type Identities = NoIdentities;
    type ProfileChanges = NoProfileChanges;
    type Employments = NoEmployments;
    type Reminders = NoReminders;
    type Notices = NoNotices;
    type Assets = NoAssets;
    type Documents = NoDocuments;
    type Files = NoFiles;
    type History = FakeHistory;

    fn history(&self) -> &FakeHistory {
        &self.history
    }

    type Oversight = NoOversight;

    fn oversight(&self) -> &NoOversight {
        &self.oversight
    }

    type ExportRequests = NoExportRequests;
    type Signatures = NoSignatures;
    type Provider = NoProvider;
    type Others = NoOthers;
    type Offboarding = NoOffboarding;
    type NoShows = UnheardNoShows;

    fn signatures(&self) -> &NoSignatures {
        &self.signatures
    }

    fn provider(&self) -> &NoProvider {
        &self.provider
    }

    fn others(&self) -> &NoOthers {
        &self.others
    }

    fn no_shows(&self) -> &UnheardNoShows {
        &self.no_shows
    }

    fn offboarding(&self) -> &NoOffboarding {
        &self.offboarding
    }

    fn organization(&self) -> &OrganizationPorts {
        &self.organization
    }

    /// These tests run without a tenant database, so no structure is kept.
    async fn keeps_structure(&self, _: TenantScope) -> laravel::Result<bool> {
        Ok(false)
    }

    fn export_requests(&self) -> &NoExportRequests {
        &self.export_requests
    }

    fn employees(&self) -> &FakeEmployees {
        &self.employees
    }

    fn access(&self) -> &FakeAccess {
        &self.access
    }

    fn accounts(&self) -> &NoAccounts {
        &self.accounts
    }

    fn platform(&self) -> &NoPlatform {
        &self.platform
    }

    fn journal(&self) -> &FakeJournal {
        &self.journal
    }

    fn permissions(&self) -> &FakePermissions {
        &self.permissions
    }

    fn identities(&self) -> &NoIdentities {
        &self.identities
    }

    fn profile_changes(&self) -> &NoProfileChanges {
        &NoProfileChanges
    }

    fn employments(&self) -> &NoEmployments {
        &self.employments
    }

    fn reminders(&self) -> &NoReminders {
        &self.reminders
    }

    fn notices(&self) -> &NoNotices {
        &self.notices
    }

    fn assets(&self) -> &NoAssets {
        &self.assets
    }

    fn documents(&self) -> &NoDocuments {
        &self.documents
    }

    fn files(&self) -> &NoFiles {
        &self.files
    }
}

#[derive(Default)]
struct NoOffboarding;

impl OffboardingRepository for NoOffboarding {
    async fn ticks(&self, _: TenantScope, _: u64) -> laravel::Result<Vec<Tick>> {
        unimplemented!()
    }

    async fn tick(&self, _: TenantScope, _: u64, _: OffboardingItem, _: &str, _: &str) -> laravel::Result<bool> {
        unimplemented!()
    }

    async fn untick(&self, _: TenantScope, _: u64, _: OffboardingItem) -> laravel::Result<bool> {
        unimplemented!()
    }

    async fn clear(&self, _: TenantScope, _: u64) -> laravel::Result<()> {
        Ok(())
    }
}

#[derive(Default)]
struct NoReminders;

impl ReminderRepository for NoReminders {
    async fn was_sent(&self, _: TenantScope, _: &Reminder) -> laravel::Result<bool> {
        unimplemented!()
    }

    async fn mark_sent(&self, _: TenantScope, _: &Reminder) -> laravel::Result<()> {
        unimplemented!()
    }
}

#[derive(Default)]
struct NoNotices;

impl Notices for NoNotices {
    async fn reminder_digest(&self, _: &Tenant, _: &Account, _: &[ReminderLine]) -> laravel::Result<()> {
        unimplemented!()
    }

    async fn in_app(&self, _: &Tenant, _: &str, _: &str, _: &str, _: Option<&str>) -> laravel::Result<()> {
        unimplemented!("no notice goes out in these use cases")
    }

    async fn waiting(&self, _: &Tenant, _: u64, _: &str, _: &str, _: Aside<'_>) -> laravel::Result<()> {
        unimplemented!("nothing waits for a decision in these use cases")
    }

    async fn profile_waiting(&self, _: &Tenant, _: u64, _: &str, _: &str, _: Aside<'_>) -> laravel::Result<()> {
        unimplemented!("nothing waits for a decision in these use cases")
    }

    async fn stuck(&self, _: &Tenant, _: &str, _: &str) -> laravel::Result<()> {
        unimplemented!("nothing waits for a decision in these use cases")
    }

    async fn due(&self, _: &Tenant, _: &str, _: &str) -> laravel::Result<Option<Again>> {
        Ok(None)
    }

    async fn settled(&self, _: &Tenant, _: &str) -> laravel::Result<()> {
        unimplemented!("nothing waits for a decision in these use cases")
    }
}

struct NoProfileChanges;

impl ProfileChangeRepository for NoProfileChanges {
    async fn add(
        &self,
        _: TenantScope,
        _: u64,
        _: &str,
        _: &ProfileChange,
        _: Option<&Evidence>,
    ) -> laravel::Result<ProfileRequest> {
        unimplemented!("no profile is asked to change in these use cases")
    }

    async fn find(&self, _: TenantScope, _: u64) -> laravel::Result<Option<ProfileRequest>> {
        unimplemented!()
    }

    async fn of_employee(&self, _: TenantScope, _: u64) -> laravel::Result<Vec<ProfileRequest>> {
        unimplemented!()
    }

    async fn pending(&self, _: TenantScope) -> laravel::Result<Vec<ProfileRequest>> {
        unimplemented!()
    }

    async fn settle(
        &self,
        _: TenantScope,
        _: u64,
        _: ProfileRequestState,
        _: &str,
        _: Option<&str>,
    ) -> laravel::Result<bool> {
        unimplemented!()
    }

    async fn every_of(&self, _: TenantScope, _: u64) -> laravel::Result<Vec<ProfileRequest>> {
        unimplemented!()
    }

    async fn erase(&self, _: TenantScope, _: u64) -> laravel::Result<()> {
        unimplemented!()
    }
}

#[derive(Default)]
struct NoAssets;

impl AssetRepository for NoAssets {
    async fn of_employee(&self, _: TenantScope, _: u64) -> laravel::Result<Vec<Asset>> {
        Ok(Vec::new())
    }

    async fn unreturned(&self, _: TenantScope) -> laravel::Result<Vec<(u64, Asset)>> {
        unimplemented!()
    }

    async fn add(&self, _: TenantScope, _: u64, _: &CompanyAsset, _: &Handover, _: &str) -> laravel::Result<Asset> {
        unimplemented!()
    }

    async fn take_inventory(&self, _: TenantScope) -> laravel::Result<()> {
        unimplemented!()
    }

    async fn inventory(&self, _: TenantScope) -> laravel::Result<Vec<CompanyAsset>> {
        unimplemented!()
    }

    async fn register(
        &self,
        _: TenantScope,
        _: &str,
        _: &AssetDetails,
        _: AssetStatus,
    ) -> laravel::Result<CompanyAsset> {
        unimplemented!()
    }

    async fn update_item(&self, _: TenantScope, _: u64, _: &AssetDetails, _: AssetStatus) -> laravel::Result<()> {
        unimplemented!()
    }

    async fn set_status(&self, _: TenantScope, _: u64, _: AssetStatus) -> laravel::Result<()> {
        unimplemented!()
    }

    async fn take_back(&self, _: TenantScope, _: u64, _: Date, _: Option<&str>) -> laravel::Result<bool> {
        unimplemented!()
    }
}

#[derive(Default)]
struct NoDocuments;

impl DocumentRepository for NoDocuments {
    async fn of_employee(&self, _: TenantScope, _: u64) -> laravel::Result<Vec<Document>> {
        Ok(Vec::new())
    }

    async fn kinds_held(&self, _: TenantScope) -> laravel::Result<Vec<(u64, DocumentKind)>> {
        unimplemented!()
    }

    async fn expiring(&self, _: TenantScope) -> laravel::Result<Vec<Document>> {
        Ok(Vec::new())
    }

    async fn add(&self, _: TenantScope, _: u64, _: &DocumentDetails, _: &str) -> laravel::Result<Document> {
        unimplemented!()
    }

    async fn remove(&self, _: TenantScope, _: u64) -> laravel::Result<bool> {
        unimplemented!()
    }

    async fn every_of(&self, _: TenantScope, _: u64) -> laravel::Result<Vec<Document>> {
        unimplemented!()
    }

    async fn erase(&self, _: TenantScope, _: u64) -> laravel::Result<()> {
        unimplemented!()
    }
}

#[derive(Default)]
struct NoFiles;

impl Files for NoFiles {
    async fn put(&self, _: &Tenant, _: &[u8]) -> laravel::Result<String> {
        unimplemented!()
    }

    async fn get(&self, _: &str) -> laravel::Result<Vec<u8>> {
        unimplemented!()
    }

    async fn remove(&self, _: &str) -> laravel::Result<()> {
        unimplemented!()
    }
}

/// No employment changes: the use cases here never record one.
#[derive(Default)]
struct NoEmployments;

impl EmploymentRepository for NoEmployments {
    async fn of_employee(&self, _: TenantScope, _: u64) -> laravel::Result<Vec<EmploymentChange>> {
        Ok(Vec::new())
    }

    async fn add(
        &self,
        _: TenantScope,
        _: u64,
        _: &EmploymentTerms,
        _: &str,
        _: Approval,
    ) -> laravel::Result<EmploymentChange> {
        unimplemented!()
    }

    async fn find(&self, _: TenantScope, _: u64) -> laravel::Result<Option<EmploymentChange>> {
        unimplemented!()
    }

    async fn pending(&self, _: TenantScope) -> laravel::Result<Vec<EmploymentChange>> {
        Ok(Vec::new())
    }

    async fn decided(&self, _: TenantScope, _: u64) -> laravel::Result<Vec<EmploymentChange>> {
        unimplemented!()
    }

    async fn decide(
        &self,
        _: TenantScope,
        _: u64,
        _: Approval,
        _: &str,
        _: Option<&str>,
        _: Option<&str>,
    ) -> laravel::Result<()> {
        unimplemented!()
    }

    async fn due(&self, _: TenantScope, _: Date) -> laravel::Result<Vec<EmploymentChange>> {
        unimplemented!()
    }

    async fn redate(&self, _: TenantScope, _: u64, _: Date) -> laravel::Result<bool> {
        unimplemented!()
    }

    async fn mark_applied(&self, _: TenantScope, _: u64) -> laravel::Result<bool> {
        unimplemented!()
    }

    async fn kept(&self, _: TenantScope) -> laravel::Result<Vec<EmploymentChange>> {
        Ok(Vec::new())
    }

    async fn applied(&self, _: TenantScope) -> laravel::Result<Vec<EmploymentChange>> {
        Ok(Vec::new())
    }

    async fn cancel(&self, _: TenantScope, _: u64, _: &str) -> laravel::Result<bool> {
        unimplemented!()
    }
}

/// Nobody's numbers were ever written.
#[derive(Default)]
struct NoIdentities;

impl IdentityRepository for NoIdentities {
    async fn remove(&self, _: TenantScope, _: u64) -> laravel::Result<bool> {
        unimplemented!()
    }

    async fn of_employee(&self, _: TenantScope, _: u64) -> laravel::Result<Option<EmployeeIdentity>> {
        Ok(None)
    }

    async fn all(&self, _: TenantScope) -> laravel::Result<HashMap<u64, EmployeeIdentity>> {
        unimplemented!()
    }

    async fn save(&self, _: TenantScope, _: u64, _: &EmployeeIdentity) -> laravel::Result<()> {
        unimplemented!()
    }

    async fn holding_nik(&self, _: TenantScope, _: &str) -> laravel::Result<Vec<u64>> {
        unimplemented!()
    }

    async fn take_nik(&self, _: TenantScope, _: &str) -> laravel::Result<()> {
        unimplemented!()
    }
}

/// One person in the tenant, and what they hold.
#[derive(Default)]
struct FakePermissions {
    held: Mutex<(Vec<String>, Vec<String>)>,
}

impl PermissionRepository for FakePermissions {
    async fn holding(&self, _: &Tenant, _: &str) -> laravel::Result<Vec<Account>> {
        unimplemented!()
    }

    async fn holding_anywhere(&self, _: &Tenant, _: &str) -> laravel::Result<Vec<(Account, Seen)>> {
        unimplemented!()
    }

    async fn members(&self, _: &Tenant, _: Option<u64>, _: u64) -> laravel::Result<Paginator<Member>> {
        unreachable!("the tests here save one person")
    }

    async fn member(&self, _: &Tenant, id: u64) -> laravel::Result<Option<Member>> {
        let (roles, permissions) = self.held.lock().unwrap().clone();

        Ok(Some(Member {
            account: Account {
                id,
                sub: "sub-budi".to_owned(),
                name: "Budi".to_owned(),
                email: "budi@example.test".to_owned(),
            },
            roles,
            permissions,
        }))
    }

    async fn prepare(&self, _: &Tenant) -> laravel::Result<()> {
        Ok(())
    }

    async fn take_turn(&self, _: u64) -> laravel::Result<()> {
        Ok(())
    }

    async fn replace(&self, _: &Tenant, _: u64, roles: &[String], permissions: &[String]) -> laravel::Result<()> {
        *self.held.lock().unwrap() = (roles.to_vec(), permissions.to_vec());

        Ok(())
    }
}

#[derive(Default)]
struct FakeEmployees {
    rows: Mutex<Vec<Employee>>,
    writes: Mutex<usize>,
}

impl FakeEmployees {
    fn all(&self) -> Vec<Employee> {
        self.rows.lock().unwrap().clone()
    }

    fn writes(&self) -> usize {
        *self.writes.lock().unwrap()
    }

    fn keep(&self, employee: &Employee) {
        *self.writes.lock().unwrap() += 1;
        let mut rows = self.rows.lock().unwrap();
        rows.retain(|row| row.id != employee.id);
        rows.push(employee.clone());
    }
}

fn apply(employee: &mut Employee, details: &EmployeeDetails) {
    let details = details.clone();
    employee.employee_number = details.employee_number;
    employee.full_name = details.full_name;
    employee.email = details.email;
    employee.phone = details.phone;
    employee.birth_date = details.birth_date;
    employee.gender = details.gender;
    employee.department = details.department;
    employee.position = details.position;
    employee.hire_date = details.hire_date;
    employee.status = details.status;
    employee.address = details.address;
}

impl EmployeeRepository for FakeEmployees {
    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Employee>> {
        Ok(self
            .all()
            .into_iter()
            .find(|row| row.tenant_id == scope.id() && row.id == id && row.deleted_at.is_none()))
    }

    async fn everyone(&self, scope: TenantScope) -> laravel::Result<Vec<Employee>> {
        Ok(self
            .all()
            .into_iter()
            .filter(|row| row.tenant_id == scope.id() && row.deleted_at.is_none())
            .collect())
    }

    async fn number_taken(&self, scope: TenantScope, number: &str, except: Option<u64>) -> laravel::Result<bool> {
        Ok(self
            .all()
            .iter()
            .any(|row| row.tenant_id == scope.id() && row.employee_number == number && Some(row.id) != except))
    }

    async fn email_taken(&self, scope: TenantScope, email: Option<&str>, except: Option<u64>) -> laravel::Result<bool> {
        Ok(email.is_some()
            && self
                .all()
                .iter()
                .any(|row| row.tenant_id == scope.id() && row.email.as_deref() == email && Some(row.id) != except))
    }

    async fn insert(&self, scope: TenantScope, details: &EmployeeDetails) -> laravel::Result<Employee> {
        let now = laravel::now().timestamp();
        let mut employee = Employee {
            id: self.all().len() as u64 + 1,
            tenant_id: scope.id(),
            employee_number: String::new(),
            full_name: String::new(),
            email: None,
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
            created_at: now,
            updated_at: now,
        };
        apply(&mut employee, details);
        self.keep(&employee);

        Ok(employee)
    }

    async fn save(&self, _: TenantScope, employee: &mut Employee, details: &EmployeeDetails) -> laravel::Result<()> {
        apply(employee, details);
        self.keep(employee);

        Ok(())
    }

    async fn save_contact(
        &self,
        _: TenantScope,
        employee: &mut Employee,
        phone: Option<String>,
        address: Option<String>,
    ) -> laravel::Result<()> {
        employee.phone = phone;
        employee.address = address;
        self.keep(employee);

        Ok(())
    }

    async fn place(&self, _: TenantScope, _: &mut Employee, _: u64, _: &str) -> laravel::Result<()> {
        unimplemented!()
    }

    async fn delete(&self, _: TenantScope, employee: &mut Employee) -> laravel::Result<()> {
        employee.deleted_at = Some(laravel::now().timestamp());
        self.keep(employee);

        Ok(())
    }

    async fn holds_account(&self, _: TenantScope, _: u64) -> laravel::Result<bool> {
        Ok(false)
    }

    async fn list_page(
        &self,
        _: TenantScope,
        _: &EmployeeCriteria,
        _: u64,
        _: Option<u64>,
    ) -> laravel::Result<Paginator<Employee>> {
        unimplemented!()
    }

    async fn matching(&self, _: TenantScope, _: &EmployeeCriteria) -> laravel::Result<Vec<Employee>> {
        unimplemented!()
    }

    async fn status_counts(&self, _: TenantScope) -> laravel::Result<StatusCounts> {
        unimplemented!()
    }

    async fn by_ids(&self, _: TenantScope, _: Vec<u64>) -> laravel::Result<Vec<Employee>> {
        unimplemented!()
    }

    async fn by_accounts(&self, _: TenantScope, _: Vec<u64>) -> laravel::Result<Vec<Employee>> {
        unimplemented!()
    }

    async fn by_numbers(&self, _: TenantScope, _: Vec<String>) -> laravel::Result<Vec<Employee>> {
        unimplemented!()
    }

    async fn holding_emails(&self, _: TenantScope, _: Vec<String>) -> laravel::Result<Vec<Employee>> {
        unimplemented!()
    }

    async fn without_account(&self, _: TenantScope) -> laravel::Result<Vec<Employee>> {
        unimplemented!()
    }

    async fn unlinked_with_email(&self, _: TenantScope, _: &str, _: u64) -> laravel::Result<Option<Employee>> {
        unimplemented!()
    }

    async fn was_unlinked(&self, _: TenantScope, _: u64, _: u64) -> laravel::Result<bool> {
        unimplemented!()
    }

    async fn remember_unlinked(&self, _: TenantScope, _: u64, _: u64) -> laravel::Result<()> {
        unimplemented!()
    }

    async fn attach_account(&self, _: TenantScope, _: u64, _: u64) -> laravel::Result<bool> {
        unimplemented!()
    }

    async fn detach_account(&self, _: TenantScope, _: u64, _: u64) -> laravel::Result<bool> {
        unimplemented!()
    }

    async fn release_account(&self, _: TenantScope, _: u64) -> laravel::Result<Vec<Employee>> {
        unimplemented!()
    }

    async fn linked_accounts(&self, _: TenantScope) -> laravel::Result<Vec<u64>> {
        unimplemented!()
    }

    async fn another_holds_account(&self, _: TenantScope, _: u64, _: u64, _: &str) -> laravel::Result<bool> {
        unimplemented!()
    }

    async fn another_has_email(&self, _: TenantScope, _: u64, _: &str) -> laravel::Result<bool> {
        unimplemented!()
    }

    async fn deleted_among(&self, _: TenantScope, _: Vec<u64>) -> laravel::Result<Vec<Employee>> {
        unimplemented!()
    }
}

/// Nobody was ever asked for.
#[derive(Default)]
struct FakeAccess;

impl AccessRepository for FakeAccess {
    async fn of_employees(&self, _: TenantScope, _: Vec<u64>) -> laravel::Result<HashMap<u64, LoginAccess>> {
        Ok(HashMap::new())
    }

    async fn asked_for(&self, _: TenantScope) -> laravel::Result<HashSet<u64>> {
        unimplemented!()
    }

    async fn with_status(&self, _: TenantScope, _: [AccessStatus; 2]) -> laravel::Result<Vec<LoginAccess>> {
        unimplemented!()
    }

    async fn record(&self, _: TenantScope, _: u64, _: AccessChange) -> laravel::Result<()> {
        unimplemented!()
    }

    async fn note(&self, _: TenantScope, _: u64, _: String) -> laravel::Result<()> {
        unimplemented!()
    }

    async fn remove(&self, _: TenantScope, _: u64) -> laravel::Result<()> {
        unimplemented!()
    }

    async fn exists(&self, _: TenantScope, _: u64) -> laravel::Result<bool> {
        unimplemented!()
    }

    async fn is_revoking(&self, _: TenantScope, _: u64) -> laravel::Result<bool> {
        unimplemented!()
    }

    async fn revoked(&self, _: TenantScope, _: u64) -> laravel::Result<()> {
        unimplemented!()
    }

    async fn revoke_failed(&self, _: TenantScope, _: u64, _: String) -> laravel::Result<()> {
        unimplemented!()
    }

    async fn forget_revoking(&self, _: TenantScope, _: u64) -> laravel::Result<()> {
        unimplemented!()
    }
}

/// No account at the platform fits anyone.
#[derive(Default)]
struct NoAccounts;

impl AccountDirectory for NoAccounts {
    async fn tenants(&self) -> laravel::Result<Vec<Tenant>> {
        unimplemented!()
    }

    async fn find(&self, _: u64) -> laravel::Result<Option<Account>> {
        Ok(None)
    }

    async fn by_sub(&self, _: &str) -> laravel::Result<Option<Account>> {
        Ok(None)
    }

    async fn verified_with_email(&self, _: &str) -> laravel::Result<Vec<Account>> {
        Ok(Vec::new())
    }

    async fn may_be_told(&self, _: TenantScope, _: u64) -> laravel::Result<bool> {
        unimplemented!()
    }

    async fn is_member(&self, _: TenantScope, _: u64) -> laravel::Result<bool> {
        Ok(false)
    }

    async fn member_emails(&self, _: TenantScope) -> laravel::Result<HashSet<String>> {
        Ok(HashSet::new())
    }

    async fn members_except(&self, _: TenantScope, _: Vec<u64>, _: u64) -> laravel::Result<Vec<Account>> {
        unimplemented!()
    }

    async fn member_except(&self, _: TenantScope, _: Vec<u64>, _: u64) -> laravel::Result<Option<Account>> {
        unimplemented!()
    }

    async fn tenant(&self, _: u64) -> laravel::Result<Tenant> {
        unimplemented!()
    }

    async fn tenant_by_public_id(&self, _: &str) -> laravel::Result<Tenant> {
        unimplemented!()
    }
}

/// These use cases never call the platform.
#[derive(Default)]
struct NoPlatform;

impl AppAccess for NoPlatform {
    async fn call(&self, _: &Tenant, _: &str, _: &Value, _: Option<&str>) -> laravel::Result<Answer> {
        unimplemented!()
    }
}

#[derive(Default)]
struct FakeJournal {
    audits: Mutex<Vec<(u64, Option<String>, AuditEntry)>>,
    events: Mutex<Vec<(u64, EmployeeEvent)>>,
    broken: bool,
}

impl FakeJournal {
    fn audited(&self) -> Vec<(AuditAction, String)> {
        self.audits
            .lock()
            .unwrap()
            .iter()
            .map(|(_, _, entry)| (entry.action, entry.subject.clone()))
            .collect()
    }

    fn published(&self) -> Vec<(EventName, String)> {
        self.events
            .lock()
            .unwrap()
            .iter()
            .map(|(_, event)| (event.name, event.employee_number.clone()))
            .collect()
    }
}

impl Journal for FakeJournal {
    async fn audit(&self, tenant: &Tenant, actor: Option<&User>, entry: AuditEntry) -> laravel::Result<()> {
        let actor = actor.map(|user| user.sub.clone());
        self.audits.lock().unwrap().push((tenant.id, actor, entry));

        Ok(())
    }

    async fn publish(&self, tenant: &Tenant, _: Option<&User>, event: EmployeeEvent) -> laravel::Result<()> {
        if self.broken {
            return Err(laravel::abort_with(503, "the outbox is away"));
        }
        self.events.lock().unwrap().push((tenant.id, event));

        Ok(())
    }
}

#[derive(Default)]
struct FakeHistory {
    kept: Mutex<Vec<(u64, Vec<FieldChange>, String)>>,
}

impl HistoryRepository for FakeHistory {
    async fn add(
        &self,
        _: TenantScope,
        employee_id: u64,
        changes: &[FieldChange],
        note: &Note,
        _: Option<&str>,
    ) -> laravel::Result<()> {
        let kept = (employee_id, changes.to_vec(), note.reason.clone());
        self.kept.lock().unwrap().push(kept);

        Ok(())
    }

    async fn of_employee(&self, _: TenantScope, _: u64) -> laravel::Result<Vec<HistoryEntry>> {
        Ok(Vec::new())
    }
}

fn note() -> Note {
    Note {
        reason: "Perbaikan data".to_owned(),
        effective_date: crate::shared::tenancy::today(),
        source: HistorySource::Form,
    }
}

async fn people() -> (Tenant, User) {
    let tenant = create!(Tenant {
        sso_tenant_id: "01900000-0000-7000-8000-000000000001",
        name: "Maju Jaya",
        ..
    })
    .await
    .unwrap();
    let actor = create!(User {
        sub: "sub-budi",
        name: "Budi",
        email: "budi@example.test",
        ..
    })
    .await
    .unwrap();

    (tenant, actor)
}

/// No email and no account, so nothing is linked and no access has to be taken away.
fn details(number: &str, name: &str) -> EmployeeDetails {
    EmployeeDetails {
        employee_number: number.to_owned(),
        full_name: name.to_owned(),
        email: None,
        phone: None,
        birth_date: None,
        gender: None,
        department: None,
        position: None,
        hire_date: None,
        status: EmployeeStatus::Active,
        address: None,
    }
}

async fn hired(fakes: &Fakes, tenant: &Tenant, number: &str) -> Employee {
    fakes
        .employees
        .insert(TenantScope::of(tenant), &details(number, "Andi"))
        .await
        .unwrap()
}

#[laravel::test(app = app)]
async fn adding_an_employee_is_kept_in_the_trail_and_told_to_the_platform() {
    let (tenant, actor) = people().await;
    let fakes = Fakes::default();

    let employee = create_employee::run(&fakes, &tenant, &actor, details("E-001", "Andi"), Starting::default())
        .await
        .unwrap()
        .unwrap();

    assert_eq!(employee.tenant_id, tenant.id);
    assert_eq!(fakes.journal.audited(), [(AuditAction::Created, "E-001".to_owned())]);
    assert_eq!(fakes.journal.published(), [(EventName::Created, "E-001".to_owned())]);
    let audits = fakes.journal.audits.lock().unwrap();
    assert_eq!(audits[0].0, tenant.id);
    assert_eq!(audits[0].1.as_deref(), Some("sub-budi"));
}

#[laravel::test(app = app)]
async fn a_taken_number_writes_and_says_nothing() {
    let (tenant, actor) = people().await;
    let fakes = Fakes::default();
    hired(&fakes, &tenant, "E-001").await;

    let outcome = create_employee::run(&fakes, &tenant, &actor, details("E-001", "Sari"), Starting::default())
        .await
        .unwrap();

    assert_eq!(outcome.unwrap_err(), Conflict::Number);
    assert_eq!(fakes.employees.all().len(), 1);
    assert!(fakes.journal.audited().is_empty());
    assert!(fakes.journal.published().is_empty());
}

#[laravel::test(app = app)]
async fn saving_nothing_new_writes_and_says_nothing() {
    let (tenant, actor) = people().await;
    let fakes = Fakes::default();
    let employee = hired(&fakes, &tenant, "E-001").await;

    update_employee::run(&fakes, &tenant, &actor, employee, details("E-001", "Andi"), note())
        .await
        .unwrap()
        .unwrap();

    assert_eq!(fakes.employees.writes(), 1, "only the insert that set the test up");
    assert!(fakes.journal.audited().is_empty());
    assert!(fakes.journal.published().is_empty());
}

#[laravel::test(app = app)]
async fn a_change_is_told_as_updated_and_the_end_of_employment_as_terminated() {
    let (tenant, actor) = people().await;
    let fakes = Fakes::default();
    let employee = hired(&fakes, &tenant, "E-001").await;

    update_employee::run(
        &fakes,
        &tenant,
        &actor,
        employee.clone(),
        details("E-001", "Andi Pratama"),
        note(),
    )
    .await
    .unwrap()
    .unwrap();
    let mut left = details("E-001", "Andi");
    left.status = EmployeeStatus::Terminated;
    update_employee::run(&fakes, &tenant, &actor, employee, left, note())
        .await
        .unwrap()
        .unwrap();

    assert_eq!(
        fakes.journal.published(),
        [
            (EventName::Updated, "E-001".to_owned()),
            (EventName::Terminated, "E-001".to_owned()),
        ]
    );
    assert_eq!(fakes.journal.events.lock().unwrap()[0].1.fields, ["full_name"]);
}

#[laravel::test(app = app)]
async fn what_a_person_changes_on_their_own_record_is_an_update() {
    let (tenant, actor) = people().await;
    let fakes = Fakes::default();
    let employee = hired(&fakes, &tenant, "E-001").await;

    update_employee::contact(&fakes, &tenant, &actor, employee, Some("0812".to_owned()), None)
        .await
        .unwrap();

    assert_eq!(
        fakes.journal.audited(),
        [(AuditAction::ProfileUpdated, "E-001".to_owned())]
    );
    assert_eq!(fakes.journal.published(), [(EventName::Updated, "E-001".to_owned())]);
    assert_eq!(
        fakes.journal.audits.lock().unwrap()[0].2.meta,
        json!({ "fields": ["phone"] })
    );
}

#[laravel::test(app = app)]
async fn deleting_ends_employment_once() {
    let (tenant, actor) = people().await;
    let fakes = Fakes::default();
    let working = hired(&fakes, &tenant, "E-001").await;
    let mut gone = hired(&fakes, &tenant, "E-002").await;
    gone.status = EmployeeStatus::Terminated;

    delete_employee::run(&fakes, &tenant, &actor, working, "Data ganda".to_owned())
        .await
        .unwrap()
        .unwrap();
    delete_employee::run(&fakes, &tenant, &actor, gone, "Data ganda".to_owned())
        .await
        .unwrap()
        .unwrap();

    assert_eq!(
        fakes.journal.audited(),
        [
            (AuditAction::Deleted, "E-001".to_owned()),
            (AuditAction::Deleted, "E-002".to_owned()),
        ]
    );
    assert_eq!(fakes.journal.published(), [(EventName::Terminated, "E-001".to_owned())]);
}

#[laravel::test(app = app)]
async fn a_change_that_cannot_be_told_is_an_error() {
    let (tenant, actor) = people().await;
    let fakes = Fakes {
        journal: FakeJournal {
            broken: true,
            ..FakeJournal::default()
        },
        ..Fakes::default()
    };

    let outcome = create_employee::run(&fakes, &tenant, &actor, details("E-001", "Andi"), Starting::default()).await;

    assert!(outcome.is_err());
}

fn chosen(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[laravel::test(app = app)]
async fn a_change_of_permissions_is_saved_and_kept_in_the_trail() {
    let (tenant, actor) = people().await;
    let fakes = Fakes::default();

    let changed = manage_permissions::update(
        &fakes,
        &tenant,
        &actor,
        false,
        7,
        chosen(&["hr_officer"]),
        chosen(&["employees.view"]),
    )
    .await
    .unwrap();

    assert_eq!(changed, Ok(true));
    assert_eq!(
        *fakes.permissions.held.lock().unwrap(),
        (chosen(&["hr_officer"]), chosen(&["employees.view"]))
    );
    assert_eq!(
        fakes.journal.audited(),
        [(AuditAction::PermissionsUpdated, "7".to_owned())]
    );
    assert!(fakes.journal.published().is_empty());
}

#[laravel::test(app = app)]
async fn saving_the_permissions_a_person_already_has_leaves_no_trail() {
    let (tenant, actor) = people().await;
    let fakes = Fakes::default();

    let changed = manage_permissions::update(&fakes, &tenant, &actor, false, 7, Vec::new(), Vec::new())
        .await
        .unwrap();

    assert_eq!(changed, Ok(false));
    assert!(fakes.journal.audited().is_empty());
}

#[laravel::test(app = app)]
async fn only_an_administrator_says_who_manages_permissions() {
    let (tenant, actor) = people().await;
    let fakes = Fakes::default();
    let manage = chosen(&["permissions.manage"]);

    let by_manager = manage_permissions::update(&fakes, &tenant, &actor, false, 7, Vec::new(), manage.clone())
        .await
        .unwrap();

    assert_eq!(by_manager, Err(PermissionRefusal::ManageOnlyByAdmins));
    assert!(fakes.permissions.held.lock().unwrap().1.is_empty());
    assert!(fakes.journal.audited().is_empty());

    let by_admin = manage_permissions::update(&fakes, &tenant, &actor, true, 7, Vec::new(), manage)
        .await
        .unwrap();

    assert_eq!(by_admin, Ok(true));
}

/// No use case tested here looks back at what happened.
#[derive(Default)]
struct NoOversight;

impl OversightRepository for NoOversight {
    async fn access_log(
        &self,
        _: TenantScope,
        _: Vec<String>,
        _: u64,
        _: Option<u64>,
    ) -> laravel::Result<Paginator<AccessRecord>> {
        unimplemented!("not used by these use cases")
    }

    async fn add_import_run(
        &self,
        _: TenantScope,
        _: &str,
        _: &str,
        _: (u64, u64),
        _: &[RowError],
    ) -> laravel::Result<()> {
        unimplemented!("not used by these use cases")
    }

    async fn import_runs(&self, _: TenantScope, _: u64) -> laravel::Result<Vec<ImportRun>> {
        unimplemented!("not used by these use cases")
    }

    async fn take_source(&self, _: TenantScope, _: Source) -> laravel::Result<()> {
        unimplemented!("not used by these use cases")
    }

    async fn open_issues(&self, _: TenantScope) -> laravel::Result<Vec<Issue>> {
        unimplemented!("not used by these use cases")
    }

    async fn open_issue(&self, _: TenantScope, _: Source, _: &Difference, _: Date) -> laravel::Result<()> {
        unimplemented!("not used by these use cases")
    }

    async fn update_values(&self, _: TenantScope, _: u64, _: &Difference) -> laravel::Result<()> {
        unimplemented!("not used by these use cases")
    }

    async fn assign(&self, _: TenantScope, _: u64, _: Option<&str>) -> laravel::Result<bool> {
        unimplemented!("not used by these use cases")
    }

    async fn settle(&self, _: TenantScope, _: u64, _: &str, _: Option<&str>) -> laravel::Result<bool> {
        unimplemented!("not used by these use cases")
    }
}

/// No use case tested here asks for the identity file.
#[derive(Default)]
struct NoExportRequests;

impl ExportRequestRepository for NoExportRequests {
    async fn add(&self, _: TenantScope, _: &str, _: &Wanted) -> laravel::Result<IdentityRequest> {
        unimplemented!("not used by these use cases")
    }

    async fn find(&self, _: TenantScope, _: u64) -> laravel::Result<Option<IdentityRequest>> {
        unimplemented!("not used by these use cases")
    }

    async fn recent(&self, _: TenantScope, _: u64) -> laravel::Result<Vec<IdentityRequest>> {
        unimplemented!("not used by these use cases")
    }

    async fn pending(&self, _: TenantScope) -> laravel::Result<Vec<IdentityRequest>> {
        unimplemented!("not used by these use cases")
    }

    async fn decide(
        &self,
        _: TenantScope,
        _: u64,
        _: &str,
        _: Decision,
        _: Option<Timestamp>,
    ) -> laravel::Result<bool> {
        unimplemented!("not used by these use cases")
    }
}

/// No use case tested here has a letter signed.
#[derive(Default)]
struct NoSignatures;

impl SignatureRepository for NoSignatures {
    async fn templates(&self, _: TenantScope) -> laravel::Result<Vec<Template>> {
        unimplemented!("not used by these use cases")
    }

    async fn template(&self, _: TenantScope, _: u64) -> laravel::Result<Option<Template>> {
        unimplemented!("not used by these use cases")
    }

    async fn add_template(&self, _: TenantScope, _: &TemplateDetails) -> laravel::Result<u64> {
        unimplemented!("not used by these use cases")
    }

    async fn save_template(&self, _: TenantScope, _: u64, _: &TemplateDetails) -> laravel::Result<()> {
        unimplemented!("not used by these use cases")
    }

    async fn remove_template(&self, _: TenantScope, _: u64) -> laravel::Result<()> {
        unimplemented!("not used by these use cases")
    }

    async fn add(&self, _: TenantScope, _: &SignatureRequest) -> laravel::Result<u64> {
        unimplemented!("not used by these use cases")
    }

    async fn find(&self, _: TenantScope, _: u64) -> laravel::Result<Option<SignatureRequest>> {
        unimplemented!("not used by these use cases")
    }

    async fn by_reference(&self, _: TenantScope, _: &str) -> laravel::Result<Option<SignatureRequest>> {
        unimplemented!("not used by these use cases")
    }

    async fn of_employee(&self, _: TenantScope, _: u64) -> laravel::Result<Vec<SignatureRequest>> {
        unimplemented!("not used by these use cases")
    }

    async fn unsettled(&self, _: TenantScope) -> laravel::Result<Vec<SignatureRequest>> {
        unimplemented!("not used by these use cases")
    }

    async fn sent(&self, _: TenantScope, _: u64, _: &str, _: &str) -> laravel::Result<bool> {
        unimplemented!("not used by these use cases")
    }

    async fn move_on(
        &self,
        _: TenantScope,
        _: &SignatureRequest,
        _: SignatureState,
        _: Option<&str>,
        _: Option<&str>,
    ) -> laravel::Result<bool> {
        unimplemented!("not used by these use cases")
    }

    async fn attach(&self, _: TenantScope, _: u64, _: u64) -> laravel::Result<()> {
        unimplemented!("not used by these use cases")
    }

    async fn discard(&self, _: TenantScope, _: u64) -> laravel::Result<bool> {
        unimplemented!("not used by these use cases")
    }

    async fn seen(&self, _: TenantScope, _: &str, _: &str) -> laravel::Result<bool> {
        unimplemented!("not used by these use cases")
    }

    async fn note_event(&self, _: TenantScope, _: &str, _: &str) -> laravel::Result<()> {
        unimplemented!("not used by these use cases")
    }
}

#[derive(Default)]
struct NoOthers;

#[derive(Default)]
struct UnheardNoShows;

impl NoShows for UnheardNoShows {
    fn never_started<'a>(&'a self, _: &'a Tenant, _: Option<&'a User>, _: u64) -> Answering<'a, ()> {
        unimplemented!("not used by these use cases")
    }
}

impl OtherSignatures for NoOthers {
    fn receive<'a>(
        &'a self,
        _: &'a Tenant,
        _: &'a str,
        _: SignatureReport,
        _: Option<String>,
    ) -> Answering<'a, Option<Applied>> {
        unimplemented!("not used by these use cases")
    }
}

#[derive(Default)]
struct NoProvider;

impl SignatureProvider for NoProvider {
    fn name(&self) -> &'static str {
        "none"
    }

    async fn send(&self, _: &str, _: &str) -> laravel::Result<String> {
        unimplemented!("not used by these use cases")
    }
}
