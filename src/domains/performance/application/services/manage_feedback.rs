//! Feedback and kudos. What is written for one person, or for them and their manager, is shown to
//! nobody else, HR included; kudos are shown to the whole company. Notices and the audit trail hear
//! that something was written, never what.

use std::collections::HashMap;

use laravel::db;
use serde_json::json;

use super::manage_participants::people;
use super::manage_peers::reports_of;
use crate::domains::organization::{Person, ReportingLine, manage_reporting, manager_on};
use crate::domains::performance::application::ports::{Journal, Ports, Team};
use crate::domains::performance::domain::repositories::FeedbackRepository;
use crate::domains::performance::domain::{
    AuditAction, AuditEntry, FEEDBACK_GIVEN, Feedback, FeedbackRefusal, NewFeedback, Visibility, policies,
};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, FeedbackRefusal>>;

pub const FEEDBACK_LINK: &str = "/performance/feedback";
pub const KUDOS_LINK: &str = "/performance/kudos";

/// How many are shown at a time.
pub const PAGE: u64 = 20;

/// Whom something may be written about: working here, with an account to read it with.
fn eligible(person: &Person) -> bool {
    person.here() && person.user_id.is_some() && !person.suspended
}

/// Everyone the person may write about, by name.
pub async fn recipients(ports: &impl Ports, scope: TenantScope, me: u64) -> laravel::Result<Vec<Person>> {
    let mut found: Vec<Person> = people(ports, scope)
        .await?
        .into_values()
        .filter(|person| person.id != me && eligible(person))
        .collect();
    found.sort_by(|left, right| left.name.cmp(&right.name).then(left.id.cmp(&right.id)));

    Ok(found)
}

/// Whether anyone reports to the person today.
pub async fn has_reports(ports: &impl Ports, scope: TenantScope, me: u64) -> laravel::Result<bool> {
    let lines = manage_reporting::lines(ports.organization(), scope).await?;
    let people = people(ports, scope).await?;

    Ok(!reports_of(&lines, &people, me).is_empty())
}

async fn tell(
    ports: &impl Ports,
    tenant: &Tenant,
    lines: &[ReportingLine],
    people: &HashMap<u64, Person>,
    feedback: &NewFeedback,
    id: u64,
) -> laravel::Result<()> {
    let name_of = |employee: u64| {
        people
            .get(&employee)
            .map(|person| person.name.as_str())
            .unwrap_or_default()
    };
    let (author, recipient) = (
        name_of(feedback.author_employee_id),
        name_of(feedback.recipient_employee_id),
    );
    let kudos = feedback.visibility == Visibility::Company;
    let link = if kudos { KUDOS_LINK } else { FEEDBACK_LINK };
    let what = if kudos { "kudos" } else { "umpan balik" };

    if let Some(account) = people
        .get(&feedback.recipient_employee_id)
        .and_then(|person| person.user_id)
    {
        let title = format!("{author} memberi Anda {what}");
        ports
            .team()
            .notify(
                tenant,
                account,
                &format!("performance:feedback:{id}"),
                &title,
                Some(link),
            )
            .await?;
    }
    if feedback.visibility != Visibility::Manager {
        return Ok(());
    }
    let manager = manager_on(lines, feedback.recipient_employee_id, tenancy::today())
        .filter(|manager| *manager != feedback.author_employee_id && *manager != feedback.recipient_employee_id)
        .and_then(|manager| people.get(&manager))
        .filter(|person| person.here())
        .and_then(|person| person.user_id);
    if let Some(account) = manager {
        let title = format!("{author} memberi umpan balik untuk {recipient}");
        let link = format!("{FEEDBACK_LINK}?tab=team");
        ports
            .team()
            .notify(
                tenant,
                account,
                &format!("performance:feedback:{id}:manager"),
                &title,
                Some(&link),
            )
            .await?;
    }

    Ok(())
}

/// New feedback. `client_key` is what the form was opened with.
pub struct Giving {
    pub recipient_employee_id: u64,
    pub visibility: Visibility,
    pub body: String,
    pub client_key: Option<String>,
}

