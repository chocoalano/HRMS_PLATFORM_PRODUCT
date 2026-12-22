//! Takes a request through its turns. The domain that owns what was asked calls `submit`, `decide`
//! and `cancel` inside its own transaction, and applies the outcome to its own rows.

use std::collections::{HashMap, HashSet};

use laravel::time::Timestamp;
use serde_json::json;

use crate::domains::approvals::application::commands::{Reply, RuleChange, Submission};
use crate::domains::approvals::application::ports::{Bell, Journal, Ports};
use crate::domains::approvals::domain::repositories::ApprovalRepository;
use crate::domains::approvals::domain::{
    Actor, ApprovalRefusal, AuditAction, AuditEntry, Check, OnOverdue, Pool, Request, Rule, State, Step, Subject, due,
    half_gone, may_decide, plan, with_extra_turns,
};
use crate::domains::organization::{
    People as _, Person, Ports as _, manage_delegations, manage_reporting, manage_structure,
};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::branch_access;
use crate::shared::tenancy::{Tenant, TenantScope};

pub type Answered = laravel::Result<Result<Request, ApprovalRefusal>>;

/// What the system signs an approval with, where a deadline gave it.
pub const SYSTEM: &str = "system";
const LAPSED: &str = "Disetujui otomatis karena melewati batas waktu.";

/// How a kind of request is answered: one turn without a limit, unless the tenant says otherwise.
pub async fn rule(ports: &impl Ports, scope: TenantScope, subject: Subject) -> laravel::Result<Rule> {
    let rules = ports.requests().rules(scope).await?;
    let subject = subject.ruled_by();

    Ok(rules
        .into_iter()
        .find(|(one, _)| *one == subject)
        .map_or_else(Rule::default, |(_, rule)| rule))
}

pub async fn save_rule(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    subject: Subject,
    change: RuleChange,
) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let RuleChange {
        levels,
        extra,
        hours,
        on_overdue,
    } = change;

    laravel::db::transaction(async |_| {
        let version = ports
            .requests()
            .save_rule(scope, subject, levels, extra, hours, on_overdue)
            .await?;
        let entry = AuditEntry {
            action: AuditAction::RuleSaved,
            subject: format!("approval_rule:{}", subject.as_str()),
            meta: json!({
                "levels": levels,
                "department_head": extra.department_head,
                "hr": extra.hr,
                "finance": extra.finance,
                "hours": hours,
                "on_overdue": on_overdue,
                "version": version,
            }),
        };

        ports.journal().audit(tenant, Some(actor), entry).await
    })
    .await
}

/// Fixes who will be asked and how long they have, from what holds today, and tells the first.
pub async fn submit(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    submission: Submission,
) -> laravel::Result<Request> {
    let scope = TenantScope::of(tenant);
    let now = laravel::now();
    let route =
        manage_reporting::route_for(ports.organization(), scope, submission.employee_id, tenancy::today()).await?;
    let people = people(ports, scope).await?;
    // Whoever sends it may not answer it. Where that is not who it is about, their turn would wait
    // for ever, so it is HR's.
    let sender = (submission.subject == Subject::Offer).then_some(actor.id);
    let with_account: HashSet<u64> = people
        .iter()
        .filter(|person| person.user_id.is_some() && person.here())
        .filter(|person| sender.is_none() || person.user_id != sender)
        .map(|person| person.id)
        .collect();
    let rule = rule(ports, scope, submission.subject).await?;
    let head = match people.iter().find(|person| person.id == submission.employee_id) {
        Some(Person {
            department: Some(department),
            ..
        }) if rule.extra.department_head => manage_structure::head_of(ports.organization(), scope, department).await?,
        _ => None,
    };
    // Someone who left heads nothing.
    let head = head.filter(|head| people.iter().any(|person| person.id == *head && person.here()));
    let turns = with_extra_turns(
        plan(&route, &with_account, rule.levels),
        rule.extra,
        head,
        submission.employee_id,
        &with_account,
    );
    let first_due = due(now.timestamp(), rule.terms.hours)?;
    let request = ports
        .requests()
        .add(scope, &submission, &turns, rule.terms, first_due)
        .await?;
    let entry = AuditEntry {
        action: AuditAction::Submitted,
        subject: format!("approval:{}", request.id),
        meta: json!({
            "subject": request.subject.as_str(),
            "subject_id": request.subject_id,
            "employee_id": request.employee_id,
            "rule_version": rule.terms.version,
            "turns": turns
                .iter()
                .map(|turn| json!({ "approver_id": turn.approver_id, "pool": turn.pool }))
                .collect::<Vec<_>>(),
        }),
    };
    ports.journal().audit(tenant, Some(actor), entry).await?;
    ask_next(ports, tenant, &request, &people, Some(actor.id)).await?;

    Ok(request)
}

