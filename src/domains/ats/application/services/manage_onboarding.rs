//! What has to be ready for a new employee: the templates, the tasks made from them, who does each
//! and by when, and the first day they lead up to.

use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::str;
use laravel::time::civil::Date;
use serde_json::json;

use super::manage_candidates::digest;
use crate::domains::ats::application::commands::{Templating, Upload};
use crate::domains::ats::application::ports::{Journal, Ports, Staff, Team, Vault};
use crate::domains::ats::domain::repositories::OnboardingRepository;
use crate::domains::ats::domain::{
    AuditAction, AuditEntry, Completion, Conversion, FileType, NewTask, ONBOARDING_TASK_DONE, OnboardingRefusal,
    Readiness, Requisition, Task, TaskEvidence, TaskGroup, TaskKind, TaskNotice, TaskStatus, Template, TemplateItem,
    default_template, download_name, due_date, due_notice, file_type, may_complete, may_work, readiness,
    validate_template,
};
use crate::domains::employees::{Employee, Invitation, may_invite};
use crate::domains::organization::{People as _, Person, Ports as _, manage_structure, same_name};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

/// The largest evidence file that is kept.
pub const MAX_EVIDENCE_BYTES: usize = 5 * 1024 * 1024;
const MAX_NOTE: usize = 500;
const LINK: &str = "/ats/onboarding-tasks";

/// Everything said of one task is under this key.
fn task_key(id: u64) -> String {
    format!("onboarding-task:{id}")
}

type Done<T> = laravel::Result<Result<T, OnboardingRefusal>>;

/// What a conversion leaves to be done.
pub struct Start<'a> {
    pub conversion: &'a Conversion,
    pub employee: &'a Employee,
    pub requisition: &'a Requisition,
    /// Pay payroll was not told, which becomes a task.
    pub unrecorded_pay: Option<i64>,
    /// The record is of someone who had left, and HR has to set it to work again.
    pub returning: bool,
}

/// The template of the department the new employee joins, else the company's saved one, else the
/// built-in one.
async fn template_for(
    ports: &impl Ports,
    scope: TenantScope,
    department: Option<&str>,
    requisition_department: Option<u64>,
) -> laravel::Result<Template> {
    let departments = manage_structure::departments(ports.organization(), scope).await?;
    let id = department
        .and_then(|name| departments.iter().find(|one| same_name(&one.name, name)))
        .map(|one| one.id)
        .or(requisition_department);
    let mut saved = ports.onboarding().templates(scope).await?;
    let chosen = id
        .and_then(|id| saved.iter().position(|one| one.department_id == Some(id)))
        .or_else(|| saved.iter().position(|one| one.department_id.is_none()));

    Ok(chosen.map_or_else(default_template, |at| saved.swap_remove(at)))
}

/// Those who work here now, by employee id.
async fn working(ports: &impl Ports, scope: TenantScope) -> laravel::Result<HashMap<u64, Person>> {
    Ok(ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .filter(Person::here)
        .map(|person| (person.id, person))
        .collect())
}

