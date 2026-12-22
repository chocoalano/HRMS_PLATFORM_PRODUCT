//! Employees as the pages receive them.

use std::collections::HashMap;

use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::Serialize;
use serde_json::Value;

use crate::domains::employees::change_profile::Review;
use crate::domains::employees::{
    AccessRecord, Account, Asset, AssetKind, AssetStatus, CompanyAsset, Document, DocumentKind, Employee,
    EmployeeIdentity, EmployeeStatus, EmploymentChange, EmploymentType, FieldChange, HistoryEntry, HistorySource,
    IdentityRequest, ImportRun, Issue, LoginAccess, Member, Movement, ProfileRequest, ProfileRequestState,
    RequestState, RowError, SignatureRequest, Source, Template, access_state,
};
use crate::domains::employees::{OffboardingItem, OffboardingLine};
use crate::domains::organization::{Approval, LineKind, Person, ReportingLine, Route, prorates};

/// An employee as the pages show it. The tenant and the deletion mark stay on the server.
#[derive(Serialize)]
pub struct EmployeeView {
    id: u64,
    employee_number: String,
    full_name: String,
    email: Option<String>,
    phone: Option<String>,
    birth_date: Option<Date>,
    gender: Option<String>,
    department: Option<String>,
    position: Option<String>,
    hire_date: Option<Date>,
    status: EmployeeStatus,
    address: Option<String>,
    user_id: Option<u64>,
    created_at: Timestamp,
    updated_at: Timestamp,
}

impl From<Employee> for EmployeeView {
    fn from(employee: Employee) -> Self {
        Self {
            id: employee.id,
            employee_number: employee.employee_number,
            full_name: employee.full_name,
            email: employee.email,
            phone: employee.phone,
            birth_date: employee.birth_date,
            gender: employee.gender,
            department: employee.department,
            position: employee.position,
            hire_date: employee.hire_date,
            status: employee.status,
            address: employee.address,
            user_id: employee.user_id,
            created_at: employee.created_at,
            updated_at: employee.updated_at,
        }
    }
}

/// How an employee's access reads, with why when the platform refused or failed.
#[derive(Serialize)]
pub struct AccessView {
    state: &'static str,
    message: Option<String>,
}

impl AccessView {
    pub fn of(employee: &Employee, row: Option<&LoginAccess>) -> Self {
        Self {
            state: access_state(employee, row),
            message: row.and_then(|row| row.message.clone()),
        }
    }
}

/// An account as the screen that links one lists it: nothing but who it is.
#[derive(Serialize)]
pub struct AccountView {
    id: u64,
    name: String,
    email: String,
}

impl From<Account> for AccountView {
    fn from(account: Account) -> Self {
        Self {
            id: account.id,
            name: account.name,
            email: account.email,
        }
    }
}

/// A row of the list, with where the employee's login stands.
#[derive(Serialize)]
pub struct ListedEmployee {
    #[serde(flatten)]
    pub employee: EmployeeView,
    pub access: AccessView,
    pub email_problem: Option<&'static str>,
}

/// A person's own record as their page shows it: no ids, no tenant, no deletion mark.
#[derive(Serialize)]
pub struct ProfileView {
    employee_number: String,
    full_name: String,
    email: Option<String>,
    phone: Option<String>,
    birth_date: Option<Date>,
    gender: Option<String>,
    department: Option<String>,
    position: Option<String>,
    hire_date: Option<Date>,
    status: EmployeeStatus,
    address: Option<String>,
}

impl From<Employee> for ProfileView {
    fn from(employee: Employee) -> Self {
        Self {
            employee_number: employee.employee_number,
            full_name: employee.full_name,
            email: employee.email,
            phone: employee.phone,
            birth_date: employee.birth_date,
            gender: employee.gender,
            department: employee.department,
            position: employee.position,
            hire_date: employee.hire_date,
            status: employee.status,
            address: employee.address,
        }
    }
}

/// A person on the list, with the employee record linked to their account. `permissions` are the
/// ones granted directly, apart from the roles. `is_self` marks the one looking at the list.
#[derive(Serialize)]
pub struct PersonView {
    id: u64,
    name: String,
    email: String,
    roles: Vec<String>,
    permissions: Vec<String>,
    employee: Option<EmployeeSummary>,
    is_self: bool,
}

#[derive(Serialize)]
struct EmployeeSummary {
    employee_number: String,
    full_name: String,
}