/// Answers the turn that is being waited on. The request returned says whether it is now settled.
pub async fn decide(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    actor: &Actor,
    id: u64,
    reply: Reply<'_>,
) -> Answered {
    let Reply {
        level: turn,
        approved,
        note,
    } = reply;
    let scope = TenantScope::of(tenant);
    let note = note.map(str::trim).filter(|note| !note.is_empty());
    let Some(found) = ports.requests().find(scope, id).await? else {
        return Ok(Err(ApprovalRefusal::NotFound));
    };
    let Some(level) = found.current().map(|turn| turn.level) else {
        return Ok(Err(ApprovalRefusal::NotPending));
    };
    if !may_answer(actor, &found, &stands_for(ports, scope, actor).await?) {
        return Ok(Err(ApprovalRefusal::NotTheirs));
    }
    if turn != level {
        return Ok(Err(ApprovalRefusal::Stale));
    }
    if !approved && note.is_none() {
        return Ok(Err(ApprovalRefusal::ReasonRequired));
    }
    let answer = Answer {
        level,
        approved,
        note,
        by_sub: &actor.sub,
        by: Some(user),
    };

    advance(ports, tenant, found, answer).await
}

/// Agrees to the turn being waited on because its time ran out. Only for a request whose terms say
/// so; the owning domain applies the outcome, as with any answer.
pub async fn lapse(ports: &impl Ports, tenant: &Tenant, id: u64, level: u8) -> Answered {
    let scope = TenantScope::of(tenant);
    let Some(found) = ports.requests().find(scope, id).await? else {
        return Ok(Err(ApprovalRefusal::NotFound));
    };
    let lapsed = found
        .current()
        .is_some_and(|turn| turn.level == level && turn.due_at.is_some_and(|due| due <= laravel::now().timestamp()));
    if !lapsed || found.terms.on_overdue != OnOverdue::Approve {
        return Ok(Err(ApprovalRefusal::Stale));
    }
    let answer = Answer {
        level,
        approved: true,
        note: Some(LAPSED),
        by_sub: SYSTEM,
        by: None,
    };

    advance(ports, tenant, found, answer).await
}

/// The requests of one kind whose turn has run out and counts as agreed.
pub async fn lapsed(ports: &impl Ports, scope: TenantScope, subject: Subject) -> laravel::Result<Vec<Request>> {
    let now = laravel::now().timestamp();

    Ok(ports
        .requests()
        .pending(scope)
        .await?
        .into_iter()
        .filter(|request| request.subject == subject && request.terms.on_overdue == OnOverdue::Approve)
        .filter(|request| {
            request
                .current()
                .is_some_and(|turn| turn.overdue_at.is_none() && turn.due_at.is_some_and(|due| due <= now))
        })
        .collect())
}

/// Hands a late turn to HR, who may answer any turn of their kind, and remembers that it was.
pub async fn escalate(ports: &impl Ports, tenant: &Tenant, request: &Request) -> laravel::Result<()> {
    let Some(turn) = request.current() else {
        return Ok(());
    };
    let scope = TenantScope::of(tenant);
    let people = people(ports, scope).await?;
    let except = not_asked(ports, request, &people).await?;
    let key = turn_key(request.id, turn.level);
    ports.bell().settled(tenant, &format!("{key}:reminder")).await?;
    let title = format!("Lewat batas waktu: {}", request.title);
    ports
        .bell()
        .tell_hr(
            tenant,
            request.subject,
            request.employee_id,
            &except,
            &format!("{key}:overdue"),
            &title,
        )
        .await?;

    ports.requests().mark_overdue(scope, request.id, turn.level).await
}

/// Reminds whoever is asked once half the time is gone, and tells HR when all of it is. What counts
/// as agreed when late is left to the domain that owns it.
pub async fn chase(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let now = laravel::now().timestamp();
    let people = people(ports, scope).await?;
    for request in ports.requests().pending(scope).await? {
        let Some(turn) = request.current() else { continue };
        let (Some(due_at), Some(hours)) = (turn.due_at, request.terms.hours) else {
            continue;
        };
        if now >= due_at {
            if request.terms.on_overdue == OnOverdue::Escalate && turn.overdue_at.is_none() {
                escalate(ports, tenant, &request).await?;
            }
        } else if turn.reminded_at.is_none() && half_gone(now, due_at, hours)? {
            remind_turn(ports, tenant, &request, &people).await?;
        }
    }

    Ok(())
}

