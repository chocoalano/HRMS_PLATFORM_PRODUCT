//! Leave: one's own balances and requests, and what HR keeps.

use laravel::validation::invalid;

use laravel::time::civil::Date;

use crate::domains::approvals::{Actor, ApprovalRefusal, Reply, Subject, run_approvals};
use crate::domains::leave::delivery::http::requests::DecisionForm;
use crate::domains::leave::delivery::http::responses::{MyCollectiveView, RequestView, TypeView};
use crate::domains::leave::request_leave::Refused;
use crate::domains::leave::{
    Ineligible, LeaveRefusal, LeaveRequest, Ports, collective_leave, keep_leave, ports, request_leave, team_calendar,
};
use crate::domains::organization::{Person, manage_delegations};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::TenantScope;
use crate::shared::tenancy::workspace::Workspace;

async fn actor(ports: &impl Ports, workspace: &Workspace) -> laravel::Result<Actor> {
    let me = manage_delegations::person_of(ports.organization(), workspace.scope(), workspace.user.id).await?;
    let manages = if workspace.can(permission::LEAVE_MANAGE).await? {
        vec![Subject::Leave]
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

/// The types one may ask for, or every one still in use for an account that is nobody's.
async fn offered_types(ports: &impl Ports, scope: TenantScope, me: Option<&Person>) -> laravel::Result<Vec<TypeView>> {
    Ok(keep_leave::types(ports, scope)
        .await?
        .into_iter()
        .filter(|kind| me.map_or(!kind.archived, |person| request_leave::offered(kind, person)))
        .map(TypeView::from)
        .collect())
}

/// Requests with the name of their type and how far approval is.
async fn request_views(
    ports: &impl Ports,
    scope: TenantScope,
    requests: Vec<LeaveRequest>,
) -> laravel::Result<Vec<RequestView>> {
    let types = keep_leave::types(ports, scope).await?;
    let ids: Vec<u64> = requests.iter().map(|one| one.id).collect();
    let approvals = run_approvals::of(ports.approvals(), scope, Subject::Leave, &ids).await?;

    Ok(requests
        .into_iter()
        .map(|one| {
            let name = types
                .iter()
                .find(|kind| kind.id == one.leave_type_id)
                .map(|kind| kind.details.name.clone())
                .unwrap_or_default();

            RequestView::of(one, name, &approvals)
        })
        .collect())
}

/// The collective days still ahead, as one person is told of them.
async fn collective_ahead(
    ports: &impl Ports,
    scope: TenantScope,
    person_id: u64,
) -> laravel::Result<Vec<MyCollectiveView>> {
    let now = crate::shared::tenancy::today();

    Ok(collective_leave::recent(ports, scope)
        .await?
        .into_iter()
        .filter(|one| one.day >= now)
        .map(|one| MyCollectiveView {
            working: !one.takes(person_id),
            day: one.day.to_string(),
            name: one.name,
        })
        .collect())
}

/// The month asked for (`YYYY-MM`, or this one), and who of those the viewer may see is away in it.
async fn calendar_month(
    ports: &impl Ports,
    workspace: &Workspace,
    month: Option<String>,
) -> laravel::Result<(Date, bool, team_calendar::Month)> {
    let first: Date = month
        .and_then(|month| format!("{month}-01").parse().ok())
        .unwrap_or_else(|| crate::shared::tenancy::today().first_of_month());
    let viewer = me(ports, workspace).await?.map(|person| person.id);
    let sees_all = workspace.can(permission::LEAVE_MANAGE).await?;
    let found = team_calendar::month(ports, workspace.scope(), viewer, sees_all, first, first.last_of_month()).await?;

    Ok((first, sees_all, found))
}

async fn withdraw(workspace: &Workspace, id: u64) -> laravel::Result<()> {
    let ports = ports();
    let actor = actor(&ports, workspace).await?;
    if let Err(refusal) = request_leave::cancel(&ports, &workspace.tenant, &workspace.user, &actor, id).await? {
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

    match request_leave::decide(&ports, &workspace.tenant, &workspace.user, &actor, id, reply).await? {
        Err(Refused::Leave(refusal)) => refuse(refusal),
        Err(Refused::Approval(refusal)) => refuse_answer(refusal),
        Ok(()) => Ok(()),
    }
}

/// The refusal as a message under the field that can put it right.
fn refuse(refusal: LeaveRefusal) -> laravel::Result<()> {
    match refusal {
        LeaveRefusal::NoRecord => {
            invalid!(leave_type_id => "Akun Anda belum terhubung ke data karyawan yang aktif. Hubungi HR.")
        }
        LeaveRefusal::UnknownType => invalid!(leave_type_id => "Jenis cuti itu tidak ada."),
        LeaveRefusal::UnknownEmployee => {
            invalid!(employee_ids => "Ada karyawan yang tidak ditemukan atau sudah berhenti.")
        }
        LeaveRefusal::UnknownRequest => invalid!(request => "Pengajuan itu tidak ada."),
        LeaveRefusal::NameTaken => invalid!(name => "Nama jenis cuti ini sudah dipakai."),
        LeaveRefusal::BadRange => {
            invalid!(ends_on => "Tanggal selesai tidak boleh sebelum tanggal mulai, dan paling lama setahun.")
        }
        LeaveRefusal::NoWorkingDays => invalid!(starts_on => "Tidak ada hari kerja di tanggal yang dipilih."),
        LeaveRefusal::Ineligible(why) => {
            let message = match why {
                Ineligible::NoJoinDate => "Tanggal masuk Anda belum diisi HR, jadi cuti ini belum bisa diajukan.",
                Ineligible::TooNew => "Masa kerja Anda belum cukup untuk jenis cuti ini.",
                Ineligible::Employment => "Jenis cuti ini tidak berlaku untuk status kerja Anda.",
            };
            invalid!(leave_type_id => message)
        }
        LeaveRefusal::TooLong(max) => {
            invalid!(ends_on => format!("Jenis cuti ini paling banyak {max} hari kerja sekali ajukan."))
        }
        LeaveRefusal::Overlaps => {
            invalid!(starts_on => "Sudah ada pengajuan cuti di salah satu tanggal itu.")
        }
        LeaveRefusal::Insufficient(left) => {
            invalid!(ends_on => format!("Saldo tidak cukup. Yang masih bisa diajukan {left} hari."))
        }
        LeaveRefusal::AttachmentRequired => {
            invalid!(attachment => "Jenis cuti ini wajib disertai surat, misalnya surat dokter.")
        }
        LeaveRefusal::NoBalance => invalid!(leave_type_id => "Jenis cuti ini tidak memakai saldo."),
        LeaveRefusal::NoHalfDay => invalid!(portion => "Jenis cuti ini hanya bisa diajukan sehari penuh."),
        LeaveRefusal::HalfDayRange => invalid!(ends_on => "Setengah hari hanya untuk satu tanggal."),
        LeaveRefusal::DayTaken => invalid!(day => "Tanggal itu sudah menjadi cuti bersama."),
        LeaveRefusal::NotHalves => {
            invalid!(days => "Isi kelipatan setengah hari, misalnya 1 atau 1,5.")
        }
        LeaveRefusal::NothingToGrant => invalid!(days => "Jumlah hari tidak boleh nol."),
        LeaveRefusal::NoteRequired => invalid!(note => "Pengurangan saldo wajib diberi catatan."),
        LeaveRefusal::NotPending => invalid!(request => "Pengajuan ini sudah diputuskan atau dibatalkan."),
        LeaveRefusal::NotTheirs => invalid!(request => "Anda tidak bisa membatalkan pengajuan ini."),
        LeaveRefusal::TooOld => invalid!(starts_on => "Cuti paling lambat diajukan 30 hari setelah tanggal mulainya."),
        LeaveRefusal::PeriodClosed => {
            invalid!(
                starts_on => "Periode payroll untuk tanggal itu sudah dikunci, jadi cuti tanpa upah tidak bisa diajukan lagi. Hubungi HR atau bagian payroll."
            )
        }
        LeaveRefusal::ClosedDecision => {
            invalid!(
                decision => "Periode payroll untuk tanggal itu sudah dikunci. Tolak pengajuannya, atau minta bagian payroll membuka kembali periode itu lebih dulu."
            )
        }
        LeaveRefusal::ClosedVoid => {
            invalid!(
                request => "Periode payroll untuk tanggal itu sudah dikunci, jadi cuti tanpa upah yang sudah disetujui tidak bisa dibatalkan. Buka kembali periodenya lebih dulu."
            )
        }
        LeaveRefusal::Departed => {
            invalid!(decision => "Karyawan ini sudah tidak aktif pada tanggal itu. Tolak pengajuannya.")
        }
        LeaveRefusal::Short(left) => {
            invalid!(decision => format!("Saldonya tinggal {left} hari. Tolak pengajuan ini, atau tambah saldonya."))
        }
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

pub mod time_off {
    use laravel::inertia::{self, Page, props};

    use crate::domains::leave::delivery::http::responses::BalanceView;
    use crate::domains::leave::{ports, request_leave};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let ports = ports();
        let scope = workspace.scope();
        let me = super::me(&ports, &workspace).await?;
        let (balances, requests, collective) = match &me {
            Some(person) => (
                request_leave::balances(&ports, scope, person).await?,
                request_leave::mine(&ports, scope, person.id).await?,
                super::collective_ahead(&ports, scope, person.id).await?,
            ),
            None => (Vec::new(), Vec::new(), Vec::new()),
        };

        Ok(inertia::render(
            "time-off/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                linked => me.is_some(),
                types => super::offered_types(&ports, scope, me.as_ref()).await?,
                balances => balances.into_iter().map(BalanceView::from).collect::<Vec<_>>(),
                requests => super::request_views(&ports, scope, requests).await?,
                collective_days => collective,
                can => serde_json::json!({ "manage": workspace.can(permission::LEAVE_MANAGE).await? }),
            },
        ))
    }
}

pub mod time_off_calendar {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::leave::delivery::http::requests::CalendarQuery;
    use crate::domains::leave::delivery::http::responses::{DayView, MemberView};
    use crate::domains::leave::ports;
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace, Query(query): Query<CalendarQuery>) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let (first, sees_all, month) = super::calendar_month(&ports(), &workspace, query.month).await?;

        Ok(inertia::render(
            "time-off-calendar/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                month => first.strftime("%Y-%m").to_string(),
                sees_all => sees_all,
                days => month.days.into_iter().map(DayView::from).collect::<Vec<_>>(),
                members => month.members.into_iter().map(MemberView::from).collect::<Vec<_>>(),
            },
        ))
    }
}