impl PersonView {
    pub fn new(member: Member, employee: Option<Employee>, viewer: u64) -> Self {
        Self {
            is_self: member.account.id == viewer,
            id: member.account.id,
            name: member.account.name,
            email: member.account.email,
            roles: member.roles,
            permissions: member.permissions,
            employee: employee.map(|employee| EmployeeSummary {
                employee_number: employee.employee_number,
                full_name: employee.full_name,
            }),
        }
    }
}

/// Identity and pay numbers as a page receives them: in full, or masked by the domain beforehand.
#[derive(Serialize)]
pub struct IdentityView {
    nik: Option<String>,
    npwp: Option<String>,
    bpjs_health: Option<String>,
    bpjs_employment: Option<String>,
    ptkp_status: Option<String>,
    bank_name: Option<String>,
    bank_account: Option<String>,
    bank_holder: Option<String>,
}

impl From<EmployeeIdentity> for IdentityView {
    fn from(identity: EmployeeIdentity) -> Self {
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

/// One change of employment as the pages show it.
#[derive(Serialize)]
pub struct EmploymentView {
    id: u64,
    movement: Movement,
    branch: Option<String>,
    manager_id: Option<u64>,
    /// It starts inside a pay period.
    prorate: bool,
    decision_note: Option<String>,
    employment_type: EmploymentType,
    position: Option<String>,
    department: Option<String>,
    contract_end: Option<Date>,
    effective_date: Date,
    reason: String,
    /// `proposed`, `waiting`, `applied`, `rejected` or `cancelled`.
    state: &'static str,
    cancel_reason: Option<String>,
    affects_salary: bool,
    document_id: Option<u64>,
    never_started: bool,
}

impl EmploymentView {
    fn new(change: EmploymentChange, cutoff: Option<u8>) -> Self {
        let state = match (change.cancelled_at, change.applied_at, change.approval) {
            (Some(_), _, _) => "cancelled",
            (None, _, Approval::Rejected) => "rejected",
            (None, _, Approval::Pending) => "proposed",
            (None, Some(_), Approval::Approved) => "applied",
            (None, None, Approval::Approved) => "waiting",
        };

        Self {
            id: change.id,
            movement: change.terms.movement,
            branch: change.terms.branch,
            manager_id: change.terms.manager_id,
            prorate: prorates(change.terms.effective_date, cutoff),
            decision_note: change.decision_note,
            employment_type: change.terms.employment_type,
            position: change.terms.position,
            department: change.terms.department,
            contract_end: change.terms.contract_end,
            effective_date: change.terms.effective_date,
            reason: change.terms.reason,
            state,
            cancel_reason: change.cancel_reason,
            affects_salary: change.terms.affects_salary,
            document_id: change.terms.document_id,
            never_started: change.terms.never_started,
        }
    }
}

/// A change on the approvals page: whose it is, and where their approvals would go.
#[derive(Serialize)]
pub struct ApprovalView {
    employee_id: u64,
    /// Whether the reader asked for it, and so can't decide it.
    mine: bool,
    route: Option<Route>,
    change: EmploymentView,
}

impl ApprovalView {
    pub fn of(change: EmploymentChange, mine: bool, route: Option<Route>, cutoff: Option<u8>) -> Self {
        Self {
            employee_id: change.employee_id,
            mine,
            route,
            change: EmploymentView::new(change, cutoff),
        }
    }
}

/// A change as another system reads it back.
#[derive(Serialize)]
pub struct ApiEmploymentChangeView {
    id: u64,
    employee_id: u64,
    movement: Movement,
    employment_type: EmploymentType,
    position: Option<String>,
    department: Option<String>,
    branch_id: Option<u64>,
    manager_id: Option<u64>,
    contract_end: Option<Date>,
    effective_date: Date,
    reason: String,
    affects_salary: bool,
    document_id: Option<u64>,
    never_started: bool,
    status: Approval,
}

impl From<EmploymentChange> for ApiEmploymentChangeView {
    fn from(change: EmploymentChange) -> Self {
        Self {
            id: change.id,
            employee_id: change.employee_id,
            movement: change.terms.movement,
            employment_type: change.terms.employment_type,
            position: change.terms.position,
            department: change.terms.department,
            branch_id: change.terms.branch_id,
            manager_id: change.terms.manager_id,
            contract_end: change.terms.contract_end,
            effective_date: change.terms.effective_date,
            reason: change.terms.reason,
            affects_salary: change.terms.affects_salary,
            document_id: change.terms.document_id,
            never_started: change.terms.never_started,
            status: change.approval,
        }
    }
}

/// A reporting line waiting for the same kind of decision.
#[derive(Serialize)]
pub struct PendingLineView {
    id: u64,
    employee_id: u64,
    manager_id: Option<u64>,
    kind: LineKind,
    effective_from: Date,
    reason: String,
    mine: bool,
}

impl PendingLineView {
    pub fn of(line: ReportingLine, mine: bool) -> Self {
        Self {
            id: line.id,
            employee_id: line.employee_id,
            manager_id: line.manager_id,
            kind: line.kind,
            effective_from: line.effective_from,
            reason: line.reason,
            mine,
        }
    }
}

/// Whom an id stands for.
#[derive(Serialize)]
pub struct PersonName {
    id: u64,
    number: String,
    name: String,
}

impl From<Person> for PersonName {
    fn from(person: Person) -> Self {
        Self {
            id: person.id,
            number: person.number,
            name: person.name,
        }
    }
}

/// What the form of a change can be filled with.
#[derive(Serialize)]
pub struct EmploymentChoices {
    pub departments: Vec<String>,
    pub positions: Vec<String>,
    pub branches: Vec<BranchChoice>,
    /// Those still here, for the new manager.
    pub people: Vec<PersonName>,
}

#[derive(Serialize)]
pub struct StructureNames {
    pub departments: Vec<String>,
    pub positions: Vec<String>,
}

#[derive(Serialize)]
pub struct BranchChoice {
    pub id: u64,
    pub name: String,
}

/// How someone is employed now, and how that came about.
#[derive(Serialize)]
pub struct Employment {
    current: Option<EmploymentView>,
    history: Vec<EmploymentView>,
}

impl Employment {
    /// `cutoff` is payroll's, which says what splits a pay period.
    pub fn new(changes: Vec<EmploymentChange>, cutoff: Option<u8>) -> Self {
        let view = |change| EmploymentView::new(change, cutoff);

        Self {
            current: EmploymentChange::in_force(&changes).cloned().map(view),
            history: changes.into_iter().map(view).collect(),
        }
    }
}

/// Something of the company's that an employee was given, as the pages show it.
#[derive(Serialize)]
pub struct AssetView {
    id: u64,
    /// The inventory code; the person's own page does not look it up.
    code: Option<String>,
    kind: AssetKind,
    name: String,
    serial: Option<String>,
    condition: Option<String>,
    handed_over_on: Date,
    returned_on: Option<Date>,
    return_condition: Option<String>,
}

impl From<Asset> for AssetView {
    fn from(asset: Asset) -> Self {
        Self {
            id: asset.id,
            code: asset.handover.code,
            kind: asset.handover.kind,
            name: asset.handover.name,
            serial: asset.handover.serial,
            condition: asset.handover.condition,
            handed_over_on: asset.handover.handed_over_on,
            returned_on: asset.returned_on,
            return_condition: asset.return_condition,
        }
    }
}

/// A paper as the pages list it. Where the file is, and what is in it, stay on the server.
#[derive(Serialize)]
pub struct DocumentView {
    id: u64,
    kind: DocumentKind,
    name: String,
    size: u64,
    expires_on: Option<Date>,
}

impl From<Document> for DocumentView {
    fn from(document: Document) -> Self {
        Self {
            id: document.id,
            kind: document.details.kind,
            name: document.details.name,
            size: document.details.size,
            expires_on: document.details.expires_on,
        }
    }
}

/// Who a line of the report is about.
#[derive(Serialize)]
pub struct ReportedEmployee {
    employee_id: u64,
    employee_number: String,
    full_name: String,
}

impl From<Employee> for ReportedEmployee {
    fn from(employee: Employee) -> Self {
        Self {
            employee_id: employee.id,
            employee_number: employee.employee_number,
            full_name: employee.full_name,
        }
    }
}

#[derive(Serialize)]
pub struct EndingContractView {
    #[serde(flatten)]
    pub employee: ReportedEmployee,
    pub ends: Date,
    pub days_left: i64,
    pub manager: Option<String>,
    pub decision: Option<WaitingDecision>,
}

#[derive(Serialize)]
pub struct WaitingDecision {
    pub movement: Movement,
    /// Whether the second person has said yes, so that it only waits for its day.
    pub approved: bool,
    pub effective_date: Date,
}

#[derive(Serialize)]
pub struct MissingDocumentsView {
    #[serde(flatten)]
    pub employee: ReportedEmployee,
    pub missing: Vec<DocumentKind>,
}

#[derive(Serialize)]
pub struct UnreturnedAssetsView {
    #[serde(flatten)]
    pub employee: ReportedEmployee,
    pub assets: Vec<String>,
}

/// One entry of a record's history as the page shows it.
#[derive(Serialize)]
pub struct HistoryView {
    id: u64,
    changes: Vec<FieldChange>,
    reason: String,
    effective_date: Date,
    source: HistorySource,
    actor: Option<String>,
    created_at: Timestamp,
}

impl From<(HistoryEntry, Option<String>)> for HistoryView {
    fn from((entry, actor): (HistoryEntry, Option<String>)) -> Self {
        Self {
            id: entry.id,
            changes: entry.changes,
            reason: entry.reason,
            effective_date: entry.effective_date,
            source: entry.source,
            actor,
            created_at: entry.created_at,
        }
    }
}

/// One thing of the inventory as the page lists it.
#[derive(Serialize)]
pub struct InventoryView {
    id: u64,
    code: String,
    kind: AssetKind,
    name: String,
    serial: Option<String>,
    status: AssetStatus,
    holder: Option<HolderView>,
}

#[derive(Serialize)]
struct HolderView {
    id: u64,
    full_name: String,
}

impl From<(CompanyAsset, Option<Employee>)> for InventoryView {
    fn from((item, holder): (CompanyAsset, Option<Employee>)) -> Self {
        Self {
            id: item.id,
            code: item.code,
            kind: item.details.kind,
            name: item.details.name,
            serial: item.details.serial,
            status: item.status,
            holder: holder.map(|employee| HolderView {
                id: employee.id,
                full_name: employee.full_name,
            }),
        }
    }
}

/// One line of the access log.
#[derive(Serialize)]
pub struct AccessLogView {
    id: u64,
    action: String,
    subject: Option<String>,
    actor: Option<String>,
    meta: Value,
    created_at: Timestamp,
}

impl AccessLogView {
    pub fn new(entry: &AccessRecord, names: &HashMap<String, String>) -> Self {
        Self {
            id: entry.id,
            action: entry.action.clone(),
            subject: entry.subject.clone(),
            actor: entry.actor_sub.as_ref().and_then(|sub| names.get(sub).cloned()),
            meta: entry.meta.clone(),
            created_at: entry.created_at,
        }
    }
}

/// How one import went, as the import page lists it.
#[derive(Serialize)]
pub struct ImportRunView {
    id: u64,
    file_name: String,
    outcome: &'static str,
    created: u64,
    updated: u64,
    errors: Vec<RowError>,
    error_count: u64,
    actor: Option<String>,
    created_at: Timestamp,
}

impl ImportRunView {
    /// With at most this many of its problems.
    const SHOWN_ERRORS: usize = 100;

    pub fn new(run: ImportRun, names: &HashMap<String, String>) -> Self {
        Self {
            id: run.id,
            file_name: run.file_name,
            outcome: if run.error_count == 0 { "imported" } else { "rejected" },
            created: run.created,
            updated: run.updated,
            errors: run.errors.into_iter().take(Self::SHOWN_ERRORS).collect(),
            error_count: run.error_count,
            actor: names.get(&run.actor_sub).cloned(),
            created_at: run.created_at,
        }
    }
}

/// One difference being followed up.
#[derive(Serialize)]
pub struct IssueView {
    id: u64,
    source: Source,
    employee_number: String,
    field: String,
    hrms_value: Option<String>,
    source_value: Option<String>,
    owner_sub: Option<String>,
    owner: Option<String>,
    due_on: Date,
    overdue: bool,
}

impl IssueView {
    pub fn new(issue: Issue, owner: Option<String>, today: Date) -> Self {
        Self {
            id: issue.id,
            source: issue.source,
            employee_number: issue.employee_number,
            field: issue.field,
            hrms_value: issue.hrms_value,
            source_value: issue.source_value,
            owner_sub: issue.owner_sub,
            owner,
            due_on: issue.due_on,
            overdue: issue.due_on < today,
        }
    }
}

#[derive(Serialize)]
pub struct DuplicateView {
    pub field: &'static str,
    pub employees: Vec<ReportedEmployee>,
}

#[derive(Serialize)]
pub struct StaleDocumentView {
    #[serde(flatten)]
    pub employee: ReportedEmployee,
    pub kind: DocumentKind,
    pub name: String,
    pub expired_on: Option<Date>,
}

/// One request for the identity file.
#[derive(Serialize)]
pub struct IdentityRequestView {
    id: u64,
    purpose: String,
    format: String,
    status: Option<EmployeeStatus>,
    state: RequestState,
    requested_by: String,
    decided_by: Option<String>,
    created_at: Timestamp,
    expires_at: Option<Timestamp>,
    mine: bool,
}

impl IdentityRequestView {
    pub fn new(
        request: IdentityRequest,
        requested_by: String,
        decided_by: Option<String>,
        mine: bool,
        now: Timestamp,
    ) -> Self {
        Self {
            id: request.id,
            state: request.state(now),
            purpose: request.wanted.purpose,
            format: request.wanted.format,
            status: request.wanted.status,
            requested_by,
            decided_by,
            created_at: request.created_at,
            expires_at: request.expires_at,
            mine,
        }
    }
}

/// An employee as the API contract shows one. Identity and pay numbers are not part of it.
#[derive(Serialize)]
pub struct ApiEmployeeView {
    id: u64,
    employee_code: String,
    full_name: String,
    email: Option<String>,
    phone: Option<String>,
    birth_date: Option<Date>,
    gender: Option<String>,
    department: Option<String>,
    position: Option<String>,
    address: Option<String>,
    join_date: Option<Date>,
    status: &'static str,
    employment_status: Option<&'static str>,
    contract_end_date: Option<Date>,
    user_sub: Option<String>,
    created_at: Timestamp,
    updated_at: Timestamp,
}

impl ApiEmployeeView {
    pub fn new(employee: Employee, employed: Option<(EmploymentType, Option<Date>)>, user_sub: Option<String>) -> Self {
        Self {
            id: employee.id,
            employee_code: employee.employee_number,
            full_name: employee.full_name,
            email: employee.email,
            phone: employee.phone,
            birth_date: employee.birth_date,
            gender: employee.gender,
            department: employee.department,
            position: employee.position,
            address: employee.address,
            join_date: employee.hire_date,
            status: match employee.status {
                EmployeeStatus::Active => "ACTIVE",
                EmployeeStatus::Inactive => "INACTIVE",
                EmployeeStatus::Resigned => "RESIGNED",
                EmployeeStatus::Terminated => "TERMINATED",
                EmployeeStatus::Incoming => "INCOMING",
            },
            employment_status: employed.map(|(kind, _)| match kind {
                EmploymentType::Permanent => "PKWTT",
                EmploymentType::Contract => "PKWT",
                EmploymentType::Probation => "PROBATION",
                EmploymentType::Intern => "INTERN",
                EmploymentType::Freelance => "FREELANCE",
            }),
            contract_end_date: employed.and_then(|(_, end)| end),
            user_sub,
            created_at: employee.created_at,
            updated_at: employee.updated_at,
        }
    }
}

#[derive(Serialize)]
pub struct TemplateView {
    id: u64,
    name: String,
    kind: DocumentKind,
    body: String,
}

impl From<Template> for TemplateView {
    fn from(template: Template) -> Self {
        Self {
            id: template.id,
            name: template.details.name,
            kind: template.details.kind,
            body: template.details.body,
        }
    }
}

/// A letter as the pages show it. The provider's reference stays on the server.
#[derive(Serialize)]
pub struct SignatureView {
    id: u64,
    title: String,
    kind: DocumentKind,
    state: &'static str,
    letter: String,
    hr_name: Option<String>,
    hr_signed_at: Option<Timestamp>,
    signer_name: Option<String>,
    signed_at: Option<Timestamp>,
    declined_at: Option<Timestamp>,
    decline_reason: Option<String>,
    document_id: Option<u64>,
    created_at: Timestamp,
}

impl From<SignatureRequest> for SignatureView {
    fn from(request: SignatureRequest) -> Self {
        Self {
            id: request.id,
            title: request.title,
            kind: request.kind,
            state: request.state.as_str(),
            letter: request.letter,
            hr_name: request.hr_name,
            hr_signed_at: request.hr_signed_at,
            signer_name: request.signer_name,
            signed_at: request.signed_at,
            declined_at: request.declined_at,
            decline_reason: request.decline_reason,
            document_id: request.document_id,
            created_at: request.created_at,
        }
    }
}

/// A letter to follow up, in the list of where things stand unsettled.
#[derive(Serialize)]
pub struct UnsignedView {
    pub employee: ReportedEmployee,
    pub title: String,
    pub state: &'static str,
    pub reason: Option<String>,
    pub sent_at: Option<Timestamp>,
}

#[derive(Serialize)]
pub struct OffboardingView {
    pub key: OffboardingItem,
    pub manual: bool,
    pub done: bool,
    pub remaining: Option<usize>,
    pub ticked_by: Option<String>,
    pub ticked_at: Option<String>,
}

impl From<OffboardingLine> for OffboardingView {
    fn from(line: OffboardingLine) -> Self {
        Self {
            key: line.item,
            manual: line.manual,
            done: line.done,
            remaining: line.remaining,
            ticked_by: line.tick.as_ref().map(|tick| tick.by.clone()),
            ticked_at: line.tick.map(|tick| tick.at.to_string()),
        }
    }
}

/// One field of a change, with what the record says now where that is shown.
#[derive(Serialize)]
pub struct ChangeValue {
    field: &'static str,
    value: String,
    current: Option<String>,
}

fn evidence_link(request: &ProfileRequest) -> Option<String> {
    request
        .evidence
        .as_ref()
        .map(|_| format!("/profile-changes/{}/evidence", request.id))
}

/// A request as the person who made it reads it back: the numbers masked.
#[derive(Serialize)]
pub struct OwnChangeView {
    id: u64,
    fields: Vec<&'static str>,
    values: Vec<ChangeValue>,
    status: ProfileRequestState,
    note: Option<String>,
    created_at: Timestamp,
    decided_at: Option<Timestamp>,
}

impl From<ProfileRequest> for OwnChangeView {
    fn from(request: ProfileRequest) -> Self {
        let values = request
            .change
            .masked()
            .values()
            .into_iter()
            .map(|(field, value)| ChangeValue {
                field,
                value,
                current: None,
            })
            .collect();

        Self {
            id: request.id,
            fields: request.change.fields(),
            values,
            status: request.state,
            note: request.note,
            created_at: request.created_at,
            decided_at: request.decided_at,
        }
    }
}

/// A waiting request in the list: who, and which fields. Nothing of what is in them.
#[derive(Serialize)]
pub struct WaitingChangeView {
    id: u64,
    employee: String,
    employee_number: String,
    fields: Vec<&'static str>,
    has_evidence: bool,
    created_at: Timestamp,
}

impl From<(ProfileRequest, Employee)> for WaitingChangeView {
    fn from((request, employee): (ProfileRequest, Employee)) -> Self {
        Self {
            id: request.id,
            employee: employee.full_name,
            employee_number: employee.employee_number,
            fields: request.change.fields(),
            has_evidence: request.evidence.is_some(),
            created_at: request.created_at,
        }
    }
}

/// One request in full, next to what the record says.
#[derive(Serialize)]
pub struct ChangeReviewView {
    id: u64,
    employee: String,
    employee_number: String,
    values: Vec<ChangeValue>,
    status: ProfileRequestState,
    note: Option<String>,
    created_at: Timestamp,
    evidence_url: Option<String>,
    own: bool,
}

impl ChangeReviewView {
    pub fn new(review: Review, viewer_sub: &str, viewer: u64) -> Self {
        let Review {
            request,
            employee,
            held,
        } = review;
        let current = |field: &str| match field {
            "full_name" => Some(employee.full_name.clone()),
            "birth_date" => employee.birth_date.map(|day| day.to_string()),
            "gender" => employee.gender.clone(),
            "nik" => held.nik.clone(),
            "npwp" => held.npwp.clone(),
            "bpjs_health" => held.bpjs_health.clone(),
            "bpjs_employment" => held.bpjs_employment.clone(),
            "ptkp_status" => held.ptkp_status.clone(),
            "bank_name" => held.bank_name.clone(),
            "bank_account" => held.bank_account.clone(),
            "bank_holder" => held.bank_holder.clone(),
            _ => None,
        };
        let values = request
            .change
            .values()
            .into_iter()
            .map(|(field, value)| ChangeValue {
                field,
                value,
                current: current(field),
            })
            .collect();

        Self {
            id: request.id,
            evidence_url: evidence_link(&request),
            own: request.requested_by_sub == viewer_sub || employee.user_id == Some(viewer),
            employee: employee.full_name,
            employee_number: employee.employee_number,
            values,
            status: request.state,
            note: request.note,
            created_at: request.created_at,
        }
    }
}