async fn remind_turn(ports: &impl Ports, tenant: &Tenant, request: &Request, people: &[Person]) -> laravel::Result<()> {
    let Some(turn) = request.current() else {
        return Ok(());
    };
    let key = format!("{}:reminder", turn_key(request.id, turn.level));
    let title = format!("Pengingat: {} menunggu persetujuan Anda", request.title);
    let except = not_asked(ports, request, people).await?;
    tell_turn(ports, tenant, request, turn, people, &except, &key, &title).await?;

    ports
        .requests()
        .mark_reminded(TenantScope::of(tenant), request.id, turn.level)
        .await
}

/// One turn's answer, and who gave it: nobody, when a deadline did.
struct Answer<'a> {
    level: u8,
    approved: bool,
    note: Option<&'a str>,
    by_sub: &'a str,
    by: Option<&'a User>,
}

/// Records an answer, then either starts the next turn or settles the request.
async fn advance(ports: &impl Ports, tenant: &Tenant, found: Request, answer: Answer<'_>) -> Answered {
    let Answer {
        level,
        approved,
        note,
        by_sub,
        by,
    } = answer;
    let scope = TenantScope::of(tenant);
    let id = found.id;
    if !ports
        .requests()
        .answer(scope, id, level, approved, by_sub, note)
        .await?
    {
        return Ok(Err(ApprovalRefusal::NotPending));
    }
    settle_turn(ports, tenant, id, level).await?;

    let more = approved && found.steps.iter().any(|step| step.level > level);
    let (state, action) = match (approved, more) {
        (false, _) => (Some(State::Rejected), AuditAction::Rejected),
        (true, true) => (None, AuditAction::StepApproved),
        (true, false) => (Some(State::Approved), AuditAction::Approved),
    };
    if let Some(state) = state
        && !ports.requests().settle(scope, id, state).await?
    {
        return Ok(Err(ApprovalRefusal::NotPending));
    }
    if more {
        let due_at = due(laravel::now().timestamp(), found.terms.hours)?;
        ports.requests().start_turn(scope, id, level + 1, due_at).await?;
    }
    let entry = AuditEntry {
        action,
        subject: format!("approval:{id}"),
        meta: json!({
            "subject": found.subject.as_str(),
            "subject_id": found.subject_id,
            "employee_id": found.employee_id,
            "level": level,
            "lapsed": by.is_none(),
        }),
    };
    ports.journal().audit(tenant, by, entry).await?;

    let Some(after) = ports.requests().find(scope, id).await? else {
        return Ok(Err(ApprovalRefusal::NotFound));
    };
    match after.state {
        State::Pending => {
            let people = people(ports, scope).await?;
            ask_next(ports, tenant, &after, &people, None).await?;
        }
        settled => {
            let word = if settled == State::Approved {
                "disetujui"
            } else {
                "ditolak"
            };
            let title = format!("{} {word}.", after.title);
            ports
                .bell()
                .tell_asker(tenant, &after.requested_by_sub, &format!("approval:{id}:done"), &title)
                .await?;
        }
    }

    Ok(Ok(after))
}

/// Everything that was said about a turn no longer waits.
async fn settle_turn(ports: &impl Ports, tenant: &Tenant, id: u64, level: u8) -> laravel::Result<()> {
    let key = turn_key(id, level);
    for key in [format!("{key}:reminder"), format!("{key}:overdue"), key] {
        ports.bell().settled(tenant, &key).await?;
    }

    Ok(())
}

