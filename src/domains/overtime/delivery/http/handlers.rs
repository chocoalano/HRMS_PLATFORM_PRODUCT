//! Overtime: one's own requests, and what HR keeps.

use laravel::time::ToSpan;
use laravel::time::civil::Date;
use laravel::validation::invalid;

use crate::domains::approvals::{Actor, ApprovalRefusal, Reply, Subject, run_approvals};
use crate::domains::organization::{Person, manage_delegations};
use crate::domains::overtime::delivery::http::requests::{DecisionForm, RequestForm};
use crate::domains::overtime::delivery::http::responses::LineView;
use crate::domains::overtime::request_overtime::{Line, Refused};
use crate::domains::overtime::{AHEAD_DAYS, Asking, OvertimeRefusal, Ports, ports, request_overtime};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::TenantScope;
use crate::shared::tenancy::workspace::Workspace;

async fn actor(ports: &impl Ports, workspace: &Workspace) -> laravel::Result<Actor> {
    let me = manage_delegations::person_of(ports.organization(), workspace.scope(), workspace.user.id).await?;
    let manages = if workspace.can(permission::OVERTIME_MANAGE).await? {
        vec![Subject::Overtime]
    } else {
        Vec::new()
    };

    Ok(Actor {
        employee_id: me.map(|person| person.id),
        sub: workspace.user.sub.clone(),
        manages,
        finance: workspace.can(permission::PAYROLL_MANAGE).await?,
    })
}

/// The account's own person, while they still work here.
async fn me(ports: &impl Ports, workspace: &Workspace) -> laravel::Result<Option<Person>> {
    Ok(
        manage_delegations::person_of(ports.organization(), workspace.scope(), workspace.user.id)
            .await?
            .filter(|person| person.here()),
    )
}

/// The days a list covers: what was asked lately and what is asked ahead.
fn listed() -> laravel::Result<(Date, Date)> {
    let today = crate::shared::tenancy::today();

    Ok((today.checked_sub(90.days())?, today.checked_add(AHEAD_DAYS.days())?))
}

/// Lines with names and how far approval is, the newest first.
async fn line_views(ports: &impl Ports, scope: TenantScope, lines: Vec<Line>) -> laravel::Result<Vec<LineView>> {
    let names = request_overtime::names(ports, scope).await?;
    let ids: Vec<u64> = lines.iter().map(|line| line.request.id).collect();
    let approvals = run_approvals::of(ports.approvals(), scope, Subject::Overtime, &ids).await?;
    let mut views: Vec<LineView> = lines
        .into_iter()
        .map(|line| LineView::of(line, &names, &approvals))
        .collect();
    views.reverse();

    Ok(views)
}

/// The request the form asks for, or the clock time it could not read.
fn asked(form: RequestForm) -> laravel::Result<Asking> {
    Ok(match form.command() {
        Ok(asked) => asked,
        Err("starts") => invalid!(starts => "Isi jam sebagai JJ:MM."),
        Err(_) => invalid!(ends => "Isi jam sebagai JJ:MM."),
    })
}

async fn withdraw(workspace: &Workspace, id: u64) -> laravel::Result<()> {
    let ports = ports();
    let actor = actor(&ports, workspace).await?;
    if let Err(refusal) = request_overtime::cancel(&ports, &workspace.tenant, &workspace.user, &actor, id).await? {
        refuse(refusal)?;
    }

    Ok(())
}

async fn answer(workspace: &Workspace, id: u64, form: &DecisionForm) -> laravel::Result<()> {
    let ports = ports();
    let actor = actor(&ports, workspace).await?;
    let reply = Reply {
        level: form.level,
        approved: form.approved,
        note: form.note.as_deref(),
    };

    match request_overtime::decide(&ports, &workspace.tenant, &workspace.user, &actor, id, reply).await? {
        Err(Refused::Overtime(refusal)) => refuse(refusal),
        Err(Refused::Approval(refusal)) => refuse_answer(refusal),
        Ok(()) => Ok(()),
    }
}

