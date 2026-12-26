//! One module per resource.

use laravel::validation::invalid;

use crate::domains::analytics::delivery::http::requests::ReportRunForm;
use crate::domains::analytics::domain::anomaly::AnomalyRefusal;
use crate::domains::analytics::domain::export::ExportRefusal;
use crate::domains::analytics::domain::governance::AuditRefusal;
use crate::domains::analytics::domain::report::ReportRefusal;
use crate::domains::analytics::domain::run::RunRefusal;
use crate::domains::analytics::{AnalyticsRefusal, RunReport};

/// What a report is saved as: a refusal of the spec is the field's to say, and one of the person's
/// standing is the page's.
fn refuse_report(refusal: ReportRefusal) -> laravel::Result<()> {
    let message = refusal.message();
    match refusal {
        ReportRefusal::NotFound => Err(laravel::abort_with(404, message)),
        ReportRefusal::NotOwner | ReportRefusal::NeedsManage => Err(laravel::abort_with(403, message)),
        ReportRefusal::NameBlank | ReportRefusal::NameTooLong => invalid!(name => message),
        ReportRefusal::Archived => invalid!(report => message),
        _ => invalid!(spec => message),
    }
}

/// Why a preview or a run was not made: what the person may not do is `403`, what is not there `404`,
/// and what they can correct is said beside the field.
fn refuse_run(refusal: RunRefusal) -> laravel::Result<()> {
    let message = refusal.message();
    match refusal {
        RunRefusal::NotFound => Err(laravel::abort_with(404, message)),
        RunRefusal::NotAllowed | RunRefusal::BeyondScope => Err(laravel::abort_with(403, message)),
        RunRefusal::NotQueued => Err(laravel::abort_with(503, message)),
        RunRefusal::Broken => Err(laravel::abort_with(500, message)),
        RunRefusal::BadPeriod => invalid!(period => message),
        RunRefusal::BadFilter(_) => invalid!(filters => message),
        RunRefusal::PurposeTooLong => invalid!(purpose => message),
        _ => invalid!(report => message),
    }
}

/// Why a request for a file, or a decision about one, was not taken.
fn refuse_export(refusal: ExportRefusal) -> laravel::Result<()> {
    let message = refusal.message();
    match refusal {
        ExportRefusal::NotFound => Err(laravel::abort_with(404, message)),
        ExportRefusal::NotAllowed | ExportRefusal::OwnRequest | ExportRefusal::NotApprover => {
            Err(laravel::abort_with(403, message))
        }
        ExportRefusal::PurposeRequired | ExportRefusal::PurposeTooLong => invalid!(purpose => message),
        _ => invalid!(export => message),
    }
}

/// Why a note, a rule of retention or a hold was not kept: what the person may not do is `403`, what is
/// not there `404`, and what they can correct is said beside the field.
fn refuse_audit(refusal: AuditRefusal) -> laravel::Result<()> {
    let message = refusal.message();
    match refusal {
        AuditRefusal::NotAllowed => Err(laravel::abort_with(403, message)),
        AuditRefusal::NotFound => Err(laravel::abort_with(404, message)),
        AuditRefusal::ReasonRequired | AuditRefusal::ReasonTooLong => invalid!(reason => message),
        AuditRefusal::RetentionTooShort | AuditRefusal::RetentionTooLong => invalid!(years => message),
        AuditRefusal::BadScope => invalid!(scope => message),
        AuditRefusal::AlreadyReleased => invalid!(hold => message),
    }
}

/// Why a finding or the report of privileges was not given or decided.
fn refuse_finding(refusal: AnomalyRefusal) -> laravel::Result<()> {
    let message = refusal.message();
    match refusal {
        AnomalyRefusal::NotAllowed => Err(laravel::abort_with(403, message)),
        AnomalyRefusal::NotFound => Err(laravel::abort_with(404, message)),
        AnomalyRefusal::NoteRequired | AnomalyRefusal::NoteTooLong => invalid!(note => message),
        AnomalyRefusal::AlreadyDecided => invalid!(finding => message),
        AnomalyRefusal::BadThreshold => invalid!(threshold => message),
        AnomalyRefusal::BadHours => invalid!(hours => message),
    }
}

/// What the reader may do on the pages of the trail, so that a page offers only that: keeping the trail is
/// a permission of its own, and not for someone limited to branches.
async fn keeper(workspace: &crate::shared::tenancy::workspace::Workspace) -> laravel::Result<serde_json::Value> {
    use crate::shared::auth::access::permission;

    Ok(serde_json::json!({ "manage": workspace.can_company_wide(permission::AUDIT_MANAGE).await? }))
}

/// What the run of a report is asked with: the report in the address, and what narrows it in the form.
fn run_command(report: &str, form: &ReportRunForm) -> laravel::Result<RunReport> {
    let params = match form.params() {
        Ok(params) => params,
        Err(_) => invalid!(filters => "Periode atau filter tidak dapat dibaca."),
    };

    Ok(RunReport {
        report_id: report.to_owned(),
        version: form.version,
        params,
        purpose: form.purpose.clone().filter(|purpose| !purpose.trim().is_empty()),
    })
}

pub mod dashboards {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::analytics::application::services::build_dashboard::{self, Card};
    use crate::domains::analytics::application::services::get_started;
    use crate::domains::analytics::delivery::http::requests::DashboardQuery;
    use crate::domains::analytics::delivery::http::responses::BoardView;
    use crate::domains::analytics::domain::policies::Rights;
    use crate::domains::analytics::{Persona, ports as analytics};
    use crate::domains::employees::{browse_employees, ports};
    use crate::domains::{attendance, organization};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::{self, workspace::Workspace};