/// The people of the company, without the account of anyone who may not sign in to it now: what
/// waits for them goes to HR.
pub(super) async fn people(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Person>> {
    let mut people = ports.organization().people().all(scope).await?;
    let accounts = people.iter().filter_map(|person| person.user_id).collect();
    let shut_out = ports.bell().shut_out(scope, accounts).await?;
    for person in &mut people {
        person.user_id = person.user_id.filter(|id| !shut_out.contains(id));
    }

    Ok(people)
}

/// Takes back a request that still waits. Only whoever it is about, or who asked, may.
pub async fn cancel(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    actor: &Actor,
    subject: Subject,
    subject_id: u64,
) -> Answered {
    let scope = TenantScope::of(tenant);
    let found = ports.requests().of(scope, subject, &[subject_id]).await?;
    let Some(found) = found.into_iter().next() else {
        return Ok(Err(ApprovalRefusal::NotFound));
    };
    if actor.sub != found.requested_by_sub && actor.employee_id != Some(found.employee_id) {
        return Ok(Err(ApprovalRefusal::NotTheirs));
    }
    let turn = found.current().map(|turn| turn.level);
    if !ports.requests().settle(scope, found.id, State::Cancelled).await? {
        return Ok(Err(ApprovalRefusal::NotPending));
    }
    if let Some(level) = turn {
        settle_turn(ports, tenant, found.id, level).await?;
    }
    let entry = AuditEntry {
        action: AuditAction::Cancelled,
        subject: format!("approval:{}", found.id),
        meta: json!({ "subject": subject.as_str(), "subject_id": subject_id }),
    };
    ports.journal().audit(tenant, Some(user), entry).await?;

    Ok(Ok(Request {
        state: State::Cancelled,
        ..found
    }))
}

/// Takes back, on nobody's behalf, what waits of someone who may no longer be asking for it.
pub async fn close(ports: &impl Ports, tenant: &Tenant, subject: Subject, subject_id: u64) -> Answered {
    let scope = TenantScope::of(tenant);
    let found = ports.requests().of(scope, subject, &[subject_id]).await?;
    let Some(found) = found.into_iter().next() else {
        return Ok(Err(ApprovalRefusal::NotFound));
    };
    let turn = found.current().map(|turn| turn.level);
    if !ports.requests().settle(scope, found.id, State::Cancelled).await? {
        return Ok(Err(ApprovalRefusal::NotPending));
    }
    if let Some(level) = turn {
        settle_turn(ports, tenant, found.id, level).await?;
    }
    let entry = AuditEntry {
        action: AuditAction::Cancelled,
        subject: format!("approval:{}", found.id),
        meta: json!({ "subject": subject.as_str(), "subject_id": subject_id, "departed": true }),
    };
    ports.journal().audit(tenant, None, entry).await?;

    Ok(Ok(Request {
        state: State::Cancelled,
        ..found
    }))
}

/// Takes back what waits because the owning domain no longer asks for it, on behalf of whoever did
/// that there. Nothing waiting is not an error.
pub async fn retract(
    ports: &impl Ports,
    tenant: &Tenant,
    user: &User,
    subject: Subject,
    subject_id: u64,
) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let found = ports.requests().of(scope, subject, &[subject_id]).await?;
    let Some(found) = found.into_iter().next() else {
        return Ok(());
    };
    let turn = found.current().map(|turn| turn.level);
    if !ports.requests().settle(scope, found.id, State::Cancelled).await? {
        return Ok(());
    }
    if let Some(level) = turn {
        settle_turn(ports, tenant, found.id, level).await?;
    }
    let entry = AuditEntry {
        action: AuditAction::Cancelled,
        subject: format!("approval:{}", found.id),
        meta: json!({ "subject": subject.as_str(), "subject_id": subject_id }),
    };

    ports.journal().audit(tenant, Some(user), entry).await
}

/// Tells whoever asked that HR has taken back what was approved.
pub async fn voided(ports: &impl Ports, tenant: &Tenant, subject: Subject, subject_id: u64) -> laravel::Result<()> {
    let found = ports
        .requests()
        .of(TenantScope::of(tenant), subject, &[subject_id])
        .await?;
    let Some(request) = found.into_iter().next() else {
        return Ok(());
    };
    let key = format!("approval:{}:voided", request.id);
    let title = format!("{} dibatalkan oleh HR.", request.title);

    ports
        .bell()
        .tell_asker(tenant, &request.requested_by_sub, &key, &title)
        .await
}

/// The requests of one kind that still wait.
pub async fn pending(ports: &impl Ports, scope: TenantScope, subject: Subject) -> laravel::Result<Vec<Request>> {
    let mut waiting = ports.requests().pending(scope).await?;
    waiting.retain(|request| request.subject == subject);

    Ok(waiting)
}

/// A waiting request with the person it is about, and its turns so far and to come.
pub struct Waiting {
    pub request: Request,
    pub who: String,
    pub history: Vec<Said>,
}