/// The refusal as a message under the field that can put it right.
fn refuse(refusal: OvertimeRefusal) -> laravel::Result<()> {
    match refusal {
        OvertimeRefusal::NoRecord => {
            invalid!(work_date => "Akun Anda belum terhubung ke data karyawan yang aktif. Hubungi HR.")
        }
        OvertimeRefusal::Exempt => {
            invalid!(work_date => "Jabatan Anda tidak termasuk penerima upah lembur.")
        }
        OvertimeRefusal::TooOld => invalid!(work_date => "Lembur paling lambat diajukan 7 hari setelahnya."),
        OvertimeRefusal::TooFar => invalid!(work_date => "Tanggalnya terlalu jauh ke depan."),
        OvertimeRefusal::BadTime => invalid!(ends => "Jam selesai tidak boleh sama dengan jam mulai."),
        OvertimeRefusal::DayLimit => invalid!(ends => "Di hari kerja, lembur paling lama 4 jam sehari."),
        OvertimeRefusal::WeekLimit => invalid!(ends => "Lembur hari kerja paling lama 18 jam seminggu."),
        OvertimeRefusal::Overlaps => invalid!(starts => "Jam ini bertumpuk dengan pengajuan lembur lain."),
        OvertimeRefusal::Departed => {
            invalid!(decision => "Karyawan ini sudah tidak aktif pada tanggal itu. Tolak pengajuannya.")
        }
        OvertimeRefusal::InsideShift => {
            invalid!(starts => "Jam itu masih di dalam shift Anda. Lembur dihitung di luar jam kerja.")
        }
        OvertimeRefusal::PeriodClosed => {
            invalid!(
                work_date => "Periode payroll untuk tanggal itu sudah dikunci, jadi lembur tidak bisa diajukan lagi. Hubungi HR atau bagian payroll."
            )
        }
        OvertimeRefusal::ClosedDecision => {
            invalid!(
                decision => "Periode payroll untuk tanggal itu sudah dikunci. Tolak pengajuannya, atau minta bagian payroll membuka kembali periode itu lebih dulu."
            )
        }
        OvertimeRefusal::ClosedVoid => {
            invalid!(
                request => "Periode payroll untuk tanggal itu sudah dikunci, jadi lembur yang sudah disetujui tidak bisa dibatalkan. Buka kembali periodenya lebih dulu."
            )
        }
        OvertimeRefusal::UnknownRequest => invalid!(request => "Pengajuan itu tidak ada."),
        OvertimeRefusal::NotPending => invalid!(request => "Pengajuan ini sudah diputuskan atau dibatalkan."),
        OvertimeRefusal::NotTheirs => invalid!(request => "Anda tidak bisa membatalkan pengajuan ini."),
    }
}

fn refuse_answer(refusal: ApprovalRefusal) -> laravel::Result<()> {
    match refusal {
        ApprovalRefusal::ReasonRequired => invalid!(note => "Tulis alasan penolakannya."),
        ApprovalRefusal::NotTheirs => invalid!(decision => "Bukan giliran Anda memutuskan pengajuan ini."),
        ApprovalRefusal::Stale => {
            invalid!(decision => "Pengajuan ini sudah pindah ke tingkat berikutnya. Muat ulang halaman.")
        }
        ApprovalRefusal::NotFound | ApprovalRefusal::NotPending => {
            invalid!(decision => "Pengajuan ini sudah diputuskan atau dibatalkan.")
        }
    }
}

pub mod overtime {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::Query;
    use laravel::time::civil::Date;

    use crate::domains::overtime::delivery::http::requests::SummaryQuery;
    use crate::domains::overtime::{ports, report_overtime, request_overtime};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace, Query(query): Query<SummaryQuery>) -> laravel::Result<Page> {
        let manage = workspace.can(permission::OVERTIME_MANAGE).await?;
        if !manage {
            workspace.authorize(permission::SELF_VIEW).await?;
        }
        let ports = ports();
        let scope = workspace.scope();
        let me = super::me(&ports, &workspace).await?;
        let today = crate::shared::tenancy::today();
        let (from, to) = super::listed()?;
        let requests = match &me {
            Some(person) => {
                let lines = request_overtime::lines(&ports, scope, Some(person.id), from, to).await?;
                super::line_views(&ports, scope, lines).await?
            }
            None => Vec::new(),
        };
        let book = if manage {
            let lines = request_overtime::lines(&ports, scope, None, from, to).await?;
            super::line_views(&ports, scope, lines).await?
        } else {
            Vec::new()
        };
        let exempt = match &me {
            Some(person) => request_overtime::is_exempt(&ports, scope, person).await?,
            None => false,
        };

        let month: Date = query
            .month
            .and_then(|month| format!("{month}-01").parse().ok())
            .unwrap_or_else(|| today.first_of_month());
        let summary = if manage {
            Some(report_overtime::run(&ports, scope, month, month.last_of_month()).await?)
        } else {
            None
        };

        Ok(inertia::render(
            "overtime/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                linked => me.is_some(),
                exempt => exempt,
                requests => requests,
                book => book,
                month => month.strftime("%Y-%m").to_string(),
                summary => summary,
                exempt_from_level => request_overtime::rules(&ports, scope).await?.exempt_from_level,
                can => serde_json::json!({ "manage": manage }),
            },
        ))
    }
}