    pub async fn show(workspace: Workspace, Query(asked): Query<DashboardQuery>) -> laravel::Result<Page> {
        // Someone who may not see employees gets no figures about them.
        let counts = if workspace.can(permission::EMPLOYEES_VIEW).await? {
            Some(browse_employees::status_counts(&ports(), workspace.scope()).await?)
        } else {
            None
        };

        let rights = Rights {
            manage_permissions: workspace.can(permission::PERMISSIONS_MANAGE).await?,
            add_employees: workspace.can(permission::EMPLOYEES_CREATE).await?,
            change_records: workspace.can(permission::EMPLOYEES_UPDATE).await?,
            manage_attendance: workspace.can(permission::ATTENDANCE_MANAGE).await?,
            own_record: workspace.can(permission::SELF_VIEW).await?,
        };
        let start = get_started::run(
            &ports(),
            &attendance::ports(),
            &organization::ports(),
            workspace.scope(),
            &workspace.user,
            rights,
        )
        .await?;

        // The persona is the view's own unless the person asks for another they are offered.
        let works_with_people =
            workspace.can(permission::EMPLOYEES_VIEW).await? || workspace.can(permission::ANALYTICS_MANAGE).await?;
        let asked = asked.persona.as_deref().and_then(Persona::parse);
        let board = build_dashboard::board(
            &analytics(),
            &workspace.tenant,
            &workspace.user,
            works_with_people,
            asked,
        )
        .await?
        .ok();
        let persona = board.as_ref().and_then(|board| board.persona);
        let (tenant, user) = (workspace.tenant.clone(), workspace.user.clone());

        Ok(inertia::render(
            "Dashboard",
            props! {
                tenant => props! {
                    name => workspace.tenant.name.clone(),
                    slug => workspace.tenant.slug.clone(),
                },
                counts => counts,
                start => start,
                board => board.as_ref().map(BoardView::of),
                can => serde_json::json!({ "manage": workspace.can(permission::ANALYTICS_MANAGE).await? }),
                cards => inertia::defer(async move || -> laravel::Result<Vec<Card>> {
                    let Some(persona) = persona else {
                        return Ok(Vec::new());
                    };
                    tenancy::run(&tenant, async || {
                        match build_dashboard::cards(&analytics(), &tenant, &user, persona).await? {
                            Ok(cards) => Ok(cards),
                            Err(refusal) => Err(laravel::abort_with(403, refusal.message())),
                        }
                    })
                    .await
                }),
            },
        ))
    }
}

pub mod metric_details {
    //! One metric opened: its trend, and how its people divide by branch and by department.

    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::analytics::delivery::http::responses::DetailView;
    use crate::domains::analytics::{AnalyticsRefusal, MetricKey, build_dashboard, definition, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::{self, workspace::Workspace};

    pub async fn show(workspace: Workspace, Params(metric): Params<String>) -> laravel::Result<Page> {
        workspace.authorize(permission::ANALYTICS_VIEW).await?;
        let Some(key) = MetricKey::parse(&metric) else {
            return Err(laravel::abort_with(404, AnalyticsRefusal::UnknownMetric.message()));
        };
        let (tenant, user) = (workspace.tenant.clone(), workspace.user.clone());
        // Whether the person may open it is settled before the page is drawn: the card behind it is the
        // deferred part, and what is not theirs to see is refused, not shown empty.
        match build_dashboard::opens(&ports(), &tenant, &user, key).await? {
            Ok(_) => {}
            Err(AnalyticsRefusal::NotCertified) => {
                return Err(laravel::abort_with(404, AnalyticsRefusal::NotCertified.message()));
            }
            Err(refusal) => return Err(laravel::abort_with(403, refusal.message())),
        }

        Ok(inertia::render(
            "analytics/metrics/Show",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                metric => definition(key),
                detail => inertia::defer(async move || -> laravel::Result<DetailView> {
                    tenancy::run(&tenant, async || {
                        match build_dashboard::detail(&ports(), &tenant, &user, key).await? {
                            Ok(detail) => Ok(DetailView::of(detail)),
                            Err(refusal) => Err(laravel::abort_with(403, refusal.message())),
                        }
                    })
                    .await
                }),
            },
        ))
    }
}

/// Why a certification or an owner was not taken: what the person may not do is `403`, what is not
/// there `404`, and what they can correct is said beside the field.
fn refuse_catalog(refusal: AnalyticsRefusal) -> laravel::Result<()> {
    let message = refusal.message();
    match refusal {
        AnalyticsRefusal::UnknownMetric => Err(laravel::abort_with(404, message)),
        AnalyticsRefusal::NotAllowed => Err(laravel::abort_with(403, message)),
        AnalyticsRefusal::NeedsOwner | AnalyticsRefusal::OwnerIsCertifier | AnalyticsRefusal::UnknownOwner => {
            invalid!(owner => message)
        }
        AnalyticsRefusal::NeedsValidationNote | AnalyticsRefusal::NoteTooLong => invalid!(validation_note => message),
        _ => invalid!(metric => message),
    }
}

pub mod metric_certifications {
    //! What each metric of the catalog is for this tenant: who answers for it, and whether it was certified.

    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::analytics::delivery::http::requests::CertifyForm;
    use crate::domains::analytics::delivery::http::responses::{CatalogRow, OwnerChoice};
    use crate::domains::analytics::{Certify, manage_catalog, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::{self, workspace::Workspace};

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::ANALYTICS_VIEW).await?;
        let manager = workspace.can(permission::ANALYTICS_MANAGE).await?;
        let owners: Vec<OwnerChoice> = if manager {
            manage_catalog::candidates(&ports(), &workspace.tenant)
                .await?
                .into_iter()
                .map(|(value, label)| OwnerChoice { value, label })
                .collect()
        } else {
            Vec::new()
        };
        let tenant = workspace.tenant.clone();

        Ok(inertia::render(
            "analytics/catalog/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                can => serde_json::json!({ "manage": manager }),
                owners => owners,
                metrics => inertia::defer(async move || -> laravel::Result<Vec<CatalogRow>> {
                    tenancy::run(&tenant, async || {
                        let ports = ports();
                        let entries = manage_catalog::catalog(&ports, crate::shared::tenancy::TenantScope::of(&tenant)).await?;
                        let subs: Vec<String> = entries
                            .iter()
                            .filter_map(|entry| entry.certification.as_ref())
                            .flat_map(|row| [row.owner_sub.clone(), row.certified_by_sub.clone()])
                            .flatten()
                            .collect();
                        let names = manage_catalog::names(&ports, &subs).await?;

                        Ok(entries.iter().map(|entry| CatalogRow::of(entry, &names, manager)).collect())
                    })
                    .await
                }),
            },
        ))
    }

    /// Certifies the metric at the version the code has now.
    pub async fn update(
        workspace: Workspace,
        Params(metric): Params<String>,
        Valid(form): Valid<CertifyForm>,
    ) -> laravel::Result<Redirect> {
        let command = Certify {
            metric,
            validation_note: form.validation_note.clone().unwrap_or_default(),
        };

        match manage_catalog::certify(&ports(), &workspace.tenant, &workspace.user, command).await? {
            Ok(_) => inertia::flash("toast", "Metrik disertifikasi.")?,
            Err(refusal) => super::refuse_catalog(refusal)?,
        }

        Ok(Redirect::to("/analytics/catalog").status(303))
    }
}

