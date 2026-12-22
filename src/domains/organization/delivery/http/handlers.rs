//! Departments, positions and, in later modules, who reports to whom.

use laravel::validation::invalid;

use crate::domains::organization::{
    AnnouncementRefusal, DelegationRefusal, LineRefusal, StructureRefusal, manage_delegations, manage_reporting, ports,
    read_announcements,
};
use crate::shared::tenancy::branch_access;
use crate::shared::tenancy::workspace::Workspace;

/// Says on the form why the structure would not take it.
fn refuse(refusal: StructureRefusal) -> laravel::Result<()> {
    match refusal {
        StructureRefusal::NotFound => laravel::abort_unless(false, 404),
        StructureRefusal::CodeTaken => invalid!(code => "Kode ini sudah dipakai."),
        // A department has a name and a position a title; each form shows its own.
        StructureRefusal::NameTaken => invalid!(
            name => "Nama ini sudah dipakai.",
            title => "Nama ini sudah dipakai."
        ),
        StructureRefusal::ParentUnknown => invalid!(parent_id => "Departemen induk tidak ditemukan."),
        StructureRefusal::ParentLoop => {
            invalid!(parent_id => "Departemen tidak bisa berada di bawah dirinya sendiri.")
        }
        StructureRefusal::HeadUnknown => {
            invalid!(head_employee_id => "Karyawan ini tidak ditemukan atau sudah keluar.")
        }
        StructureRefusal::DepartmentUnknown => invalid!(department_id => "Departemen tidak ditemukan."),
        StructureRefusal::HasDepartments => {
            invalid!(department => "Pindahkan atau arsipkan dulu departemen di bawahnya.")
        }
        StructureRefusal::HasPositions => {
            invalid!(department => "Pindahkan atau arsipkan dulu jabatan di departemen ini.")
        }
        StructureRefusal::HasPeople => invalid!(
            department => "Masih ada karyawan di sini. Pindahkan lewat perubahan kerja lebih dulu.",
            position => "Masih ada karyawan yang memegang jabatan ini. Ubah lewat perubahan kerja lebih dulu."
        ),
    }
}

/// Why a line was not taken, or `None` when there is no such line.
fn line_message(refusal: LineRefusal) -> Option<&'static str> {
    Some(match refusal {
        LineRefusal::NotFound => return None,
        LineRefusal::EmployeeGone => "Karyawan itu tidak ditemukan atau sudah berhenti.",
        LineRefusal::ManagerGone => "Atasan itu tidak ditemukan atau sudah berhenti.",
        LineRefusal::ManagerMissing => "Garis matriks memerlukan atasan.",
        LineRefusal::Itself => "Seseorang tidak bisa menjadi atasannya sendiri.",
        LineRefusal::Cycle => "Susunan ini membuat lingkaran atasan.",
        LineRefusal::Duplicate => "Garis ini sudah berlaku atau sedang menunggu persetujuan.",
        LineRefusal::NotPending => "Usulan ini sudah diputuskan.",
        LineRefusal::OwnProposal => "Usulan Anda sendiri harus diputuskan orang lain.",
        LineRefusal::OwnRecord => "Anda tidak bisa memutuskan atasan Anda sendiri.",
        LineRefusal::NotMatrix => "Garis utama hanya berakhir bila diganti garis baru.",
        LineRefusal::BadPeriod => "Hari terakhir harus setelah garis mulai berlaku.",
    })
}

fn refuse_line(refusal: LineRefusal, field: &str) -> laravel::Result<()> {
    let Some(message) = line_message(refusal) else {
        return laravel::abort_unless(false, 404);
    };

    invalid!(field.to_owned() => message)
}

pub mod api_reporting_lines {
    //! Another system proposing who reports to whom, which waits for a second person like any other.

