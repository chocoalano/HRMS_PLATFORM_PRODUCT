//! The inbox of what waits for a person, how many turns each kind of request takes, and how long
//! the other queues may wait.

use crate::domains::approvals::delivery::http::responses::LimitView;
use crate::domains::approvals::run_approvals::Waiting;
use crate::domains::approvals::{Actor, Ports, Subject, ports, run_approvals};
use crate::domains::organization::manage_delegations;
use crate::shared::auth::access::permission;
use crate::shared::notifications::deadlines;
use crate::shared::tenancy::workspace::Workspace;

const fn keeps(subject: Subject) -> &'static str {
    match subject {
        Subject::Leave => permission::LEAVE_MANAGE,
        Subject::Overtime => permission::OVERTIME_MANAGE,
        Subject::Reimbursement => permission::REIMBURSEMENT_MANAGE,
        Subject::CashAdvance => permission::CASH_ADVANCE_MANAGE,
        Subject::Requisition | Subject::Offer => permission::ATS_MANAGE,
    }
}

/// What it takes to decide what waits in one of the other queues.
fn decides(queue: &str) -> Option<&'static str> {
    match queue {
        "correction" | "swap" => Some(permission::ATTENDANCE_APPROVE),
        "profile_change" => Some(permission::EMPLOYEES_SENSITIVE),
        "employment" | "reporting_line" => Some(permission::EMPLOYEES_UPDATE),
        _ => None,
    }
}

/// The other queues whose limit this account may set, with the limit each has.
async fn limits(workspace: &Workspace) -> laravel::Result<Vec<LimitView>> {
    if workspace.restricted {
        return Ok(Vec::new());
    }
    let set = deadlines::limits(&workspace.tenant).await?;
    let mut limits = Vec::new();
    for queue in deadlines::QUEUES {
        let Some(permission) = decides(queue) else {
            continue;
        };
        if workspace.can(permission).await? {
            limits.push(LimitView {
                queue,
                hours: set.get(queue).copied(),
            });
        }
    }

    Ok(limits)
}

async fn managed(workspace: &Workspace) -> laravel::Result<Vec<Subject>> {
    let mut managed = Vec::new();
    for subject in Subject::ALL {
        if workspace.can(keeps(subject)).await? {
            managed.push(subject);
        }
    }

    Ok(managed)
}

/// The turns this account may answer, and the kinds of request it manages.
async fn inbox(workspace: &Workspace) -> laravel::Result<(Vec<Subject>, Vec<Waiting>)> {
    let manages = managed(workspace).await?;
    if manages.is_empty() {
        workspace.authorize(permission::SELF_VIEW).await?;
    }
    let ports = ports();
    let scope = workspace.scope();
    let me = manage_delegations::person_of(ports.organization(), scope, workspace.user.id).await?;
    let actor = Actor {
        employee_id: me.map(|person| person.id),
        sub: workspace.user.sub.clone(),
        manages: manages.clone(),
        finance: workspace.can(permission::PAYROLL_MANAGE).await?,
    };

    Ok((manages, run_approvals::inbox(&ports, scope, &actor).await?))
}

pub mod approvals {
    use laravel::inertia::{self, Page, props};

    use crate::domains::approvals::delivery::http::responses::{RuleView, WaitingView};
    use crate::domains::approvals::{ports, run_approvals};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        let (manages, waiting) = super::inbox(&workspace).await?;
        let waiting: Vec<WaitingView> = waiting.into_iter().map(WaitingView::from).collect();
        let ports = ports();
        let scope = workspace.scope();
        let mut rules = Vec::new();
        for subject in manages.into_iter().filter(|subject| subject.ruled_by() == *subject) {
            rules.push(RuleView::new(
                subject,
                run_approvals::rule(&ports, scope, subject).await?,
            ));
        }

        Ok(inertia::render(
            "approval-inbox/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                waiting => waiting,
                rules => rules,
                limits => super::limits(&workspace).await?,
            },
        ))
    }
}

pub mod approval_reports {
    use laravel::inertia::{self, Page, props};