pub mod metric_owners {
    //! Who answers for a metric.

    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::analytics::delivery::http::requests::OwnerForm;
    use crate::domains::analytics::{AssignOwner, manage_catalog, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(metric): Params<String>,
        Valid(form): Valid<OwnerForm>,
    ) -> laravel::Result<Redirect> {
        let command = AssignOwner {
            metric,
            owner_sub: form.owner.clone(),
        };

        match manage_catalog::assign_owner(&ports(), &workspace.tenant, &workspace.user, command).await? {
            Ok(_) => inertia::flash("toast", "Pemilik metrik disimpan.")?,
            Err(refusal) => super::refuse_catalog(refusal)?,
        }

        Ok(Redirect::to("/analytics/catalog").status(303))
    }
}

/// What the reader may do on the pages of reports, so that a page offers only that.
async fn rights(workspace: &crate::shared::tenancy::workspace::Workspace) -> laravel::Result<serde_json::Value> {
    use crate::shared::auth::access::permission;

    let export = workspace.can(permission::ANALYTICS_EXPORT).await?;

    Ok(serde_json::json!({
        "manage": workspace.can(permission::ANALYTICS_MANAGE).await?,
        "export": export,
        "approve": export && workspace.can(permission::EMPLOYEES_SENSITIVE).await?,
    }))
}

pub mod reports {
    //! The reports a person composes, and the page that lists what they may open.

    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::analytics::delivery::http::requests::{ReportAction, SaveReportForm};
    use crate::domains::analytics::delivery::http::responses::{
        AwaitingView, OfferView, ReachView, ReportView, RunView,
    };
    use crate::domains::analytics::{SaveReport, export_reports, manage_reports, ports, run_reports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::{self, workspace::Workspace};

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::ANALYTICS_VIEW).await?;
        let offered = manage_reports::offers(&ports(), &workspace.tenant, &workspace.user).await?;
        let (listed, waiting) = (
            (workspace.tenant.clone(), workspace.user.clone()),
            (workspace.tenant.clone(), workspace.user.clone()),
        );

        Ok(inertia::render(
            "analytics/reports/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                can => super::rights(&workspace).await?,
                datasets => OfferView::of(&offered),
                reach => ReachView::of(&offered),
                reports => inertia::defer(async move || -> laravel::Result<Vec<ReportView>> {
                    let (tenant, user) = listed;
                    tenancy::run(&tenant, async || {
                        let found = manage_reports::list(&ports(), &tenant, &user, false).await?;

                        Ok(found.iter().map(|report| ReportView::of(report, &user.sub)).collect())
                    })
                    .await
                }),
                awaiting => inertia::defer(async move || -> laravel::Result<Vec<AwaitingView>> {
                    let (tenant, user) = waiting;
                    tenancy::run(&tenant, async || {
                        let found = export_reports::awaiting(&ports(), &tenant, &user).await?;

                        Ok(found.iter().map(AwaitingView::of).collect())
                    })
                    .await
                }),
            },
        ))
    }

    /// Saves a new private report and opens it.
    pub async fn store(workspace: Workspace, Valid(form): Valid<SaveReportForm>) -> laravel::Result<Redirect> {
        let spec = match form.spec() {
            Ok(spec) => spec,
            Err(_) => laravel::validation::invalid!(spec => "Susunan laporan tidak dapat dibaca."),
        };
        let command = SaveReport {
            id: None,
            name: form.name.clone(),
            spec,
        };

        match manage_reports::save(&ports(), &workspace.tenant, &workspace.user, command).await? {
            Ok(report) => {
                inertia::flash("toast", "Laporan disimpan.")?;
                Ok(Redirect::to(format!("/analytics/reports/{}", report.definition.public_id)).status(303))
            }
            Err(refusal) => {
                super::refuse_report(refusal)?;
                Ok(Redirect::back().status(303))
            }
        }
    }

    pub async fn show(workspace: Workspace, Params(id): Params<String>) -> laravel::Result<Page> {
        workspace.authorize(permission::ANALYTICS_VIEW).await?;
        let report = match manage_reports::open(&ports(), &workspace.tenant, &workspace.user, &id).await? {
            Ok(report) => report,
            Err(refusal) => return Err(laravel::abort_with(404, refusal.message())),
        };
        let offered = manage_reports::offers(&ports(), &workspace.tenant, &workspace.user).await?;
        let (tenant, user) = (workspace.tenant.clone(), workspace.user.clone());

        Ok(inertia::render(
            "analytics/reports/Show",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                can => super::rights(&workspace).await?,
                report => ReportView::of(&report, &workspace.user.sub),
                datasets => OfferView::of(&offered),
                reach => ReachView::of(&offered),
                runs => inertia::defer(async move || -> laravel::Result<Vec<RunView>> {
                    tenancy::run(&tenant, async || {
                        let found = run_reports::history(&ports(), &tenant, &user, &id).await?;
                        let runs = found.unwrap_or_default();

                        Ok(runs.iter().map(|run| RunView::of(run, &id)).collect())
                    })
                    .await
                }),
            },
        ))
    }

    /// Saves what the person changed as the next version of the report.
    pub async fn update(
        workspace: Workspace,
        Params(id): Params<String>,
        Valid(form): Valid<SaveReportForm>,
    ) -> laravel::Result<Redirect> {
        let spec = match form.spec() {
            Ok(spec) => spec,
            Err(_) => laravel::validation::invalid!(spec => "Susunan laporan tidak dapat dibaca."),
        };
        let command = SaveReport {
            id: Some(id.clone()),
            name: form.name.clone(),
            spec,
        };

        match manage_reports::save(&ports(), &workspace.tenant, &workspace.user, command).await? {
            Ok(_) => inertia::flash("toast", "Laporan disimpan.")?,
            Err(refusal) => super::refuse_report(refusal)?,
        }

        Ok(Redirect::to(format!("/analytics/reports/{id}")).status(303))
    }

    /// Puts the report away.
    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<String>,
        Valid(_): Valid<ReportAction>,
    ) -> laravel::Result<Redirect> {
        match manage_reports::archive(&ports(), &workspace.tenant, &workspace.user, &id).await? {
            Ok(_) => inertia::flash("toast", "Laporan diarsipkan.")?,
            Err(refusal) => super::refuse_report(refusal)?,
        }

        Ok(Redirect::to("/analytics/reports").status(303))
    }
}