    use laravel::axum::http::HeaderMap;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::organization::delivery::http::requests::{ApiReportingLineForm, ReportingLineForm};
    use crate::domains::organization::delivery::http::responses::ApiLineView;
    use crate::domains::organization::{manage_reporting, ports};
    use crate::shared::events::correlation_id;
    use crate::shared::events::idempotency::{self, Answer};
    use crate::shared::tenancy::branch_access;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        headers: HeaderMap,
        Valid(form): Valid<ApiReportingLineForm>,
    ) -> laravel::Result<Response> {
        let Some(key) = idempotency::key_of(&headers) else {
            return Ok(idempotency::no_key());
        };
        let line = ReportingLineForm::from(form).line();
        laravel::abort_unless(branch_access::sees(line.employee_id), 404)?;
        let fingerprint =
            idempotency::fingerprint("POST /organization/reporting-lines", format!("{line:?}").as_bytes());

        idempotency::once(&workspace.tenant, &workspace.user.sub, &key, fingerprint, async || {
            let proposed = manage_reporting::propose(&ports(), &workspace.tenant, &workspace.user, line).await?;

            Ok(match proposed {
                Ok(kept) => Answer {
                    status: 201,
                    body: json!({ "data": ApiLineView::from(kept), "correlation_id": correlation_id() }),
                },
                // Proposing looks for no earlier line, so there is nothing for this to miss.
                Err(refusal) => {
                    let message = super::line_message(refusal).unwrap_or("Garis ini tidak bisa diusulkan.");
                    idempotency::refused("manager_id", message)
                }
            })
        })
        .await
    }
}

/// Stops someone limited to branches from touching the line of somebody outside them.
async fn line_in_sight(workspace: &Workspace, line: u64) -> laravel::Result<()> {
    let lines = manage_reporting::lines(&ports(), workspace.scope()).await?;

    laravel::abort_unless(
        lines
            .iter()
            .all(|one| one.id != line || branch_access::sees(one.employee_id)),
        404,
    )
}

fn refuse_delegation(refusal: DelegationRefusal) -> laravel::Result<()> {
    match refusal {
        DelegationRefusal::NotFound => laravel::abort_unless(false, 404),
        DelegationRefusal::Gone => invalid!(delegate_id => "Atasan atau penggantinya sudah tidak bekerja."),
        DelegationRefusal::Itself => invalid!(delegate_id => "Pengganti harus orang lain."),
        DelegationRefusal::BadPeriod => invalid!(ends_on => "Tanggal selesai tidak boleh sebelum mulai."),
        DelegationRefusal::Overlap => invalid!(starts_on => "Sudah ada delegasi pada masa itu."),
    }
}

pub mod organization {
    use laravel::inertia::{self, Page, props};
    use serde_json::json;

    use crate::domains::organization::delivery::http::responses::{
        BranchView, ColleagueView, DepartmentView, PositionView,
    };
    use crate::domains::organization::{manage_structure, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::EMPLOYEES_VIEW).await?;
        let overview = manage_structure::overview(&ports(), workspace.scope()).await?;

        Ok(inertia::render(
            "organization/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                departments => overview.departments.into_iter().map(DepartmentView::of).collect::<Vec<_>>(),
                positions => overview.positions.into_iter().map(PositionView::of).collect::<Vec<_>>(),
                branches => overview.branches.into_iter().map(BranchView::from).collect::<Vec<_>>(),
                people => overview.people.into_iter().map(ColleagueView::from).collect::<Vec<_>>(),
                can => json!({
                    "manage": workspace.can(permission::EMPLOYEES_UPDATE).await? && !workspace.restricted,
                }),
            },
        ))
    }
}

pub mod time_zones {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;
    use laravel::validation::invalid;
    use serde_json::json;