/// One turn as an approver reads it: who answered, or who is to.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Said {
    pub level: u8,
    pub who: String,
    /// None while it waits.
    pub approved: Option<bool>,
    pub at: Option<Timestamp>,
    pub note: Option<String>,
}

/// What waits for this person's answer. Someone limited to some branches is named nobody outside
/// them.
pub async fn inbox(ports: &impl Ports, scope: TenantScope, actor: &Actor) -> laravel::Result<Vec<Waiting>> {
    let people = ports.organization().people().all(scope).await?;
    let names: HashMap<u64, &str> = people.iter().map(|person| (person.id, person.name.as_str())).collect();
    let unseen: HashSet<u64> = people
        .iter()
        .filter(|person| !branch_access::sees(person.id))
        .filter_map(|person| person.user_id)
        .collect();

    let stands_for = stands_for(ports, scope, actor).await?;
    let waiting: Vec<Request> = ports
        .requests()
        .pending(scope)
        .await?
        .into_iter()
        .filter(|request| may_answer(actor, request, &stands_for))
        .collect();
    let deciders = waiting
        .iter()
        .flat_map(|request| &request.steps)
        .filter_map(|step| step.decided_by_sub.clone())
        .filter(|sub| sub != SYSTEM)
        .collect();
    let accounts = ports.bell().accounts(deciders).await?;
    let name = |id: u64| names.get(&id).map(|name| (*name).to_owned()).unwrap_or_default();

    Ok(waiting
        .into_iter()
        .map(|mut request| {
            for check in &mut request.checks {
                name_only_seen(check, &names);
            }
            let history = request
                .steps
                .iter()
                .map(|step| {
                    let holder = || match (step.pool, step.approver_id) {
                        (Some(Pool::Finance), _) => "Finance".to_owned(),
                        (_, Some(approver)) if branch_access::sees(approver) => name(approver),
                        (_, Some(_)) => ELSEWHERE.to_owned(),
                        _ => "HR".to_owned(),
                    };
                    let who = match step.decided_by_sub.as_deref() {
                        Some(SYSTEM) => "Sistem".to_owned(),
                        Some(sub) => match accounts.get(sub) {
                            Some((id, _)) if unseen.contains(id) => ELSEWHERE.to_owned(),
                            Some((_, account)) => account.clone(),
                            None => holder(),
                        },
                        None => holder(),
                    };

                    Said {
                        level: step.level,
                        who,
                        approved: step.approved,
                        at: step.decided_at,
                        note: step.note.clone(),
                    }
                })
                .collect();

            Waiting {
                who: name(request.employee_id),
                history,
                request,
            }
        })
        .collect())
}

/// What stands for someone the reader may not be told of.
const ELSEWHERE: &str = "Penyetuju di cabang lain";

/// Rewrites a check that names people when the reader may not see all of them.
fn name_only_seen(check: &mut Check, names: &HashMap<u64, &str>) {
    let people = std::mem::take(&mut check.people);
    let (seen, unseen): (Vec<u64>, Vec<u64>) = people.into_iter().partition(|id| branch_access::sees(*id));
    if unseen.is_empty() {
        return;
    }
    let mut named: Vec<String> = seen
        .iter()
        .filter_map(|id| names.get(id).map(|name| (*name).to_owned()))
        .collect();
    named.sort();
    named.push(format!("{} orang di cabang lain", unseen.len()));
    check.value = named.join(", ");
}

/// The requests of these rows of the owning domain, to show how far each is.
pub async fn of(
    ports: &impl Ports,
    scope: TenantScope,
    subject: Subject,
    subject_ids: &[u64],
) -> laravel::Result<Vec<Request>> {
    ports.requests().of(scope, subject, subject_ids).await
}

/// Takes out of the requests about these rows, and out of what was told of them, whatever the owning
/// domain may no longer keep: `title` stands in for what was written. How they were answered stays.
pub async fn redact(
    ports: &impl Ports,
    tenant: &Tenant,
    subject: Subject,
    subject_ids: &[u64],
    title: &str,
) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    for id in ports.requests().redact(scope, subject, subject_ids, title).await? {
        ports.bell().forget(tenant, &format!("approval:{id}:")).await?;
    }

    Ok(())
}