pub mod report_shares {
    //! Whether a report is the person's alone or everyone's to open.

    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::analytics::delivery::http::requests::ShareReportForm;
    use crate::domains::analytics::{manage_reports, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<String>,
        Valid(form): Valid<ShareReportForm>,
    ) -> laravel::Result<Redirect> {
        let Some(visibility) = form.visibility() else {
            laravel::validation::invalid!(visibility => "Pilih pribadi atau dibagikan.");
        };

        match manage_reports::share(&ports(), &workspace.tenant, &workspace.user, &id, visibility).await? {
            Ok(_) => inertia::flash("toast", "Pembagian laporan diperbarui.")?,
            Err(refusal) => super::refuse_report(refusal)?,
        }

        Ok(Redirect::to(format!("/analytics/reports/{id}")).status(303))
    }
}

pub mod report_previews {
    //! The first rows of a report, now. They come back once, as flash, and are not kept by the page.

    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::analytics::delivery::http::requests::ReportRunForm;
    use crate::domains::analytics::delivery::http::responses::PreviewView;
    use crate::domains::analytics::{ports, run_reports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(report): Params<String>,
        Valid(form): Valid<ReportRunForm>,
    ) -> laravel::Result<Redirect> {
        let command = super::run_command(&report, &form)?;

        match run_reports::preview(&ports(), &workspace.tenant, &workspace.user, command).await? {
            Ok(previewed) => {
                let shown = serde_json::to_value(PreviewView::of(&previewed))
                    .map_err(|error| laravel::Error::msg(error.to_string()))?;
                inertia::flash("report_preview", shown)?;
            }
            Err(refusal) => super::refuse_run(refusal)?,
        }

        Ok(Redirect::to(format!("/analytics/reports/{report}")).status(303))
    }
}

pub mod report_runs {
    //! The runs of a report: ask for one, and see how it goes.

    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::analytics::delivery::http::requests::ReportRunForm;
    use crate::domains::analytics::delivery::http::responses::{ExportView, ReportView, RunView};
    use crate::domains::analytics::{export_reports, manage_settings, ports, run_reports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::{self, workspace::Workspace};

    /// Hands the run to a job and opens the page that follows it.
    pub async fn store(
        workspace: Workspace,
        Params(report): Params<String>,
        Valid(form): Valid<ReportRunForm>,
    ) -> laravel::Result<Redirect> {
        let command = super::run_command(&report, &form)?;

        match run_reports::enqueue(&ports(), &workspace.tenant, &workspace.user, command).await? {
            Ok(run) => {
                inertia::flash("toast", "Run diantre. Statusnya diperbarui di halaman ini.")?;
                Ok(Redirect::to(format!("/analytics/runs/{}", run.public_id)).status(303))
            }
            Err(refusal) => {
                super::refuse_run(refusal)?;
                Ok(Redirect::back().status(303))
            }
        }
    }

    pub async fn show(workspace: Workspace, Params(id): Params<String>) -> laravel::Result<Page> {
        workspace.authorize(permission::ANALYTICS_VIEW).await?;
        let (run, report) = match run_reports::open(&ports(), &workspace.tenant, &workspace.user, &id).await? {
            Ok(found) => found,
            Err(refusal) => return Err(laravel::abort_with(404, refusal.message())),
        };
        let report_id = report.definition.public_id.clone();
        let settings = manage_settings::settings(&ports(), workspace.scope()).await?;
        let (tenant, user) = (workspace.tenant.clone(), workspace.user.clone());
        let (run_id, for_report) = (run.public_id.clone(), report_id.clone());

        Ok(inertia::render(
            "analytics/runs/Show",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                can => super::rights(&workspace).await?,
                confidential_needs_approval => settings.confidential_needs_approval,
                run => RunView::of(&run, &report_id),
                report => ReportView::of(&report, &workspace.user.sub),
                exports => inertia::defer(async move || -> laravel::Result<Vec<ExportView>> {
                    tenancy::run(&tenant, async || {
                        let now = laravel::now().timestamp();
                        let found = export_reports::for_run(&ports(), &tenant, &user, &run_id).await?;

                        Ok(found
                            .iter()
                            .map(|grant| ExportView::of(grant, &for_report, &run_id, now))
                            .collect())
                    })
                    .await
                }),
            },
        ))
    }
}

pub mod report_exports {
    //! The file of a run: asked for by the one who ran it, and decided by another where the class says so.

    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::analytics::delivery::http::requests::{ExportAskForm, ExportRulingForm};
    use crate::domains::analytics::{DecideExport, RequestExport, export_reports, ports};
    use crate::shared::tenancy::workspace::Workspace;

    /// Asks for the file, and says where the person stands: waiting, or ready to take.
    pub async fn store(
        workspace: Workspace,
        Params(run): Params<String>,
        Valid(form): Valid<ExportAskForm>,
    ) -> laravel::Result<Redirect> {
        let Some(report) = export_reports::report_of(&ports(), &workspace.tenant, &run).await? else {
            return Err(laravel::abort_with(404, "Run tidak ditemukan."));
        };
        let Some(format) = form.format() else {
            laravel::validation::invalid!(format => "Pilih csv, xlsx, atau pdf.");
        };
        let command = RequestExport {
            report_id: report,
            run_id: run.clone(),
            purpose: form.purpose.clone(),
            format,
        };

        match export_reports::request(&ports(), &workspace.tenant, &workspace.user, command).await? {
            Ok(grant) if grant.expires_at.is_some() => {
                inertia::flash("toast", "Berkas siap diunduh sekali, dalam 24 jam.")?;
            }
            Ok(_) => inertia::flash(
                "toast",
                "Permintaan dikirim. Berkas bisa diunduh setelah orang lain menyetujuinya.",
            )?,
            Err(refusal) => super::refuse_export(refusal)?,
        }

        Ok(Redirect::to(format!("/analytics/runs/{run}")).status(303))
    }