pub async fn give(ports: &impl Ports, tenant: &Tenant, actor: &User, me: u64, asked: Giving) -> Done<u64> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.feedback().lock(scope, &actor.sub).await?;
        if let Some(key) = &asked.client_key
            && let Some(id) = ports.feedback().by_client_key(scope, &actor.sub, key).await?
        {
            return Ok(Ok(id));
        }
        if let Err(refusal) = policies::validate_feedback(me, asked.recipient_employee_id, &asked.body) {
            return Ok(Err(refusal));
        }
        let people = people(ports, scope).await?;
        let Some(account) = people
            .get(&asked.recipient_employee_id)
            .filter(|person| eligible(person))
            .and_then(|person| person.user_id)
        else {
            return Ok(Err(FeedbackRefusal::NotEligible));
        };
        let Some(recipient_sub) = ports.team().account_sub(account).await? else {
            return Ok(Err(FeedbackRefusal::NotEligible));
        };
        let new = NewFeedback {
            author_employee_id: me,
            author_sub: actor.sub.clone(),
            recipient_employee_id: asked.recipient_employee_id,
            recipient_sub,
            visibility: asked.visibility,
            body: asked.body.trim().to_owned(),
            given_on: tenancy::today(),
            client_key: asked.client_key.clone(),
        };
        let id = ports.feedback().add(scope, new.clone()).await?;
        let subject = format!("performance_feedback:{id}");
        // Neither what was said nor whom it is about.
        let meta = json!({ "feedback_id": id, "visibility": new.visibility });
        let entry = AuditEntry {
            action: AuditAction::FeedbackGiven,
            subject: subject.clone(),
            meta: meta.clone(),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
        ports
            .journal()
            .publish(tenant, Some(actor), FEEDBACK_GIVEN, &subject, meta)
            .await?;
        let lines = manage_reporting::lines(ports.organization(), scope).await?;
        tell(ports, tenant, &lines, &people, &new, id).await?;

        Ok(Ok(id))
    })
    .await
}

/// Takes one back: the writer their own, and whoever keeps performance a kudos on the wall. Anyone
/// else is told there is none, also about what HR may not read.
pub async fn remove(ports: &impl Ports, tenant: &Tenant, actor: &User, manages: bool, id: u64) -> Done<()> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.feedback().lock(scope, &actor.sub).await?;
        let Some(found) = ports.feedback().find(scope, id).await? else {
            return Ok(Err(FeedbackRefusal::Unknown));
        };
        let own = found.author_sub == actor.sub;
        if !own && !(manages && found.visibility == Visibility::Company) {
            return Ok(Err(FeedbackRefusal::Unknown));
        }
        ports.feedback().remove(scope, id).await?;
        let entry = AuditEntry {
            action: AuditAction::FeedbackRemoved,
            subject: format!("performance_feedback:{id}"),
            meta: json!({ "feedback_id": id, "visibility": found.visibility, "by_writer": own }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
        ports
            .team()
            .settle(tenant, &format!("performance:feedback:{id}"))
            .await?;
        ports
            .team()
            .settle(tenant, &format!("performance:feedback:{id}:manager"))
            .await?;

        Ok(Ok(()))
    })
    .await
}

/// Which list is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Received,
    Sent,
    /// What was shared with the person as manager of the one it is about.
    Team,
    Kudos,
}

impl Tab {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "received" => Some(Self::Received),
            "sent" => Some(Self::Sent),
            "team" => Some(Self::Team),
            _ => None,
        }
    }
}

pub struct Page {
    pub items: Vec<Feedback>,
    /// Ask for what is older than this, when there is more.
    pub next: Option<u64>,
}

/// One page of a list, the newest first. `me` is `None` for an account with no employee record,
/// which has nothing but the wall and what it wrote.
pub async fn list(
    ports: &impl Ports,
    scope: TenantScope,
    actor: &User,
    me: Option<u64>,
    tab: Tab,
    before: Option<u64>,
) -> laravel::Result<Page> {
    let lines = manage_reporting::lines(ports.organization(), scope).await?;
    let repository = ports.feedback();
    let asked = PAGE + 1;
    let mut items = match (tab, me) {
        (Tab::Kudos, _) => repository.public(scope, before, asked).await?,
        (Tab::Sent, _) => repository.sent(scope, &actor.sub, before, asked).await?,
        (Tab::Received, Some(me)) => repository.received(scope, me, &actor.sub, before, asked).await?,
        (Tab::Team, Some(me)) => {
            let people = people(ports, scope).await?;
            let reports: Vec<u64> = reports_of(&lines, &people, me)
                .into_iter()
                .map(|person| person.id)
                .filter(|id| *id != me)
                .collect();
            repository.shared_with_managers(scope, &reports, before, asked).await?
        }
        (_, None) => Vec::new(),
    };
    let more = u64::try_from(items.len()).unwrap_or(u64::MAX) > PAGE;
    items.truncate(usize::try_from(PAGE).unwrap_or(usize::MAX));
    let next = items.last().filter(|_| more).map(|one| one.id);
    // The queries already ask for no more than this; the rule is applied once more to each.
    let today = tenancy::today();
    items.retain(|one| {
        let manager = manager_on(&lines, one.recipient_employee_id, today);
        policies::may_read(one, &actor.sub, me, manager)
    });

    Ok(Page { items, next })
}