/// Those of them who may be given the technical, facility or HR work.
async fn workers(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<HashSet<u64>> {
    let scope = TenantScope::of(tenant);
    let accounts = ports.team().workers(tenant).await?;

    Ok(working(ports, scope)
        .await?
        .into_values()
        .filter(|person| person.user_id.is_some_and(|id| accounts.contains(&id)))
        .map(|person| person.id)
        .collect())
}

/// Tells each owner of these tasks, once per new employee.
async fn tell_owners(
    ports: &impl Ports,
    tenant: &Tenant,
    conversion_id: u64,
    name: &str,
    owners: HashSet<u64>,
) -> laravel::Result<()> {
    let people = ports.organization().people().all(TenantScope::of(tenant)).await?;
    for person in people.iter().filter(|person| owners.contains(&person.id)) {
        let Some(account) = person.user_id else {
            continue;
        };
        let key = format!("onboarding:{conversion_id}:{}", person.id);
        let title = format!("Tugas onboarding untuk {name}");
        ports.team().notify(tenant, account, &key, &title, Some(LINK)).await?;
    }

    Ok(())
}

/// Writes the tasks of a new employee. Call it in the transaction that converts them.
pub(super) async fn start(ports: &impl Ports, tenant: &Tenant, user: &User, start: Start<'_>) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let Start {
        conversion,
        employee,
        requisition,
        unrecorded_pay,
        returning,
    } = start;
    let department = employee.department.as_deref();
    let template = template_for(ports, scope, department, requisition.details.department_id).await?;
    let here = working(ports, scope).await?;
    let workers = workers(ports, tenant).await?;
    let converter = ports.staff().of_account(scope, user.id).await?.map(|own| own.id);
    let head = match department {
        Some(name) => manage_structure::head_of(ports.organization(), scope, name).await?,
        None => None,
    };
    let manager = head
        .into_iter()
        .chain([requisition.requested_by_employee_id])
        .find(|id| here.contains_key(id) && *id != employee.id);

    let owner = |item: &TemplateItem| match item.group {
        TaskGroup::Employee => Some(employee.id),
        TaskGroup::Manager => manager,
        TaskGroup::Hr => item
            .owner_employee_id
            .into_iter()
            .chain(converter)
            .find(|id| workers.contains(id)),
        TaskGroup::It | TaskGroup::Ga => item.owner_employee_id.filter(|id| workers.contains(id)),
    };
    let task = |place: u32, item: &TemplateItem| NewTask {
        conversion_id: conversion.id,
        employee_id: employee.id,
        position: place,
        title: item.title.clone(),
        group: item.group,
        kind: item.kind,
        due_on: due_date(conversion.start_date, item.due_days),
        owner_employee_id: owner(item),
        requires_evidence: item.requires_evidence,
        depends_on: item.depends_on.clone(),
        amount: None,
    };
    let mut tasks: Vec<NewTask> = (1..)
        .zip(&template.items)
        .map(|(place, item)| task(place, item))
        .collect();

    let extra = |title: &str, kind| TemplateItem {
        title: title.to_owned(),
        group: TaskGroup::Hr,
        kind,
        due_days: 0,
        owner_employee_id: None,
        requires_evidence: false,
        depends_on: Vec::new(),
    };
    let next = |tasks: &[NewTask]| u32::try_from(tasks.len()).unwrap_or(u32::MAX).saturating_add(1);
    if returning {
        let item = extra("Aktifkan kembali data karyawan lama", TaskKind::Profile);
        tasks.push(task(next(&tasks), &item));
    }
    if let Some(pay) = unrecorded_pay {
        let item = extra("Masukkan gaji karyawan baru ke payroll", TaskKind::Salary);
        tasks.push(NewTask {
            amount: Some(pay),
            ..task(next(&tasks), &item)
        });
    }

    let owners = tasks.iter().filter_map(|one| one.owner_employee_id).collect();
    ports.onboarding().add_tasks(scope, tasks).await?;

    tell_owners(ports, tenant, conversion.id, &employee.full_name, owners).await
}

/// Tells whoever was just given a task, under a key of its own: they may have been told of this
/// employee, or even of this task, before.
async fn tell_given(ports: &impl Ports, tenant: &Tenant, task: &Task, name: &str, owner: u64) -> laravel::Result<()> {
    let people = ports.organization().people().all(TenantScope::of(tenant)).await?;
    let Some(account) = people.iter().find(|one| one.id == owner).and_then(|one| one.user_id) else {
        return Ok(());
    };
    let key = format!("{}:assigned:{}", task_key(task.id), str::uuid());
    let title = format!("Tugas onboarding untuk {name}: {}", task.title);

    ports.team().notify(tenant, account, &key, &title, Some(LINK)).await
}