pub mod time_off_requests {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::leave::delivery::http::requests::{Removal, RequestForm};
    use crate::domains::leave::{ports, request_leave};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<RequestForm>) -> laravel::Result<Redirect> {
        let asked = form.command().await?;
        let ports = ports();
        if let Err(refusal) = request_leave::request(&ports, &workspace.tenant, &workspace.user, asked).await? {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Cuti diajukan.")?;

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<Removal>,
    ) -> laravel::Result<Redirect> {
        super::withdraw(&workspace, id).await?;
        inertia::flash("toast", "Cuti dibatalkan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod time_off_attachments {
    use laravel::http::{Download, header};
    use laravel::prelude::*;

    use crate::domains::leave::{ports, request_leave};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Response> {
        let ports = ports();
        let actor = super::actor(&ports, &workspace).await?;
        let (name, contents) = request_leave::attachment(&ports, &workspace.tenant, &workspace.user, &actor, id)
            .await?
            .or_abort(404)?;
        let mut response = Download::new(name, contents).into_response();
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));

        Ok(response)
    }
}

pub mod time_off_decisions {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::leave::delivery::http::requests::DecisionForm;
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

pub mod time_off_admin {
    use std::collections::HashMap;

    use laravel::inertia::{self, Page, props};
    use laravel::time::ToSpan;