    use crate::domains::organization::delivery::http::requests::TimeZoneForm;
    use crate::domains::organization::{ZoneRefusal, manage_time_zone, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize_company_wide(permission::PERMISSIONS_MANAGE).await?;
        let overview = manage_time_zone::overview(&ports(), workspace.scope()).await?;
        let now = laravel::now().timestamp();

        Ok(inertia::render(
            "organization/TimeZone",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                time_zone => json!({ "name": overview.zone.name(), "label": overview.zone.label(now) }),
                choices => overview.choices,
                fixed_periods => overview.fixed_periods,
                // What the clock says at this moment in each of the two readings, to see the difference.
                now => now.to_string(),
            },
        ))
    }

    pub async fn update(workspace: Workspace, Valid(form): Valid<TimeZoneForm>) -> laravel::Result<Redirect> {
        let changed = manage_time_zone::change(
            &ports(),
            &workspace.tenant,
            &workspace.user,
            form.time_zone.trim(),
            form.knows.unwrap_or(false),
        )
        .await?;
        match changed {
            Err(ZoneRefusal::Unknown) => invalid!(time_zone => "Zona waktu ini tidak dikenal. Pilih dari daftar."),
            Err(ZoneRefusal::PeriodsFixed(count)) => invalid!(
                knows => format!(
                    "{count} periode payroll masih terkunci atau diserahkan dan belum diakui Finance. Centang pernyataan di bawah untuk tetap mengubah zona."
                )
            ),
            Ok(()) => {
                inertia::flash("toast", "Zona waktu disimpan.")?;

                Ok(Redirect::to("/organization/time-zone").status(303))
            }
        }
    }
}

pub mod departments {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::organization::delivery::http::requests::DepartmentForm;
    use crate::domains::organization::{manage_structure, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<DepartmentForm>) -> laravel::Result<Redirect> {
        save(workspace, None, form).await
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<DepartmentForm>,
    ) -> laravel::Result<Redirect> {
        save(workspace, Some(id), form).await
    }