    use crate::domains::approvals::{ports, report_approvals};
    use crate::shared::tenancy::workspace::Workspace;

    /// The whole company, for the kinds of request this account keeps.
    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        let manages = super::managed(&workspace).await?;
        laravel::abort_unless(!manages.is_empty() && !workspace.restricted, 403)?;
        let report = report_approvals::run(&ports(), workspace.scope(), &manages).await?;

        Ok(inertia::render(
            "approval-reports/Index",
            props! {
                report => report,
                days => report_approvals::DAYS,
            },
        ))
    }
}

pub mod approval_rules {
    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::domains::approvals::delivery::http::requests::RuleForm;
    use crate::domains::approvals::{
        Extra, MAX_HOURS, MAX_LEVELS, OnOverdue, RuleChange, Subject, ports, run_approvals,
    };
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(workspace: Workspace, Valid(form): Valid<RuleForm>) -> laravel::Result<Redirect> {
        let Some(subject) = Subject::parse(&form.subject) else {
            invalid!(subject => "Jenis pengajuan tidak dikenal.");
        };
        workspace.authorize_company_wide(super::keeps(subject)).await?;
        if subject.ruled_by() != subject {
            invalid!(subject => "Jenis ini mengikuti aturan permintaan tenaga kerja.");
        }
        if !(1..=MAX_LEVELS).contains(&form.levels) {
            invalid!(levels => "Persetujuan paling sedikit 1 dan paling banyak 2 tingkat.");
        }
        if form.hours.is_some_and(|hours| !(1..=MAX_HOURS).contains(&hours)) {
            invalid!(hours => "Batas waktu paling sedikit 1 jam dan paling banyak 720 jam.");
        }
        let on_overdue = form
            .on_overdue
            .as_deref()
            .and_then(OnOverdue::parse)
            .unwrap_or_default();
        // Nothing carries out a yes given by the clock to a requisition: it would wait for ever,
        // and HR would not be told either.
        if subject == Subject::Requisition && on_overdue == OnOverdue::Approve {
            invalid!(on_overdue => "Permintaan tenaga kerja tidak bisa disetujui otomatis.");
        }
        let change = RuleChange {
            levels: form.levels,
            extra: Extra {
                department_head: form.department_head.unwrap_or_default(),
                hr: form.hr.unwrap_or_default(),
                finance: form.finance.unwrap_or_default(),
            },
            hours: form.hours,
            on_overdue,
        };
        run_approvals::save_rule(&ports(), &workspace.tenant, &workspace.user, subject, change).await?;
        inertia::flash("toast", "Aturan persetujuan disimpan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod approval_limits {
    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::domains::approvals::delivery::http::requests::LimitForm;
    use crate::shared::notifications::deadlines;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(workspace: Workspace, Valid(form): Valid<LimitForm>) -> laravel::Result<Redirect> {
        let Some(permission) = super::decides(&form.queue) else {
            invalid!(queue => "Jenis antrean tidak dikenal.");
        };
        workspace.authorize_company_wide(permission).await?;
        if form
            .hours
            .is_some_and(|hours| !(1..=deadlines::MAX_HOURS).contains(&hours))
        {
            invalid!(hours => "Batas waktu paling sedikit 1 jam dan paling banyak 720 jam.");
        }
        deadlines::save(&workspace.tenant, Some(&workspace.user), &form.queue, form.hours).await?;
        inertia::flash("toast", "Batas waktu disimpan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod api_approvals {
    use laravel::prelude::*;

    use crate::domains::approvals::Subject;
    use crate::domains::approvals::delivery::http::responses::ApiWaitingView;
    use crate::shared::errors::api_data;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Response> {
        let (_, waiting) = super::inbox(&workspace).await?;

        // Only what the API has a route to answer is offered: a client that took another kind for one
        // of these would answer whichever request shares the number.
        Ok(api_data(
            waiting
                .into_iter()
                .filter(|one| matches!(one.request.subject, Subject::Leave | Subject::Overtime))
                .map(ApiWaitingView::from)
                .collect::<Vec<_>>(),
        ))
    }
}