    use crate::domains::leave::delivery::http::responses::{BookView, CollectiveView, PersonView, TypeView};
    use crate::domains::leave::{
        Days, LeaveRepository as _, Ports, collective_leave, keep_leave, ports, report_leave, request_leave,
    };
    use crate::domains::organization::{People as _, Ports as _};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::branch_access;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::LEAVE_MANAGE).await?;
        let ports = ports();
        let scope = workspace.scope();
        let types = keep_leave::types(&ports, scope).await?;
        let mut balances: HashMap<u64, HashMap<u64, Days>> = HashMap::new();
        for entry in ports.leave().ledger(scope, None).await? {
            *balances
                .entry(entry.employee_id)
                .or_default()
                .entry(entry.leave_type_id)
                .or_default() += entry.days;
        }
        let people: Vec<PersonView> = ports
            .organization()
            .people()
            .all(scope)
            .await?
            .into_iter()
            .filter(|person| person.here() && branch_access::sees(person.id))
            .map(|person| PersonView {
                balances: balances.remove(&person.id).unwrap_or_default().into_iter().collect(),
                id: person.id,
                name: person.name,
                number: person.number,
                department: person.department,
            })
            .collect();
        let today = crate::shared::tenancy::today();
        let book = request_leave::book(
            &ports,
            scope,
            today.checked_sub(90.days())?,
            today.checked_add(365.days())?,
        )
        .await?;