pub mod overtime_requests {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::overtime::delivery::http::requests::{Removal, RequestForm};
    use crate::domains::overtime::{ports, request_overtime};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<RequestForm>) -> laravel::Result<Redirect> {
        let asked = super::asked(form)?;
        let ports = ports();
        let made = request_overtime::request(&ports, &workspace.tenant, &workspace.user, asked).await?;
        if let Err(refusal) = made {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Lembur diajukan.")?;

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<Removal>,
    ) -> laravel::Result<Redirect> {
        super::withdraw(&workspace, id).await?;
        inertia::flash("toast", "Lembur dibatalkan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod overtime_decisions {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::overtime::delivery::http::requests::DecisionForm;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<DecisionForm>,
    ) -> laravel::Result<Redirect> {
        super::answer(&workspace, id, &form).await?;
        inertia::flash("toast", if form.approved { "Disetujui." } else { "Ditolak." })?;

        Ok(Redirect::back().status(303))
    }
}

pub mod overtime_rules {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::overtime::delivery::http::requests::RulesForm;
    use crate::domains::overtime::{OvertimeRules, ports, request_overtime};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(workspace: Workspace, Valid(form): Valid<RulesForm>) -> laravel::Result<Redirect> {
        let rules = OvertimeRules {
            exempt_from_level: form.exempt_from_level,
        };
        request_overtime::save_rules(&ports(), &workspace.tenant, &workspace.user, rules).await?;
        inertia::flash("toast", "Aturan lembur disimpan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod api_overtime_requests {
    use laravel::axum::http::HeaderMap;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::overtime::delivery::http::requests::RequestForm;
    use crate::domains::overtime::{ports, request_overtime};
    use crate::shared::auth::access::permission;
    use crate::shared::errors::api_data;
    use crate::shared::events::idempotency::{done, guarded};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Response> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let ports = ports();
        let scope = workspace.scope();
        let me = super::me(&ports, &workspace).await?;
        let (from, to) = super::listed()?;
        let (requests, exempt) = match &me {
            Some(person) => {
                let lines = request_overtime::lines(&ports, scope, Some(person.id), from, to).await?;
                (
                    super::line_views(&ports, scope, lines).await?,
                    request_overtime::is_exempt(&ports, scope, person).await?,
                )
            }
            None => (Vec::new(), false),
        };

        Ok(api_data(
            json!({ "linked": me.is_some(), "exempt": exempt, "requests": requests }),
        ))
    }

    pub async fn store(
        workspace: Workspace,
        headers: HeaderMap,
        Valid(form): Valid<RequestForm>,
    ) -> laravel::Result<Response> {
        let asked = format!(
            "POST /overtime/requests {} {} {} {:?}",
            form.work_date, form.starts, form.ends, form.reason
        );

        guarded(
            &workspace.tenant,
            &workspace.user.sub,
            &headers,
            &asked,
            &[],
            async || {
                let ports = ports();
                let scope = workspace.scope();
                let asking = super::asked(form)?;
                let made = match request_overtime::request(&ports, &workspace.tenant, &workspace.user, asking).await? {
                    Ok(made) => made,
                    Err(refusal) => return Err(super::refuse(refusal).expect_err("a refusal is an error")),
                };
                let lines =
                    request_overtime::lines(&ports, scope, Some(made.employee_id), made.work_date, made.work_date)
                        .await?;
                let line = lines.into_iter().filter(|line| line.request.id == made.id).collect();
                let mut views = super::line_views(&ports, scope, line).await?;

                Ok(done(201, views.pop()))
            },
        )
        .await
    }

    pub async fn destroy(
        workspace: Workspace,
        headers: HeaderMap,
        Params(id): Params<u64>,
    ) -> laravel::Result<Response> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let asked = format!("DELETE /overtime/requests/{id}");

        guarded(
            &workspace.tenant,
            &workspace.user.sub,
            &headers,
            &asked,
            &[],
            async || {
                super::withdraw(&workspace, id).await?;

                Ok(done(200, json!({ "id": id })))
            },
        )
        .await
    }
}

pub mod api_overtime_decisions {
    use laravel::axum::http::HeaderMap;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::overtime::delivery::http::requests::DecisionForm;
    use crate::shared::events::idempotency::{done, guarded};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        headers: HeaderMap,
        Params(id): Params<u64>,
        Valid(form): Valid<DecisionForm>,
    ) -> laravel::Result<Response> {
        let asked = format!(
            "PUT /overtime/requests/{id}/decision {} {} {:?}",
            form.approved, form.level, form.note
        );

        guarded(
            &workspace.tenant,
            &workspace.user.sub,
            &headers,
            &asked,
            &[],
            async || {
                super::answer(&workspace, id, &form).await?;

                Ok(done(200, json!({ "id": id, "approved": form.approved })))
            },
        )
        .await
    }
}