    /// Approves, rejects or takes back a request.
    pub async fn update(
        workspace: Workspace,
        Params((run, export)): Params<(String, u64)>,
        Valid(form): Valid<ExportRulingForm>,
    ) -> laravel::Result<Redirect> {
        let Some(report) = export_reports::report_of(&ports(), &workspace.tenant, &run).await? else {
            return Err(laravel::abort_with(404, "Run tidak ditemukan."));
        };
        let Some(ruling) = form.ruling() else {
            laravel::validation::invalid!(decision => "Pilih setujui, tolak, atau cabut.");
        };
        let command = DecideExport {
            report_id: report,
            run_id: run,
            export_id: export,
            ruling,
        };

        match export_reports::decide(&ports(), &workspace.tenant, &workspace.user, command).await? {
            Ok(_) => inertia::flash("toast", "Keputusan dicatat.")?,
            Err(refusal) => super::refuse_export(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod report_approvals {
    //! Where those who decide about requests for files, and those who keep the trail, decide and take back.
    //! It asks nothing of `analytics.view`: the use case says who may be here, and the decision is still
    //! judged by the one that takes it.

    use laravel::inertia::{self, Page, props};

    use crate::domains::analytics::delivery::http::responses::AwaitingView;
    use crate::domains::analytics::{export_reports, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        let desk = match export_reports::desk(&ports(), &workspace.tenant, &workspace.user).await? {
            Ok(desk) => desk,
            Err(refusal) => return Err(laravel::abort_with(403, refusal.message())),
        };
        let approve = super::rights(&workspace).await?["approve"].clone();
        let keep = workspace.can_company_wide(permission::AUDIT_MANAGE).await?;

        Ok(inertia::render(
            "analytics/approvals/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                can => serde_json::json!({ "approve": approve, "keep": keep }),
                awaiting => desk.awaiting.iter().map(AwaitingView::of).collect::<Vec<_>>(),
                standing => desk.standing.iter().map(AwaitingView::of).collect::<Vec<_>>(),
            },
        ))
    }
}

pub mod run_files {
    //! The file of a run, once, for the one who asked for it and only while the grant is good.

    use laravel::http::{Download, header};
    use laravel::prelude::*;

    use crate::domains::analytics::domain::export::ExportRefusal;
    use crate::domains::analytics::{TakeExport, export_reports, ports};
    use crate::shared::tenancy::workspace::Workspace;

    #[laravel::query]
    pub struct FileQuery {
        pub export: Option<u64>,
    }

    /// What a refusal to give the file is, as a page says it: not there, not for them, or over.
    fn status_of(refusal: ExportRefusal) -> u16 {
        match refusal {
            ExportRefusal::NotFound => 404,
            ExportRefusal::Expired | ExportRefusal::Spent | ExportRefusal::FileGone => 410,
            ExportRefusal::NotReady | ExportRefusal::AlreadyDecided | ExportRefusal::NotRevocable => 409,
            ExportRefusal::TooManyRows => 422,
            _ => 403,
        }
    }

    pub async fn show(
        workspace: Workspace,
        Params(run): Params<String>,
        Query(asked): Query<FileQuery>,
    ) -> laravel::Result<Response> {
        let (Some(export), Some(report)) = (
            asked.export,
            export_reports::report_of(&ports(), &workspace.tenant, &run).await?,
        ) else {
            return Err(laravel::abort_with(404, "Berkas tidak ditemukan."));
        };
        let command = TakeExport {
            report_id: report,
            run_id: run,
            export_id: export,
        };

        match export_reports::take(&ports(), &workspace.tenant, &workspace.user, command).await? {
            Ok(taken) => {
                let name = format!("laporan-ekspor-{export}.{}", taken.format.as_str());
                let mut response = Download::new(name, taken.bytes)
                    .content_type(taken.format.content_type())
                    .into_response();
                response
                    .headers_mut()
                    .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));

                Ok(response)
            }
            Err(refusal) => Err(laravel::abort_with(status_of(refusal), refusal.message())),
        }
    }
}

pub mod export_logs {
    //! Who asked for, decided about, and took a file with people's data, for those who watch the trail.

    use laravel::inertia::{self, Page, props};

    use crate::domains::analytics::delivery::http::responses::LogView;
    use crate::domains::analytics::{LogQuery, ports, read_export_log};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::{self, workspace::Workspace};

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::AUDIT_VIEW).await?;
        let (tenant, user) = (workspace.tenant.clone(), workspace.user.clone());

        Ok(inertia::render(
            "analytics/exports/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                log => inertia::defer(async move || -> laravel::Result<LogView> {
                    tenancy::run(&tenant, async || {
                        let ports = ports();
                        let log = match read_export_log::read(&ports, &tenant, &user, LogQuery::default()).await? {
                            Ok(log) => log,
                            Err(refusal) => return Err(laravel::abort_with(403, refusal.message())),
                        };
                        let names = read_export_log::names(&ports, &tenant, &log).await?;

                        Ok(LogView::of(&log, &names))
                    })
                    .await
                }),
            },
        ))
    }
}

pub mod api_report_runs {
    //! The runs of a report, for other systems: ask for one, and read how it went.

    use laravel::axum::http::HeaderMap;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::analytics::delivery::http::requests::RunReportForm;
    use crate::domains::analytics::delivery::http::responses::RunView;
    use crate::domains::analytics::domain::run::RunRefusal;
    use crate::domains::analytics::{RunReport, ports, run_reports};
    use crate::shared::auth::access::permission;
    use crate::shared::errors::{api_data, api_error};
    use crate::shared::events::correlation_id;
    use crate::shared::events::idempotency::{Answer, done, guarded};
    use crate::shared::tenancy::workspace::Workspace;

    /// The refusal as the API says it: a missing report or run is `404`, what cannot be asked of the
    /// view is `403`, and the rest is a request to correct.
    fn refused(refusal: &RunRefusal) -> Answer {
        let (status, code) = match refusal {
            RunRefusal::NotFound => (404, "not_found"),
            RunRefusal::NotAllowed | RunRefusal::BeyondScope => (403, "forbidden"),
            RunRefusal::NotCertified => (422, "metric_not_certified"),
            RunRefusal::TooManyRows => (422, "too_many_rows"),
            RunRefusal::NotQueued => (503, "not_queued"),
            RunRefusal::Broken => (500, "run_failed"),
            _ => (422, "validation_failed"),
        };

        Answer {
            status,
            body: json!({
                "error": { "code": code, "message": refusal.message() },
                "correlation_id": correlation_id(),
            }),
        }
    }

    /// `202`: the run is written down and handed to a job; `show` tells how it goes.
    pub async fn store(
        workspace: Workspace,
        headers: HeaderMap,
        Params(report): Params<String>,
        Valid(form): Valid<RunReportForm>,
    ) -> laravel::Result<Response> {
        let asked = format!("POST /reports/{report}/runs {}", form.asked());

        guarded(
            &workspace.tenant,
            &workspace.user.sub,
            &headers,
            &asked,
            &[],
            async || {
                let params = match form.params() {
                    Ok(params) => params,
                    Err(_) => {
                        return Ok(refused(&RunRefusal::BadFilter("period atau filters".to_owned())));
                    }
                };
                let command = RunReport {
                    report_id: report.clone(),
                    version: form.version,
                    params,
                    purpose: form.purpose.clone().filter(|purpose| !purpose.trim().is_empty()),
                };

                match run_reports::enqueue(&ports(), &workspace.tenant, &workspace.user, command).await? {
                    Ok(run) => Ok(done(202, RunView::of(&run, &report))),
                    Err(refusal) => Ok(refused(&refusal)),
                }
            },
        )
        .await
    }