/// The saved templates, and the built-in one while the company has no usual one of its own.
pub async fn templates(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Template>> {
    let mut templates = ports.onboarding().templates(scope).await?;
    if templates.iter().all(|one| one.department_id.is_some()) {
        templates.insert(0, default_template());
    }

    Ok(templates)
}

/// Who may be named in a template or given a task of these groups.
pub async fn assignable(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<Vec<Person>> {
    let ids = workers(ports, tenant).await?;
    let mut people: Vec<Person> = working(ports, TenantScope::of(tenant))
        .await?
        .into_values()
        .filter(|person| ids.contains(&person.id))
        .collect();
    people.sort_by(|one, two| one.name.cmp(&two.name));

    Ok(people)
}

pub async fn save_template(ports: &impl Ports, tenant: &Tenant, user: &User, asked: Templating) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let name = asked.name.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Err(refusal) = validate_template(&name, &asked.items) {
        return Ok(Err(refusal));
    }
    if let Some(department) = asked.department_id
        && !manage_structure::departments(ports.organization(), scope)
            .await?
            .iter()
            .any(|one| one.id == department)
    {
        return Ok(Err(OnboardingRefusal::BadDepartment));
    }
    let workers = workers(ports, tenant).await?;
    let mut items = asked.items;
    for item in &mut items {
        // A manager and the new employee are found when the tasks are made.
        if matches!(item.group, TaskGroup::Manager | TaskGroup::Employee) {
            item.owner_employee_id = None;
        }
        if item.owner_employee_id.is_some_and(|id| !workers.contains(&id)) {
            return Ok(Err(OnboardingRefusal::BadOwner));
        }
        item.title = item.title.trim().to_owned();
    }

    let saved = db::transaction(async |_| {
        // One template for each department, and one usual one.
        let taken = ports
            .onboarding()
            .templates(scope)
            .await?
            .into_iter()
            .find(|one| one.department_id == asked.department_id && one.id != asked.id);
        let template = Template {
            // Saving for a department that has one rewrites it.
            id: asked.id.or(taken.as_ref().and_then(|one| one.id)),
            department_id: asked.department_id,
            name: name.clone(),
            items: items.clone(),
        };
        if asked.id.is_some() && taken.is_some() {
            return Ok(Err(OnboardingRefusal::BadDepartment));
        }
        let Some(id) = ports.onboarding().save_template(scope, &template).await? else {
            return Ok(Err(OnboardingRefusal::Unknown));
        };
        let entry = AuditEntry {
            action: AuditAction::OnboardingTemplateSaved,
            subject: format!("onboarding_template:{id}"),
            meta: json!({ "template_id": id, "department_id": template.department_id, "tasks": template.items.len() }),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;

        Ok(Ok(()))
    })
    .await;

    match saved {
        // Another saved one for the department in the meantime.
        Err(error) if db::is_unique_violation(&error) => Ok(Err(OnboardingRefusal::BadDepartment)),
        other => other,
    }
}

pub async fn remove_template(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        if !ports.onboarding().remove_template(scope, id).await? {
            return Ok(Err(OnboardingRefusal::Unknown));
        }
        let entry = AuditEntry {
            action: AuditAction::OnboardingTemplateRemoved,
            subject: format!("onboarding_template:{id}"),
            meta: json!({ "template_id": id }),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;

        Ok(Ok(()))
    })
    .await
}

/// How far one new employee's first day is.
pub struct Ready {
    pub conversion: Conversion,
    pub employee: Employee,
    pub email: Readiness,
    pub laptop: Readiness,
    pub access_card: Readiness,
    pub documents: Readiness,
    pub orientation: Readiness,
    pub done: usize,
    pub total: usize,
    pub late: usize,
}

/// The new employees, the latest first day first, those who have since left included.
pub async fn board(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Ready>> {
    let today = tenancy::today();
    let conversions = ports.onboarding().conversions(scope).await?;
    let ids: Vec<u64> = conversions.iter().map(|one| one.id).collect();
    let tasks = ports.onboarding().tasks_of(scope, &ids).await?;
    let mut employees: HashMap<u64, Employee> = ports
        .staff()
        .everyone(scope)
        .await?
        .into_iter()
        .map(|one| (one.id, one))
        .collect();

    Ok(conversions
        .into_iter()
        .filter_map(|conversion| {
            let employee = employees.remove(&conversion.employee_id)?;
            let theirs: Vec<Task> = tasks
                .iter()
                .filter(|task| task.conversion_id == conversion.id)
                .cloned()
                .collect();
            let of = |kind| readiness(&theirs, kind, today);

            Some(Ready {
                email: of(TaskKind::Email),
                laptop: of(TaskKind::Laptop),
                access_card: of(TaskKind::AccessCard),
                documents: of(TaskKind::Documents),
                orientation: of(TaskKind::Orientation),
                done: theirs.iter().filter(|task| task.status == TaskStatus::Done).count(),
                late: theirs
                    .iter()
                    .filter(|task| task.status != TaskStatus::Done && task.due_on < today)
                    .count(),
                total: theirs.len(),
                conversion,
                employee,
            })
        })
        .collect())
}

/// Whoever looks at tasks: what recruitment's keeper may, or one employee's own.
pub struct Worker {
    /// Their record here, one not yet started included.
    pub employee_id: Option<u64>,
    /// Holds the right to do onboarding work.
    pub holds_work: bool,
    /// Keeps recruitment: sees and finishes every task.
    pub manages: bool,
}

impl Worker {
    fn sees(&self, task: &Task) -> bool {
        self.manages || self.employee_id.is_some_and(|id| may_work(task, id, self.holds_work))
    }
}

/// A task with what the person looking needs to know of it.
pub struct Listed {
    pub task: Task,
    /// The new employee's name.
    pub employee: String,
    pub start_date: Date,
    /// The titles of what it still waits for.
    pub waiting: Vec<String>,
}

async fn listed(ports: &impl Ports, scope: TenantScope, tasks: Vec<Task>) -> laravel::Result<Vec<Listed>> {
    let conversions: HashMap<u64, Conversion> = ports
        .onboarding()
        .conversions(scope)
        .await?
        .into_iter()
        .map(|one| (one.id, one))
        .collect();
    let mut ids: Vec<u64> = tasks.iter().map(|task| task.conversion_id).collect();
    ids.sort_unstable();
    ids.dedup();
    let all = ports.onboarding().tasks_of(scope, &ids).await?;
    let names: HashMap<u64, String> = ports
        .staff()
        .everyone(scope)
        .await?
        .into_iter()
        .map(|one| (one.id, one.full_name))
        .collect();

    Ok(tasks
        .into_iter()
        .filter_map(|task| {
            let conversion = conversions.get(&task.conversion_id)?;
            let waiting = task
                .depends_on
                .iter()
                .filter_map(|id| all.iter().find(|one| one.id == *id && one.status != TaskStatus::Done))
                .map(|one| one.title.clone())
                .collect();

            Some(Listed {
                employee: names.get(&task.employee_id)?.clone(),
                start_date: conversion.start_date,
                waiting,
                task,
            })
        })
        .collect())
}

/// The tasks that are this person's to do, the one due first first.
pub async fn mine(ports: &impl Ports, scope: TenantScope, worker: &Worker) -> laravel::Result<Vec<Listed>> {
    let Some(id) = worker.employee_id else {
        return Ok(Vec::new());
    };
    let mut tasks = ports.onboarding().tasks_for(scope, id).await?;
    // There is nothing left to prepare for someone who has left.
    let gone: HashSet<u64> = ports
        .staff()
        .everyone(scope)
        .await?
        .into_iter()
        .filter(|one| one.status.has_left())
        .map(|one| one.id)
        .collect();
    tasks.retain(|task| may_work(task, id, worker.holds_work) && !gone.contains(&task.employee_id));

    listed(ports, scope, tasks).await
}

/// One new employee's onboarding.
pub struct Onboarding {
    pub conversion: Conversion,
    pub employee: Employee,
    pub tasks: Vec<Listed>,
    pub access_state: &'static str,
}

pub async fn of_conversion(ports: &impl Ports, scope: TenantScope, id: u64) -> laravel::Result<Option<Onboarding>> {
    let Some(conversion) = ports.onboarding().conversion(scope, id).await? else {
        return Ok(None);
    };
    let Some(employee) = ports
        .staff()
        .everyone(scope)
        .await?
        .into_iter()
        .find(|one| one.id == conversion.employee_id)
    else {
        return Ok(None);
    };
    let tasks = ports.onboarding().tasks_of(scope, &[id]).await?;

    Ok(Some(Onboarding {
        access_state: ports.staff().access_state(scope, &employee).await?,
        tasks: listed(ports, scope, tasks).await?,
        conversion,
        employee,
    }))
}

async fn within_reach(ports: &impl Ports, scope: TenantScope, worker: &Worker, id: u64) -> Done<Task> {
    Ok(ports
        .onboarding()
        .task(scope, id)
        .await?
        .filter(|task| worker.sees(task))
        .ok_or(OnboardingRefusal::Unknown))
}

/// Gives an open task to someone else, or to nobody. Only recruitment's keeper does.
pub async fn assign(ports: &impl Ports, tenant: &Tenant, user: &User, id: u64, owner: Option<u64>) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let Some(task) = ports.onboarding().task(scope, id).await? else {
        return Ok(Err(OnboardingRefusal::Unknown));
    };
    // The new employee's own work is theirs.
    if task.group == TaskGroup::Employee || task.status == TaskStatus::Done {
        return Ok(Err(OnboardingRefusal::BadOwner));
    }
    if let Some(owner) = owner {
        let allowed = match task.group {
            TaskGroup::Manager => working(ports, scope).await?.contains_key(&owner),
            _ => workers(ports, tenant).await?.contains(&owner),
        };
        if !allowed || owner == task.employee_id {
            return Ok(Err(OnboardingRefusal::BadOwner));
        }
    }
    if task.owner_employee_id == owner {
        return Ok(Ok(()));
    }
    let name = ports
        .staff()
        .everyone(scope)
        .await?
        .into_iter()
        .find(|one| one.id == task.employee_id)
        .map(|one| one.full_name)
        .unwrap_or_default();

    db::transaction(async |_| {
        if !ports.onboarding().assign(scope, id, owner).await? {
            return Ok(Err(OnboardingRefusal::BadOwner));
        }
        // What was said to the one before no longer waits for them.
        ports.team().settle_under(tenant, &task_key(id)).await?;
        let entry = AuditEntry {
            action: AuditAction::OnboardingTaskAssigned,
            subject: format!("onboarding_task:{id}"),
            meta: json!({ "task_id": id, "from": task.owner_employee_id, "to": owner }),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;
        if let Some(owner) = owner {
            tell_given(ports, tenant, &task, &name, owner).await?;
        }

        Ok(Ok(()))
    })
    .await
}

/// What is handed in with a finished task.
pub struct Finishing {
    pub note: Option<String>,
    pub evidence: Option<Upload>,
}

fn evidence_type(upload: &Upload) -> Result<FileType, OnboardingRefusal> {
    if upload.contents.len() > MAX_EVIDENCE_BYTES {
        return Err(OnboardingRefusal::FileTooLarge);
    }
    match file_type(&upload.contents) {
        Some(kind @ (FileType::Pdf | FileType::Png | FileType::Jpeg)) => Ok(kind),
        _ => Err(OnboardingRefusal::BadFile),
    }
}

/// Marks a task done, once: sending it again changes nothing.
pub async fn complete(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    worker: &Worker,
    id: u64,
    finishing: Finishing,
) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let task = match within_reach(ports, scope, worker, id).await? {
        Ok(task) => task,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if task.status == TaskStatus::Done {
        return Ok(Ok(()));
    }
    let note = finishing
        .note
        .map(|note| note.trim().to_owned())
        .filter(|note| !note.is_empty());
    if note.as_ref().is_some_and(|note| note.chars().count() > MAX_NOTE) {
        return Ok(Err(OnboardingRefusal::LongNote));
    }
    let kind = match finishing.evidence.as_ref().map(evidence_type).transpose() {
        Ok(kind) => kind,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let all = ports.onboarding().tasks_of(scope, &[task.conversion_id]).await?;
    if let Err(refusal) = may_complete(&task, &all, finishing.evidence.is_some()) {
        return Ok(Err(refusal));
    }
    let evidence = match (finishing.evidence, kind) {
        (Some(upload), Some(kind)) => Some(TaskEvidence {
            path: ports.vault().put(tenant, &upload.contents).await?,
            name: download_name(&upload.name, kind, "bukti"),
            mime: kind.mime().to_owned(),
            sha256: digest(&upload.contents),
        }),
        _ => None,
    };
    let path = evidence.as_ref().map(|file| file.path.clone());

    let done = db::transaction(async |_| {
        let completion = Completion {
            note,
            evidence,
            done_by_sub: user.sub.clone(),
            done_at: laravel::now().timestamp(),
        };
        if !ports.onboarding().complete(scope, id, completion).await? {
            return Ok(false);
        }
        let subject = format!("onboarding_task:{id}");
        let meta = json!({
            "task_id": id,
            "conversion_id": task.conversion_id,
            "employee_id": task.employee_id,
            "kind": task.kind,
        });
        let entry = AuditEntry {
            action: AuditAction::OnboardingTaskCompleted,
            subject: subject.clone(),
            meta: meta.clone(),
        };
        ports.journal().audit(tenant, Some(user), entry).await?;
        ports
            .journal()
            .publish(tenant, Some(user), ONBOARDING_TASK_DONE, &subject, meta)
            .await?;
        ports.team().settle_under(tenant, &task_key(id)).await?;

        Ok::<_, laravel::Error>(true)
    })
    .await;

    // Nothing points at the file when the row was not written.
    if !matches!(done, Ok(true))
        && let Some(path) = path
    {
        ports.vault().remove(&path).await?;
    }
    done?;

    Ok(Ok(()))
}

/// The evidence of a task, noted in the trail each time it is read.
pub async fn evidence(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    worker: &Worker,
    id: u64,
) -> Done<(TaskEvidence, Vec<u8>)> {
    let scope = TenantScope::of(tenant);
    let task = match within_reach(ports, scope, worker, id).await? {
        Ok(task) => task,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let Some(file) = task.evidence else {
        return Ok(Err(OnboardingRefusal::Unknown));
    };
    let contents = ports.vault().get(&file.path).await?;
    let entry = AuditEntry {
        action: AuditAction::OnboardingEvidenceViewed,
        // Named by whose file it is, which is how the access log reads it.
        subject: format!("employee:{}", task.employee_id),
        meta: json!({ "task_id": id, "employee_id": task.employee_id }),
    };
    ports.journal().audit(tenant, Some(user), entry).await?;

    Ok(Ok((file, contents)))
}

/// Sets a waiting new employee to work before the clock does. `false` when there was nothing to do.
pub async fn activate(ports: &impl Ports, tenant: &Tenant, user: &User, conversion_id: u64) -> Done<bool> {
    let Some(conversion) = ports
        .onboarding()
        .conversion(TenantScope::of(tenant), conversion_id)
        .await?
    else {
        return Ok(Err(OnboardingRefusal::Unknown));
    };

    Ok(Ok(ports.staff().start(tenant, user, conversion.employee_id).await?))
}

/// Why nobody was asked to sign in.
pub enum InviteRefusal {
    Unknown,
    /// Not before the week of their first day, and not once they have left.
    NotYet,
}

/// Asks the platform to let the new employee in.
pub async fn invite(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    token: Option<String>,
    conversion_id: u64,
) -> laravel::Result<Result<Invitation, InviteRefusal>> {
    let scope = TenantScope::of(tenant);
    let Some(found) = of_conversion(ports, scope, conversion_id).await? else {
        return Ok(Err(InviteRefusal::Unknown));
    };
    let employee = found.employee;
    if !may_invite(employee.status, employee.hire_date, tenancy::today()) {
        return Ok(Err(InviteRefusal::NotYet));
    }

    Ok(Ok(ports.staff().invite(tenant, user, token, employee).await?))
}

/// Reminds the owners of what is due by tomorrow, and brings up what is late with whoever keeps
/// recruitment. Each is said once. Returns how many reminders and how many escalations.
pub async fn chase_due(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<(u64, u64)> {
    let scope = TenantScope::of(tenant);
    let today = tenancy::today();
    let open = ports.onboarding().open_tasks(scope).await?;
    if open.is_empty() {
        return Ok((0, 0));
    }
    let employees: HashMap<u64, Employee> = ports
        .staff()
        .everyone(scope)
        .await?
        .into_iter()
        .map(|one| (one.id, one))
        .collect();
    let here = ports.organization().people().all(scope).await?;
    let account = |id: u64| {
        here.iter()
            .find(|person| person.id == id && !person.has_left)
            .and_then(|person| person.user_id)
    };
    let keepers = ports.team().keepers(tenant).await?;
    let (mut reminded, mut escalated) = (0, 0);
    for task in open {
        let Some(notice) = due_notice(&task, today) else {
            continue;
        };
        // Nothing is chased for someone who is gone.
        let Some(employee) = employees.get(&task.employee_id).filter(|one| !one.status.has_left()) else {
            continue;
        };
        let owner = task.owner_employee_id.and_then(account);
        // The day is part of the key: a task given to someone else is chased again.
        let key = task_key(task.id);
        let due = task.due_on.strftime("%d-%m-%Y");
        db::transaction(async |_| {
            match notice {
                TaskNotice::Remind => {
                    let title = format!("{} untuk {} jatuh tempo {due}", task.title, employee.full_name);
                    if let Some(owner) = owner {
                        let soon = format!("{key}:due:{today}");
                        ports.team().notify(tenant, owner, &soon, &title, Some(LINK)).await?;
                    }
                }
                TaskNotice::Escalate => {
                    let title = format!("Terlambat: {} untuk {} (tenggat {due})", task.title, employee.full_name);
                    let late = format!("{key}:late:{today}");
                    if let Some(owner) = owner {
                        ports.team().notify(tenant, owner, &late, &title, Some(LINK)).await?;
                    }
                    let link = format!("/ats/onboarding/{}", task.conversion_id);
                    for sub in &keepers {
                        ports.team().tell(tenant, sub, &late, &title, Some(&link)).await?;
                    }
                    let entry = AuditEntry {
                        action: AuditAction::OnboardingTaskEscalated,
                        subject: format!("onboarding_task:{}", task.id),
                        meta: json!({ "task_id": task.id, "due_on": task.due_on.to_string() }),
                    };
                    ports.journal().audit(tenant, None, entry).await?;
                }
            }
            ports.onboarding().noticed(scope, task.id, notice, today).await
        })
        .await?;
        match notice {
            TaskNotice::Remind => reminded += 1,
            TaskNotice::Escalate => escalated += 1,
        }
    }

    Ok((reminded, escalated))
}