        let collective: Vec<CollectiveView> = collective_leave::recent(&ports, scope)
            .await?
            .into_iter()
            .map(CollectiveView::from)
            .collect();

        Ok(inertia::render(
            "time-off-admin/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                report => report_leave::run(&ports, scope).await?,
                types => types
                    .into_iter()
                    .filter(|kind| !kind.archived)
                    .map(TypeView::from)
                    .collect::<Vec<_>>(),
                people => people,
                collective_days => collective,
                requests => book.into_iter().map(BookView::from).collect::<Vec<_>>(),
            },
        ))
    }
}

pub mod time_off_types {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::leave::delivery::http::requests::{DefaultsForm, KeeperRemoval, TypeForm};
    use crate::domains::leave::{accrue_leave, keep_leave, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<TypeForm>) -> laravel::Result<Redirect> {
        save(workspace, None, form).await
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<TypeForm>,
    ) -> laravel::Result<Redirect> {
        save(workspace, Some(id), form).await
    }

    async fn save(workspace: Workspace, id: Option<u64>, form: TypeForm) -> laravel::Result<Redirect> {
        let ports = ports();
        let from_next = form.from_next.unwrap_or(false);
        let details = form.details();
        let saved = keep_leave::save_type(&ports, &workspace.tenant, &workspace.user, id, details, from_next).await?;
        match saved {
            // What the new terms already owe arrives now, not only with tonight's run.
            Ok(()) => {
                accrue_leave::run(&ports, &workspace.tenant, Some(&workspace.user)).await?;
            }
            Err(refusal) => super::refuse(refusal)?,
        }
        inertia::flash("toast", "Jenis cuti disimpan.")?;

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<KeeperRemoval>,
    ) -> laravel::Result<Redirect> {
        let archived = keep_leave::archive_type(&ports(), &workspace.tenant, &workspace.user, id).await?;
        if let Err(refusal) = archived {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Jenis cuti diarsipkan.")?;

        Ok(Redirect::back().status(303))
    }

    pub mod defaults {
        use laravel::inertia;
        use laravel::prelude::*;

        use super::DefaultsForm;
        use crate::domains::leave::{keep_leave, ports};
        use crate::shared::tenancy::workspace::Workspace;

        pub async fn store(workspace: Workspace, Valid(_): Valid<DefaultsForm>) -> laravel::Result<Redirect> {
            let added = keep_leave::use_defaults(&ports(), &workspace.tenant, &workspace.user).await?;
            inertia::flash(
                "toast",
                format!("{added} jenis cuti dasar ditambahkan. Periksa sebelum dipakai."),
            )?;

            Ok(Redirect::back().status(303))
        }
    }
}

pub mod time_off_collective_days {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::leave::delivery::http::requests::{CollectiveForm, KeeperRemoval};
    use crate::domains::leave::{collective_leave, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<CollectiveForm>) -> laravel::Result<Redirect> {
        let asked = form.command();
        match collective_leave::declare(&ports(), &workspace.tenant, &workspace.user, asked).await? {
            Ok(deducted) => {
                inertia::flash(
                    "toast",
                    format!("Cuti bersama disimpan. Saldo {deducted} karyawan dipotong."),
                )?;
            }
            Err(refusal) => super::refuse(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<KeeperRemoval>,
    ) -> laravel::Result<Redirect> {
        let withdrawn = collective_leave::withdraw(&ports(), &workspace.tenant, &workspace.user, id).await?;
        if let Err(refusal) = withdrawn {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Cuti bersama dibatalkan. Saldo yang dipotong dikembalikan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod time_off_grants {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::leave::delivery::http::requests::GrantForm;
    use crate::domains::leave::{LeaveRefusal, keep_leave, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<GrantForm>) -> laravel::Result<Redirect> {
        let granted = match form.command() {
            Some(asked) => keep_leave::grant(&ports(), &workspace.tenant, &workspace.user, asked).await?,
            None => Err(LeaveRefusal::NotHalves),
        };
        let granted = match granted {
            Ok(granted) => granted,
            Err(refusal) => {
                super::refuse(refusal)?;
                return Ok(Redirect::back().status(303));
            }
        };
        let note = match granted.passed_over {
            0 => format!("Saldo {} karyawan diperbarui.", granted.given),
            passed => format!(
                "Saldo {} karyawan diperbarui. {passed} dilewati karena belum berhak.",
                granted.given
            ),
        };
        inertia::flash("toast", note)?;

        Ok(Redirect::back().status(303))
    }
}

pub mod api_time_off_types {
    use laravel::prelude::*;

    use crate::domains::leave::ports;
    use crate::shared::auth::access::permission;
    use crate::shared::errors::api_data;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Response> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let ports = ports();
        let me = super::me(&ports, &workspace).await?;

        Ok(api_data(
            super::offered_types(&ports, workspace.scope(), me.as_ref()).await?,
        ))
    }
}

pub mod api_time_off_balances {
    use laravel::prelude::*;

    use crate::domains::leave::delivery::http::responses::BalanceView;
    use crate::domains::leave::{ports, request_leave};
    use crate::shared::auth::access::permission;
    use crate::shared::errors::api_data;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Response> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let ports = ports();
        let balances = match super::me(&ports, &workspace).await? {
            Some(person) => request_leave::balances(&ports, workspace.scope(), &person).await?,
            None => Vec::new(),
        };

        Ok(api_data(
            balances.into_iter().map(BalanceView::from).collect::<Vec<_>>(),
        ))
    }
}

pub mod api_time_off_requests {
    use laravel::axum::http::HeaderMap;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::leave::delivery::http::requests::RequestForm;
    use crate::domains::leave::{ports, request_leave};
    use crate::shared::auth::access::permission;
    use crate::shared::errors::api_data;
    use crate::shared::events::idempotency::{done, guarded};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Response> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let ports = ports();
        let scope = workspace.scope();
        let requests = match super::me(&ports, &workspace).await? {
            Some(person) => request_leave::mine(&ports, scope, person.id).await?,
            None => Vec::new(),
        };

        Ok(api_data(super::request_views(&ports, scope, requests).await?))
    }

    pub async fn store(
        workspace: Workspace,
        headers: HeaderMap,
        Valid(form): Valid<RequestForm>,
    ) -> laravel::Result<Response> {
        let asking = form.command().await?;
        let asked = format!(
            "POST /time-off/requests {} {} {} {:?} {:?}",
            asking.leave_type_id, asking.starts_on, asking.ends_on, asking.portion, asking.reason
        );
        let file = asking
            .attachment
            .as_ref()
            .map(|one| one.contents.clone())
            .unwrap_or_default();

        guarded(
            &workspace.tenant,
            &workspace.user.sub,
            &headers,
            &asked,
            &file,
            async || {
                let ports = ports();
                let made = match request_leave::request(&ports, &workspace.tenant, &workspace.user, asking).await? {
                    Ok(made) => made,
                    Err(refusal) => return Err(super::refuse(refusal).expect_err("a refusal is an error")),
                };
                let mut views = super::request_views(&ports, workspace.scope(), vec![made]).await?;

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
        let asked = format!("DELETE /time-off/requests/{id}");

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

pub mod api_time_off_decisions {
    use laravel::axum::http::HeaderMap;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::leave::delivery::http::requests::DecisionForm;
    use crate::shared::events::idempotency::{done, guarded};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        headers: HeaderMap,
        Params(id): Params<u64>,
        Valid(form): Valid<DecisionForm>,
    ) -> laravel::Result<Response> {
        let asked = format!(
            "PUT /time-off/requests/{id}/decision {} {} {:?}",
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

pub mod api_time_off_calendar {
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::leave::delivery::http::requests::CalendarQuery;
    use crate::domains::leave::delivery::http::responses::{DayView, MemberView};
    use crate::domains::leave::ports;
    use crate::shared::auth::access::permission;
    use crate::shared::errors::api_data;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace, Query(query): Query<CalendarQuery>) -> laravel::Result<Response> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let (first, sees_all, month) = super::calendar_month(&ports(), &workspace, query.month).await?;

        Ok(api_data(json!({
            "month": first.strftime("%Y-%m").to_string(),
            "sees_all": sees_all,
            "days": month.days.into_iter().map(DayView::from).collect::<Vec<_>>(),
            "members": month.members.into_iter().map(MemberView::from).collect::<Vec<_>>(),
        })))
    }
}

pub mod api_collective_days {
    use laravel::prelude::*;

    use crate::domains::leave::ports;
    use crate::shared::auth::access::permission;
    use crate::shared::errors::api_data;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Response> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let ports = ports();
        let days = match super::me(&ports, &workspace).await? {
            Some(person) => super::collective_ahead(&ports, workspace.scope(), person.id).await?,
            None => Vec::new(),
        };

        Ok(api_data(days))
    }
}