    pub async fn show(
        workspace: Workspace,
        Params((report, run)): Params<(String, String)>,
    ) -> laravel::Result<Response> {
        workspace.authorize(permission::ANALYTICS_VIEW).await?;

        match run_reports::show(&ports(), &workspace.tenant, &workspace.user, &report, &run).await? {
            Ok(found) => Ok(api_data(RunView::of(&found, &report))),
            Err(refusal) => {
                let answer = refused(&refusal);

                Ok(api_error(
                    answer.status,
                    answer.body["error"]["code"].as_str().unwrap_or("not_found"),
                    &refusal.message(),
                ))
            }
        }
    }
}

pub mod api_report_exports {
    //! The file of a run, for other systems: ask for it, have it decided, and take it once.

    use laravel::axum::http::HeaderMap;
    use laravel::http::{Download, header};
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::analytics::delivery::http::requests::{DecideExportForm, RequestExportForm};
    use crate::domains::analytics::delivery::http::responses::ExportView;
    use crate::domains::analytics::domain::export::ExportRefusal;
    use crate::domains::analytics::{DecideExport, RequestExport, TakeExport, export_reports, ports};
    use crate::shared::errors::api_error;
    use crate::shared::events::correlation_id;
    use crate::shared::events::idempotency::{Answer, done, guarded};
    use crate::shared::tenancy::workspace::Workspace;

    /// The refusal as the API says it: a missing export is `404`, what the person may not do is `403`,
    /// what is over is `410`, and the rest is a request to correct.
    fn refused(refusal: &ExportRefusal) -> Answer {
        let (status, code) = match refusal {
            ExportRefusal::NotFound => (404, "not_found"),
            ExportRefusal::NotAllowed | ExportRefusal::OwnRequest | ExportRefusal::NotApprover => (403, "forbidden"),
            ExportRefusal::PermissionLost => (403, "export_permission_lost"),
            ExportRefusal::AccountVoid => (403, "export_account_void"),
            ExportRefusal::NotApproved => (403, "export_not_approved"),
            ExportRefusal::Rejected => (403, "export_rejected"),
            ExportRefusal::Revoked => (403, "export_revoked"),
            ExportRefusal::Expired => (410, "export_expired"),
            ExportRefusal::Spent => (410, "export_spent"),
            ExportRefusal::FileGone => (410, "export_file_gone"),
            ExportRefusal::NotReady => (409, "run_not_ready"),
            ExportRefusal::AlreadyDecided => (409, "already_decided"),
            ExportRefusal::NotRevocable => (409, "not_revocable"),
            ExportRefusal::PurposeRequired | ExportRefusal::PurposeTooLong => (422, "validation_failed"),
            ExportRefusal::TooManyRows => (422, "too_many_rows"),
        };

        Answer {
            status,
            body: json!({
                "error": { "code": code, "message": refusal.message() },
                "correlation_id": correlation_id(),
            }),
        }
    }

    fn view(grant: &crate::domains::analytics::Grant, report: &str, run: &str) -> ExportView {
        ExportView::of(grant, report, run, laravel::now().timestamp())
    }

    /// `201`: the request is written down, and says whether it waits for someone.
    pub async fn store(
        workspace: Workspace,
        headers: HeaderMap,
        Params((report, run)): Params<(String, String)>,
        Valid(form): Valid<RequestExportForm>,
    ) -> laravel::Result<Response> {
        let asked = format!("POST /reports/{report}/runs/{run}/exports {}", form.asked());

        guarded(
            &workspace.tenant,
            &workspace.user.sub,
            &headers,
            &asked,
            &[],
            async || {
                let Some(format) = form.format() else {
                    return Ok(refused(&ExportRefusal::PurposeRequired));
                };
                let command = RequestExport {
                    report_id: report.clone(),
                    run_id: run.clone(),
                    purpose: form.purpose.clone(),
                    format,
                };

                match export_reports::request(&ports(), &workspace.tenant, &workspace.user, command).await? {
                    Ok(grant) => Ok(done(201, view(&grant, &report, &run))),
                    Err(refusal) => Ok(refused(&refusal)),
                }
            },
        )
        .await
    }

    pub async fn update(
        workspace: Workspace,
        headers: HeaderMap,
        Params((report, run, export)): Params<(String, String, u64)>,
        Valid(form): Valid<DecideExportForm>,
    ) -> laravel::Result<Response> {
        let asked = format!("PUT /reports/{report}/runs/{run}/exports/{export} {}", form.decision);

        guarded(
            &workspace.tenant,
            &workspace.user.sub,
            &headers,
            &asked,
            &[],
            async || {
                let Some(ruling) = form.ruling() else {
                    return Ok(refused(&ExportRefusal::NotFound));
                };
                let command = DecideExport {
                    report_id: report.clone(),
                    run_id: run.clone(),
                    export_id: export,
                    ruling,
                };

                match export_reports::decide(&ports(), &workspace.tenant, &workspace.user, command).await? {
                    Ok(grant) => Ok(done(200, view(&grant, &report, &run))),
                    Err(refusal) => Ok(refused(&refusal)),
                }
            },
        )
        .await
    }

    /// The file, once. It is not kept by an idempotency key: the grant is used up by the first call
    /// that is let through, and a second is refused.
    pub async fn show(
        workspace: Workspace,
        Params((report, run, export)): Params<(String, String, u64)>,
    ) -> laravel::Result<Response> {
        let command = TakeExport {
            report_id: report,
            run_id: run,
            export_id: export,
        };

        match export_reports::take(&ports(), &workspace.tenant, &workspace.user, command).await? {
            Ok(taken) => {
                let name = format!("laporan-ekspor-{export}.{}", taken.format.as_str());
                let mut response = Download::new(name, taken.bytes)
                    .content_type(taken.format.content_type())
                    .into_response();
                response
                    .headers_mut()
                    .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));

                Ok(response)
            }
            Err(refusal) => {
                let answer = refused(&refusal);

                Ok(api_error(
                    answer.status,
                    answer.body["error"]["code"].as_str().unwrap_or("not_found"),
                    refusal.message(),
                ))
            }
        }
    }
}