    async fn save(workspace: Workspace, id: Option<u64>, form: DepartmentForm) -> laravel::Result<Redirect> {
        let saved =
            manage_structure::save_department(&ports(), &workspace.tenant, &workspace.user, id, form.details()).await?;
        if let Err(refusal) = saved {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Departemen disimpan.")?;

        Ok(Redirect::to("/organization").status(303))
    }

    pub async fn destroy(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Redirect> {
        workspace.authorize_company_wide(permission::EMPLOYEES_UPDATE).await?;
        let archived = manage_structure::archive_department(&ports(), &workspace.tenant, &workspace.user, id).await?;
        if let Err(refusal) = archived {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Departemen diarsipkan.")?;

        Ok(Redirect::to("/organization").status(303))
    }
}

pub mod positions {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::organization::delivery::http::requests::PositionForm;
    use crate::domains::organization::{manage_structure, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<PositionForm>) -> laravel::Result<Redirect> {
        save(workspace, None, form).await
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<PositionForm>,
    ) -> laravel::Result<Redirect> {
        save(workspace, Some(id), form).await
    }

    async fn save(workspace: Workspace, id: Option<u64>, form: PositionForm) -> laravel::Result<Redirect> {
        let saved =
            manage_structure::save_position(&ports(), &workspace.tenant, &workspace.user, id, form.details()).await?;
        if let Err(refusal) = saved {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Jabatan disimpan.")?;

        Ok(Redirect::to("/organization").status(303))
    }

    pub async fn destroy(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Redirect> {
        workspace.authorize_company_wide(permission::EMPLOYEES_UPDATE).await?;
        let archived = manage_structure::archive_position(&ports(), &workspace.tenant, &workspace.user, id).await?;
        if let Err(refusal) = archived {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Jabatan diarsipkan.")?;

        Ok(Redirect::to("/organization").status(303))
    }
}

pub mod reporting_lines {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::organization::delivery::http::requests::{LineEndForm, ReportingLineForm};
    use crate::domains::organization::{manage_reporting, ports};
    use crate::shared::tenancy::branch_access;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<ReportingLineForm>) -> laravel::Result<Redirect> {
        let line = form.line();
        laravel::abort_unless(branch_access::sees(line.employee_id), 404)?;
        let proposed = manage_reporting::propose(&ports(), &workspace.tenant, &workspace.user, line).await?;
        if let Err(refusal) = proposed {
            super::refuse_line(refusal, "manager_id")?;
        }
        inertia::flash("toast", "Usulan atasan dikirim. Orang lain perlu menyetujuinya.")?;

        Ok(Redirect::back().status(303))
    }

    /// Ends a dotted line.
    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<LineEndForm>,
    ) -> laravel::Result<Redirect> {
        super::line_in_sight(&workspace, id).await?;
        let ended = manage_reporting::end_matrix(
            &ports(),
            &workspace.tenant,
            &workspace.user,
            id,
            form.last_day,
            &form.reason,
        )
        .await?;
        if let Err(refusal) = ended {
            super::refuse_line(refusal, "last_day")?;
        }
        inertia::flash("toast", "Garis matriks diakhiri.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod reporting_line_decisions {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::organization::delivery::http::requests::LineDecisionForm;
    use crate::domains::organization::{manage_reporting, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<LineDecisionForm>,
    ) -> laravel::Result<Redirect> {
        super::line_in_sight(&workspace, id).await?;
        let approve = form.decision == "approve";
        let decided = manage_reporting::decide(
            &ports(),
            &workspace.tenant,
            &workspace.user,
            id,
            approve,
            form.note.as_deref(),
        )
        .await?;
        if let Err(refusal) = decided {
            super::refuse_line(refusal, "decision")?;
        }
        inertia::flash(
            "toast",
            if approve {
                "Atasan disetujui."
            } else {
                "Usulan ditolak."
            },
        )?;

        Ok(Redirect::back().status(303))
    }
}

pub mod delegations {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::organization::delivery::http::requests::DelegationForm;
    use crate::domains::organization::{OrganizationPorts, manage_delegations, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::branch_access;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<DelegationForm>) -> laravel::Result<Redirect> {
        let ports = ports();
        let delegation = form.delegation();
        authorize(&ports, &workspace, delegation.manager_id).await?;
        let added = manage_delegations::add(&ports, &workspace.tenant, &workspace.user, delegation).await?;
        if let Err(refusal) = added {
            super::refuse_delegation(refusal)?;
        }
        inertia::flash("toast", "Delegasi disimpan.")?;

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Redirect> {
        let ports = ports();
        let delegations = manage_delegations::all(&ports, workspace.scope()).await?;
        let Some(delegation) = delegations.iter().find(|one| one.id == id) else {
            return Err(laravel::abort(404));
        };
        authorize(&ports, &workspace, delegation.manager_id).await?;
        if let Err(refusal) = manage_delegations::revoke(&ports, &workspace.tenant, &workspace.user, id).await? {
            super::refuse_delegation(refusal)?;
        }
        inertia::flash("toast", "Delegasi dicabut.")?;

        Ok(Redirect::back().status(303))
    }

    /// HR may arrange anyone's delegation; others only their own.
    async fn authorize(ports: &OrganizationPorts, workspace: &Workspace, manager: u64) -> laravel::Result<()> {
        if workspace.can(permission::EMPLOYEES_UPDATE).await? && branch_access::sees(manager) {
            return Ok(());
        }
        let own = manage_delegations::person_of(ports, workspace.scope(), workspace.user.id).await?;
        laravel::abort_unless(own.is_some_and(|person| person.id == manager), 403)
    }
}

pub mod charts {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::organization::delivery::http::requests::AsOf;
    use crate::domains::organization::delivery::http::responses::{
        ColleagueView, DelegationView, DottedView, LineView, PersonView, PlacedView,
    };
    use crate::domains::organization::{ports, report_organization};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace, Query(asked): Query<AsOf>) -> laravel::Result<Page> {
        workspace.authorize(permission::EMPLOYEES_VIEW).await?;
        let day = asked.date.unwrap_or_else(crate::shared::tenancy::today);
        let chart = report_organization::chart(&ports(), workspace.scope(), day).await?;
        let people: Vec<PlacedView> = chart
            .people
            .into_iter()
            .map(|placed| PlacedView {
                person: PersonView::from(placed.person),
                manager_id: placed.manager_id,
                matrix: placed
                    .matrix
                    .into_iter()
                    .map(|(line_id, manager_id)| DottedView { line_id, manager_id })
                    .collect(),
            })
            .collect();

        Ok(inertia::render(
            "organization/Chart",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                date => day,
                people => people,
                joining => chart.joining.into_iter().map(ColleagueView::from).collect::<Vec<_>>(),
                pending => chart.pending.into_iter().map(LineView::from).collect::<Vec<_>>(),
                delegations => chart.delegations.into_iter().map(DelegationView::from).collect::<Vec<_>>(),
                can => json!({ "manage": workspace.can(permission::EMPLOYEES_UPDATE).await? }),
            },
        ))
    }
}

pub mod reports {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::organization::delivery::http::requests::AsOf;
    use crate::domains::organization::delivery::http::responses::{
        ExceptionView, MatrixView, PersonView, PositionView, RouteView, SpanView,
    };
    use crate::domains::organization::{ports, report_organization};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace, Query(asked): Query<AsOf>) -> laravel::Result<Page> {
        workspace.authorize(permission::EMPLOYEES_VIEW).await?;
        let day = asked.date.unwrap_or_else(crate::shared::tenancy::today);
        let report = report_organization::reports(&ports(), workspace.scope(), day, asked.employee).await?;
        let spans: Vec<SpanView> = report
            .spans
            .into_iter()
            .map(|(manager_id, direct)| SpanView { manager_id, direct })
            .collect();
        let matrix: Vec<MatrixView> = report
            .matrix
            .into_iter()
            .map(|(employee_id, manager_id)| MatrixView {
                employee_id,
                manager_id,
            })
            .collect();
        let exceptions: Vec<ExceptionView> = report
            .exceptions
            .into_iter()
            .map(|(employee_id, problems)| ExceptionView { employee_id, problems })
            .collect();

        Ok(inertia::render(
            "organization/Reports",
            props! {
                date => day,
                people => report.people.into_iter().map(PersonView::from).collect::<Vec<_>>(),
                positions => report.positions.into_iter().map(PositionView::of).collect::<Vec<_>>(),
                spans => spans,
                matrix => matrix,
                exceptions => exceptions,
                outside => report.outside,
                has_lines => report.has_lines,
                route => report.route.map(RouteView::of),
            },
        ))
    }
}

pub mod team {
    use laravel::inertia::{self, Page, props};

    use crate::domains::organization::delivery::http::responses::{
        ColleagueView, DelegationView, MemberView, PersonView,
    };
    use crate::domains::organization::{ports, report_organization};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let day = crate::shared::tenancy::today();
        let team = report_organization::team(&ports(), workspace.scope(), workspace.user.id, day).await?;
        let members: Vec<MemberView> = team
            .members
            .into_iter()
            .map(|member| MemberView {
                person: PersonView::from(member.person),
                kind: member.kind,
                route: member.route,
            })
            .collect();

        Ok(inertia::render(
            "team/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                me => team.me.map(PersonView::from),
                members => members,
                colleagues => team.colleagues.into_iter().map(ColleagueView::from).collect::<Vec<_>>(),
                delegations => team.delegations.into_iter().map(DelegationView::from).collect::<Vec<_>>(),
            },
        ))
    }
}

fn refuse_announcement(refusal: AnnouncementRefusal) -> laravel::Result<()> {
    match refusal {
        AnnouncementRefusal::NotFound => laravel::abort_unless(false, 404),
        AnnouncementRefusal::Withdrawn => invalid!(title => "Pengumuman ini sudah ditarik."),
        AnnouncementRefusal::UnknownBranch => invalid!(branch_id => "Cabang tidak ditemukan."),
        AnnouncementRefusal::UnknownDepartment => invalid!(department => "Departemen tidak ditemukan."),
        AnnouncementRefusal::PublishInPast => invalid!(publish_at => "Waktu terbit harus di masa depan."),
        AnnouncementRefusal::PollLocked => invalid!(poll_question => "Polling yang sudah terbit tidak bisa diubah."),
        AnnouncementRefusal::UnknownOption => invalid!(option => "Pilihan itu tidak ada."),
    }
}

/// What the signed-in person was announced to; `None` when their account has no record here.
async fn announced(workspace: &Workspace) -> laravel::Result<Option<Vec<read_announcements::Mine>>> {
    let ports = ports();
    let scope = workspace.scope();
    let Some(person) = manage_delegations::person_of(&ports, scope, workspace.user.id).await? else {
        return Ok(None);
    };

    Ok(Some(read_announcements::mine(&ports, scope, &person).await?))
}

pub mod announcements {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::organization::delivery::http::requests::AnnouncementForm;
    use crate::domains::organization::delivery::http::responses::{
        AnnouncementView, BranchView, ManagedAnnouncementView,
    };
    use crate::domains::organization::{manage_announcements, manage_structure, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        let manage = workspace.can(permission::ANNOUNCEMENTS_MANAGE).await? && !workspace.restricted;
        if !manage {
            workspace.authorize(permission::SELF_VIEW).await?;
        }
        let ports = ports();
        let scope = workspace.scope();
        let mine = super::announced(&workspace).await?;
        let (mut managed, mut departments, mut branches) = (Vec::new(), Vec::new(), Vec::new());
        if manage {
            managed = manage_announcements::overview(&ports, scope)
                .await?
                .into_iter()
                .map(ManagedAnnouncementView::from)
                .collect();
            let structure = manage_structure::overview(&ports, scope).await?;
            departments = structure
                .departments
                .into_iter()
                .map(|(department, _)| department.name)
                .collect();
            branches = structure.branches.into_iter().map(BranchView::from).collect();
        }

        Ok(inertia::render(
            "announcements/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                linked => mine.is_some(),
                mine => mine
                    .unwrap_or_default()
                    .into_iter()
                    .map(AnnouncementView::from)
                    .collect::<Vec<_>>(),
                managed => managed,
                departments => departments,
                branches => branches,
                can => json!({ "manage": manage }),
            },
        ))
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<AnnouncementForm>) -> laravel::Result<Redirect> {
        save(workspace, None, form).await
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<AnnouncementForm>,
    ) -> laravel::Result<Redirect> {
        save(workspace, Some(id), form).await
    }

    async fn save(workspace: Workspace, id: Option<u64>, form: AnnouncementForm) -> laravel::Result<Redirect> {
        let writing = form.writing().await?;
        let saved = manage_announcements::save(&ports(), &workspace.tenant, &workspace.user, id, writing).await?;
        if let Err(refusal) = saved {
            super::refuse_announcement(refusal)?;
        }
        inertia::flash("toast", "Pengumuman disimpan.")?;

        Ok(Redirect::to("/announcements").status(303))
    }

    /// Withdraws it.
    pub async fn destroy(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Redirect> {
        workspace
            .authorize_company_wide(permission::ANNOUNCEMENTS_MANAGE)
            .await?;
        let taken = manage_announcements::withdraw(&ports(), &workspace.tenant, &workspace.user, id).await?;
        if let Err(refusal) = taken {
            super::refuse_announcement(refusal)?;
        }
        inertia::flash("toast", "Pengumuman ditarik.")?;

        Ok(Redirect::to("/announcements").status(303))
    }
}

pub mod announcement_publications {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::organization::{manage_announcements, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Redirect> {
        workspace
            .authorize_company_wide(permission::ANNOUNCEMENTS_MANAGE)
            .await?;
        let published = manage_announcements::publish(&ports(), &workspace.tenant, &workspace.user, id).await?;
        if let Err(refusal) = published {
            super::refuse_announcement(refusal)?;
        }
        inertia::flash("toast", "Pengumuman diterbitkan.")?;

        Ok(Redirect::to("/announcements").status(303))
    }
}

pub mod announcement_reads {
    use laravel::prelude::*;

    use crate::domains::organization::{ports, read_announcements};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Redirect> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let read = read_announcements::mark_read(&ports(), &workspace.tenant, workspace.user.id, id).await?;
        if let Err(refusal) = read {
            super::refuse_announcement(refusal)?;
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod announcement_votes {
    use laravel::prelude::*;

    use crate::domains::organization::delivery::http::requests::VoteForm;
    use crate::domains::organization::{ports, read_announcements};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<VoteForm>,
    ) -> laravel::Result<Redirect> {
        let choice = form.option as usize;
        let voted = read_announcements::vote(&ports(), &workspace.tenant, workspace.user.id, id, choice).await?;
        if let Err(refusal) = voted {
            super::refuse_announcement(refusal)?;
        }
        laravel::inertia::flash("toast", "Pilihan terkirim.")?;

        Ok(Redirect::back().status(303))
    }
}

/// The file of an announcement, for the web and the API alike.
pub mod announcement_attachments {
    use laravel::http::{Download, header};
    use laravel::prelude::*;

    use crate::domains::organization::{ports, read_announcements};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Response> {
        let keeper = workspace.can(permission::ANNOUNCEMENTS_MANAGE).await? && !workspace.restricted;
        if !keeper {
            workspace.authorize(permission::SELF_VIEW).await?;
        }
        let ports = ports();
        let found = read_announcements::attachment(&ports, &workspace.tenant, workspace.user.id, id, keeper);
        let (name, contents) = found.await?.or_abort(404)?;
        let mut response = Download::new(name, contents).into_response();
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));

        Ok(response)
    }
}

pub mod api_announcement_votes {
    use laravel::axum::http::HeaderMap;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::organization::delivery::http::requests::VoteForm;
    use crate::domains::organization::{ports, read_announcements};
    use crate::shared::events::idempotency::{done, guarded};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        headers: HeaderMap,
        Params(id): Params<u64>,
        Valid(form): Valid<VoteForm>,
    ) -> laravel::Result<Response> {
        let choice = form.option as usize;
        let asked = format!("PUT /announcements/{id}/vote {choice}");

        guarded(
            &workspace.tenant,
            &workspace.user.sub,
            &headers,
            &asked,
            &[],
            async || {
                let ports = ports();
                let voted = read_announcements::vote(&ports, &workspace.tenant, workspace.user.id, id, choice);
                if let Err(refusal) = voted.await? {
                    super::refuse_announcement(refusal)?;
                }

                Ok(done(200, json!({ "id": id })))
            },
        )
        .await
    }
}

pub mod api_announcements {
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::organization::delivery::http::responses::AnnouncementView;
    use crate::shared::auth::access::permission;
    use crate::shared::errors::api_data;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Response> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let mine = super::announced(&workspace).await?;

        Ok(api_data(json!({
            "linked": mine.is_some(),
            "announcements": mine
                .unwrap_or_default()
                .into_iter()
                .map(AnnouncementView::from)
                .collect::<Vec<_>>(),
        })))
    }
}

pub mod api_announcement_reads {
    use laravel::axum::http::HeaderMap;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::organization::{ports, read_announcements};
    use crate::shared::auth::access::permission;
    use crate::shared::events::idempotency::{done, guarded};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        headers: HeaderMap,
        Params(id): Params<u64>,
    ) -> laravel::Result<Response> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let asked = format!("PUT /announcements/{id}/read");

        guarded(
            &workspace.tenant,
            &workspace.user.sub,
            &headers,
            &asked,
            &[],
            async || {
                let read = read_announcements::mark_read(&ports(), &workspace.tenant, workspace.user.id, id).await?;
                if let Err(refusal) = read {
                    super::refuse_announcement(refusal)?;
                }

                Ok(done(200, json!({ "id": id })))
            },
        )
        .await
    }
}