/// Tells again whoever can answer each waiting request: the structure and the permissions move
/// after it was asked. Nobody is told the same thing twice.
pub async fn remind(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let people = people(ports, scope).await?;
    let delegations = manage_delegations::all(ports.organization(), scope).await?;
    let today = tenancy::today();
    for request in ports.requests().pending(scope).await? {
        ask_next(ports, tenant, &request, &people, None).await?;
        let Some(turn) = request.current() else { continue };
        let except = not_asked(ports, &request, &people).await?;
        let delegates = delegations
            .iter()
            .filter(|one| one.holds_on(today) && Some(one.manager_id) == turn.approver_id);
        for one in delegates {
            if let Some(user_id) = account_of(&people, one.delegate_id).filter(|id| !except.contains(id)) {
                let key = turn_key(request.id, turn.level);
                let title = format!("Menunggu persetujuan Anda: {}", request.title);
                ports.bell().tell(tenant, user_id, &key, &title).await?;
            }
        }
    }

    Ok(())
}

/// Whether this person may answer the turn being waited on.
pub async fn answers(
    ports: &impl Ports,
    scope: TenantScope,
    actor: &Actor,
    request: &Request,
) -> laravel::Result<bool> {
    Ok(may_answer(actor, request, &stands_for(ports, scope, actor).await?))
}

/// The managers the actor stands in for today.
async fn stands_for(ports: &impl Ports, scope: TenantScope, actor: &Actor) -> laravel::Result<Vec<u64>> {
    let Some(me) = actor.employee_id else {
        return Ok(Vec::new());
    };
    let today = tenancy::today();

    Ok(manage_delegations::all(ports.organization(), scope)
        .await?
        .into_iter()
        .filter(|one| one.delegate_id == me && one.holds_on(today))
        .map(|one| one.manager_id)
        .collect())
}

fn account_of(people: &[Person], employee_id: u64) -> Option<u64> {
    people
        .iter()
        .find(|person| person.id == employee_id && person.here())
        .and_then(|person| person.user_id)
}

/// The accounts that may not answer, as `may_decide` has it: whoever asked, and whoever it is about.
/// Neither is told that it waits for them.
async fn not_asked(ports: &impl Ports, request: &Request, people: &[Person]) -> laravel::Result<Vec<u64>> {
    let asker = &request.requested_by_sub;
    let accounts = ports.bell().accounts(vec![asker.clone()]).await?;

    Ok(accounts
        .get(asker)
        .map(|(id, _)| *id)
        .into_iter()
        .chain(account_of(people, request.employee_id))
        .collect())
}

fn turn_key(id: u64, level: u8) -> String {
    format!("approval:{id}:{level}")
}

async fn ask_next(
    ports: &impl Ports,
    tenant: &Tenant,
    request: &Request,
    people: &[Person],
    asked_by: Option<u64>,
) -> laravel::Result<()> {
    let Some(turn) = request.current() else {
        return Ok(());
    };
    let key = turn_key(request.id, turn.level);
    let title = format!("Menunggu persetujuan Anda: {}", request.title);
    let mut except = not_asked(ports, request, people).await?;
    except.extend(asked_by);

    tell_turn(ports, tenant, request, turn, people, &except, &key, &title).await
}

/// Whoever can answer this turn: its approver, or the group it is for.
#[allow(clippy::too_many_arguments)]
async fn tell_turn(
    ports: &impl Ports,
    tenant: &Tenant,
    request: &Request,
    turn: &Step,
    people: &[Person],
    except: &[u64],
    key: &str,
    title: &str,
) -> laravel::Result<()> {
    let (subject, about) = (request.subject, request.employee_id);
    // An approver who is also the one asking may not answer it, so it is said to HR, who may.
    let approver = turn.approver_id.and_then(|approver| account_of(people, approver));
    match approver.filter(|id| !except.contains(id)) {
        Some(user_id) => ports.bell().tell(tenant, user_id, key, title).await,
        None if turn.pool == Some(Pool::Finance) => {
            ports
                .bell()
                .tell_finance(tenant, subject, about, except, key, title)
                .await
        }
        None => ports.bell().tell_hr(tenant, subject, about, except, key, title).await,
    }
}

/// `may_decide`, with what HR may answer stopping at the branches they are limited to. Whose turn it
/// is stays theirs wherever the person asking works.
fn may_answer(actor: &Actor, request: &Request, stands_for: &[u64]) -> bool {
    if branch_access::sees(request.employee_id) {
        return may_decide(actor, request, stands_for);
    }
    let actor = Actor {
        employee_id: actor.employee_id,
        sub: actor.sub.clone(),
        manages: Vec::new(),
        finance: false,
    };

    may_decide(&actor, request, stands_for)
}