pub mod audit_trails {
    //! The trail, read: a page of it, newest first. Whoever holds `audit.view` reads, and every row is
    //! masked before it leaves.

    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::analytics::delivery::http::requests::TrailQuery;
    use crate::domains::analytics::delivery::http::responses::{PageView, actions, categories, writers_of};
    use crate::domains::analytics::{ports, read_trail};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::{self, workspace::Workspace};

    pub async fn index(workspace: Workspace, Query(asked): Query<TrailQuery>) -> laravel::Result<Page> {
        workspace.authorize(permission::AUDIT_VIEW).await?;
        let filter = asked.filter();
        let problem = filter.is_none().then_some("Penyaring jejak audit tidak sah.");
        let (tenant, user) = (workspace.tenant.clone(), workspace.user.clone());

        Ok(inertia::render(
            "analytics/audit/Trail",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                can => super::keeper(&workspace).await?,
                filters => asked.echo(),
                categories => categories(),
                actions => actions(),
                problem => problem,
                trail => inertia::defer(async move || -> laravel::Result<PageView> {
                    let Some(filter) = filter else {
                        return Ok(PageView::nothing());
                    };
                    tenancy::run(&tenant, async || {
                        let ports = ports();
                        let page = match read_trail::search(&ports, &tenant, &user, filter).await? {
                            Ok(page) => page,
                            Err(refusal) => return Err(laravel::abort_with(403, refusal.message())),
                        };
                        let names = read_trail::names(&ports, &tenant, &writers_of(&page.entries)).await?;

                        Ok(PageView::of(&page, &names))
                    })
                    .await
                }),
            },
        ))
    }
}

pub mod audit_chains {
    //! Everything one correlation id left: its rows of the trail, and the events and deliveries it caused.

    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::analytics::delivery::http::responses::{ChainView, writers_of};
    use crate::domains::analytics::{ports, read_trail};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::{self, workspace::Workspace};

    pub async fn show(workspace: Workspace, Params(correlation): Params<String>) -> laravel::Result<Page> {
        workspace.authorize(permission::AUDIT_VIEW).await?;
        let (tenant, user, asked) = (workspace.tenant.clone(), workspace.user.clone(), correlation.clone());

        Ok(inertia::render(
            "analytics/audit/Chain",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                correlation_id => correlation,
                chain => inertia::defer(async move || -> laravel::Result<ChainView> {
                    tenancy::run(&tenant, async || {
                        let ports = ports();
                        let chain = match read_trail::chain(&ports, &tenant, &user, &asked).await? {
                            Ok(chain) => chain,
                            Err(refusal) => return Err(laravel::abort_with(403, refusal.message())),
                        };
                        let names = read_trail::names(&ports, &tenant, &writers_of(&chain.audit)).await?;

                        Ok(ChainView::of(&chain, &names))
                    })
                    .await
                }),
            },
        ))
    }
}

pub mod audit_corrections {
    //! A note beside a row of the trail. The row is never changed; the note is another row.

    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::analytics::delivery::http::requests::CorrectionForm;
    use crate::domains::analytics::{Correct, govern_audit, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(event): Params<u64>,
        Valid(form): Valid<CorrectionForm>,
    ) -> laravel::Result<Redirect> {
        let Some(kind) = form.kind() else {
            laravel::validation::invalid!(kind => "Jenis catatan tidak sah.");
        };
        let command = Correct {
            audit_event_id: event,
            kind,
            reason: form.reason.clone(),
        };

        match govern_audit::correct(&ports(), &workspace.tenant, &workspace.user, command).await? {
            Ok(_) => inertia::flash("toast", "Catatan koreksi disimpan di samping baris.")?,
            Err(refusal) => super::refuse_audit(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod anomaly_findings {
    //! What the watch over access found, and how each finding was dealt with.

    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::analytics::delivery::http::requests::{FindingForm, FindingQuery};
    use crate::domains::analytics::delivery::http::responses::{FindingView, people_of, rule_texts};
    use crate::domains::analytics::{DecideFinding, FindingStatus, manage_settings, ports, read_trail, scan_access};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::{self, workspace::Workspace};

    pub async fn index(workspace: Workspace, Query(asked): Query<FindingQuery>) -> laravel::Result<Page> {
        workspace.authorize(permission::AUDIT_VIEW).await?;
        let status = asked.status.as_deref().and_then(FindingStatus::parse);
        let watch = manage_settings::watch(&ports(), workspace.scope()).await?;
        let (tenant, user) = (workspace.tenant.clone(), workspace.user.clone());

        Ok(inertia::render(
            "analytics/audit/Anomalies",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                can => super::keeper(&workspace).await?,
                status => status.map_or("", FindingStatus::as_str),
                rules => rule_texts(&watch),
                findings => inertia::defer(async move || -> laravel::Result<Vec<FindingView>> {
                    tenancy::run(&tenant, async || {
                        let ports = ports();
                        let found = match scan_access::findings(&ports, &tenant, &user, status).await? {
                            Ok(found) => found,
                            Err(refusal) => return Err(laravel::abort_with(403, refusal.message())),
                        };
                        let names = read_trail::names(&ports, &tenant, &people_of(&found)).await?;

                        Ok(found.iter().map(|one| FindingView::of(one, &names)).collect())
                    })
                    .await
                }),
            },
        ))
    }

    /// Acknowledges or dismisses a finding that is still open, with the note.
    pub async fn update(
        workspace: Workspace,
        Params(finding): Params<String>,
        Valid(form): Valid<FindingForm>,
    ) -> laravel::Result<Redirect> {
        let command = DecideFinding {
            finding_id: finding,
            note: form.note.clone(),
        };
        let ports = ports();
        let decided = if form.dismisses() {
            scan_access::dismiss(&ports, &workspace.tenant, &workspace.user, command).await?
        } else {
            scan_access::acknowledge(&ports, &workspace.tenant, &workspace.user, command).await?
        };

        match decided {
            Ok(_) => inertia::flash("toast", "Penanganan temuan dicatat.")?,
            Err(refusal) => super::refuse_finding(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod analytics_settings {
    //! What a tenant sets about watching access: the numbers of the rules of unusual access, and the working
    //! day an export is judged by. Whatever it never set is the code's, and the page says so.

    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::analytics::delivery::http::requests::WatchForm;
    use crate::domains::analytics::delivery::http::responses::{WatchView, watch_limits};
    use crate::domains::analytics::domain::settings::AccessWatch;
    use crate::domains::analytics::{manage_settings, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::ANALYTICS_MANAGE).await?;
        let watch = manage_settings::watch(&ports(), workspace.scope()).await?;
        let kept = AccessWatch::default();

        Ok(inertia::render(
            "analytics/settings/Show",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                settings => WatchView::of(&watch),
                defaults => WatchView::of(&kept),
                customized => watch != kept,
                limits => watch_limits(),
            },
        ))
    }

    /// Keeps what the form says. The trail names what changed, not what it changed to.
    pub async fn update(workspace: Workspace, Valid(form): Valid<WatchForm>) -> laravel::Result<Redirect> {
        match manage_settings::save_watch(&ports(), &workspace.tenant, &workspace.user, form.watch()).await? {
            Ok(()) => inertia::flash("toast", "Pengaturan pemantauan akses disimpan.")?,
            Err(refusal) => super::refuse_finding(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod privilege_audits {
    //! Who holds the permissions that matter, and since when the trail says so.

    use laravel::inertia::{self, Page, props};

    use crate::domains::analytics::delivery::http::responses::PrivilegeView;
    use crate::domains::analytics::{audit_privileges, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::{self, workspace::Workspace};

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::AUDIT_VIEW).await?;
        let (tenant, user) = (workspace.tenant.clone(), workspace.user.clone());

        Ok(inertia::render(
            "analytics/audit/Privileges",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                report => inertia::defer(async move || -> laravel::Result<PrivilegeView> {
                    tenancy::run(&tenant, async || {
                        match audit_privileges::report(&ports(), &tenant, &user).await? {
                            Ok(report) => Ok(PrivilegeView::of(&report)),
                            Err(refusal) => Err(laravel::abort_with(403, refusal.message())),
                        }
                    })
                    .await
                }),
            },
        ))
    }
}

pub mod audit_retention {
    //! How long each category of the trail is kept, and what could be let go. It counts; nothing is removed.

    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::analytics::delivery::http::requests::RetentionForm;
    use crate::domains::analytics::delivery::http::responses::{DisposableView, HoldView, RuleView, keepers_of};
    use crate::domains::analytics::{
        Category, MAX_RETENTION_YEARS, MIN_RETENTION_YEARS, SetRetention, govern_audit, ports, read_trail,
    };
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::{self, workspace::Workspace};

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::AUDIT_VIEW).await?;
        let (for_rules, for_holds, for_report) = (
            (workspace.tenant.clone(), workspace.user.clone()),
            (workspace.tenant.clone(), workspace.user.clone()),
            (workspace.tenant.clone(), workspace.user.clone()),
        );

        Ok(inertia::render(
            "analytics/audit/Retention",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                can => super::keeper(&workspace).await?,
                limits => serde_json::json!({ "min": MIN_RETENTION_YEARS, "max": MAX_RETENTION_YEARS }),
                rules => inertia::defer(async move || -> laravel::Result<Vec<RuleView>> {
                    let (tenant, user) = for_rules;
                    tenancy::run(&tenant, async || {
                        let ports = ports();
                        let rules = match govern_audit::rules(&ports, &tenant, &user).await? {
                            Ok(rules) => rules,
                            Err(refusal) => return Err(laravel::abort_with(403, refusal.message())),
                        };
                        let names = read_trail::names(&ports, &tenant, &keepers_of(&rules, &[])).await?;

                        Ok(RuleView::all(&rules, &names))
                    })
                    .await
                }),
                holds => inertia::defer(async move || -> laravel::Result<Vec<HoldView>> {
                    let (tenant, user) = for_holds;
                    tenancy::run(&tenant, async || {
                        let ports = ports();
                        let holds = match govern_audit::holds(&ports, &tenant, &user, true).await? {
                            Ok(holds) => holds,
                            Err(refusal) => return Err(laravel::abort_with(403, refusal.message())),
                        };
                        let names = read_trail::names(&ports, &tenant, &keepers_of(&[], &holds)).await?;

                        Ok(holds.iter().map(|hold| HoldView::of(hold, &names)).collect())
                    })
                    .await
                }),
                disposable => inertia::defer(async move || -> laravel::Result<DisposableView> {
                    let (tenant, user) = for_report;
                    tenancy::run(&tenant, async || {
                        match govern_audit::disposable_report(&ports(), &tenant, &user).await? {
                            Ok(report) => Ok(DisposableView::of(&report)),
                            Err(refusal) => Err(laravel::abort_with(403, refusal.message())),
                        }
                    })
                    .await
                }),
            },
        ))
    }

    /// Keeps the category's rows for this many years.
    pub async fn update(
        workspace: Workspace,
        Params(category): Params<String>,
        Valid(form): Valid<RetentionForm>,
    ) -> laravel::Result<Redirect> {
        let Some(category) = Category::parse(&category) else {
            return Err(laravel::abort_with(404, "Kategori tidak dikenal."));
        };
        let command = SetRetention {
            category,
            years: form.years,
        };

        match govern_audit::set_retention(&ports(), &workspace.tenant, &workspace.user, command).await? {
            Ok(_) => inertia::flash("toast", "Masa simpan disimpan.")?,
            Err(refusal) => super::refuse_audit(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod audit_legal_holds {
    //! What is kept from disposal: placed with a reason, and let go with one.

    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::analytics::delivery::http::requests::{HoldForm, ReleaseForm};
    use crate::domains::analytics::{PlaceHold, ReleaseHold, govern_audit, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<HoldForm>) -> laravel::Result<Redirect> {
        let Some(scope) = form.scope() else {
            laravel::validation::invalid!(scope => "Lingkup penahanan tidak sah.");
        };
        let command = PlaceHold {
            scope,
            reason: form.reason.clone(),
        };

        match govern_audit::place_hold(&ports(), &workspace.tenant, &workspace.user, command).await? {
            Ok(_) => inertia::flash("toast", "Penahanan dipasang.")?,
            Err(refusal) => super::refuse_audit(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    /// Releases the hold.
    pub async fn update(
        workspace: Workspace,
        Params(hold): Params<u64>,
        Valid(form): Valid<ReleaseForm>,
    ) -> laravel::Result<Redirect> {
        let command = ReleaseHold {
            hold_id: hold,
            reason: form.reason.clone(),
        };

        match govern_audit::release_hold(&ports(), &workspace.tenant, &workspace.user, command).await? {
            Ok(_) => inertia::flash("toast", "Penahanan dilepas.")?,
            Err(refusal) => super::refuse_audit(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}
