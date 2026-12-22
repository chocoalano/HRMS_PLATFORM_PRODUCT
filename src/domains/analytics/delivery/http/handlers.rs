//! One module per resource.

pub mod dashboards {
    use laravel::inertia::{self, Page, props};

    use crate::domains::analytics::application::services::get_started;
    use crate::domains::analytics::domain::policies::Rights;
    use crate::domains::employees::{browse_employees, ports};
    use crate::domains::{attendance, organization};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace) -> laravel::Result<Page> {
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

        Ok(inertia::render(
            "Dashboard",
            props! {
                tenant => props! {
                    name => workspace.tenant.name,
                    slug => workspace.tenant.slug,
                },
                counts => counts,
                start => start,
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
    //! The trail, read: a page of it, and the chain of one correlation id. For the pages of K18; there is
    //! no route to it yet. Whoever holds `audit.view` reads; the rows are masked before they leave.

    use crate::domains::analytics::delivery::http::responses::{ChainView, PageView, trail_status};
    use crate::domains::analytics::{Category, TrailFilter, object_of, ports, read_trail};
    use crate::shared::errors::{api_data, api_error};
    use crate::shared::tenancy::workspace::Workspace;
    use laravel::prelude::*;

    /// What the page of the trail is asked for. Never the tenant: the server knows it.
    #[laravel::query]
    pub struct TrailQuery {
        pub actor: Option<String>,
        pub action: Option<String>,
        pub category: Option<String>,
        /// `employee:7`.
        pub object: Option<String>,
        pub from: Option<String>,
        pub until: Option<String>,
        pub correlation_id: Option<String>,
        pub before: Option<u64>,
        pub limit: Option<u32>,
    }

    impl TrailQuery {
        /// The filter, or `None` when something in it is not what it says it is.
        pub fn filter(&self) -> Option<TrailFilter> {
            fn wanted(text: &Option<String>) -> Option<&str> {
                text.as_deref().map(str::trim).filter(|text| !text.is_empty())
            }
            let category = match wanted(&self.category) {
                Some(text) => Some(Category::parse(text)?),
                None => None,
            };
            let object = match wanted(&self.object) {
                Some(text) => Some(object_of(text)?),
                None => None,
            };
            let at = |text: &Option<String>| match wanted(text) {
                Some(text) => text.parse().map(Some).ok(),
                None => Some(None),
            };

            Some(TrailFilter {
                by_sub: wanted(&self.actor).map(str::to_owned),
                action: wanted(&self.action).map(str::to_owned),
                category,
                object,
                from: at(&self.from)?,
                until: at(&self.until)?,
                correlation_id: wanted(&self.correlation_id).map(str::to_owned),
                before: self.before,
                limit: self.limit.unwrap_or_default(),
            })
        }
    }

    pub async fn index(workspace: Workspace, Query(asked): Query<TrailQuery>) -> laravel::Result<Response> {
        let Some(filter) = asked.filter() else {
            return Ok(api_error(422, "validation_failed", "Penyaring jejak audit tidak sah."));
        };

        match read_trail::search(&ports(), &workspace.tenant, &workspace.user, filter).await? {
            Ok(page) => Ok(api_data(PageView::of(&page))),
            Err(refusal) => {
                let (status, code) = trail_status(refusal);

                Ok(api_error(status, code, refusal.message()))
            }
        }
    }

    pub async fn show(workspace: Workspace, Params(correlation): Params<String>) -> laravel::Result<Response> {
        match read_trail::chain(&ports(), &workspace.tenant, &workspace.user, &correlation).await? {
            Ok(chain) => Ok(api_data(ChainView::of(&chain))),
            Err(refusal) => {
                let (status, code) = trail_status(refusal);

                Ok(api_error(status, code, refusal.message()))
            }
        }
    }
}

pub mod audit_corrections {
    //! A note beside a row of the trail. For K18; there is no route to it yet.

    use laravel::prelude::*;

    use crate::domains::analytics::delivery::http::requests::CorrectionForm;
    use crate::domains::analytics::delivery::http::responses::{CorrectionView, audit_status};
    use crate::domains::analytics::{Correct, govern_audit, ports};
    use crate::shared::errors::{api_data, api_error};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(event): Params<u64>,
        Valid(form): Valid<CorrectionForm>,
    ) -> laravel::Result<Response> {
        let Some(kind) = form.kind() else {
            return Ok(api_error(422, "validation_failed", "Jenis catatan tidak sah."));
        };
        let command = Correct {
            audit_event_id: event,
            kind,
            reason: form.reason.clone(),
        };

        match govern_audit::correct(&ports(), &workspace.tenant, &workspace.user, command).await? {
            Ok(note) => Ok(api_data(CorrectionView::of(&note))),
            Err(refusal) => {
                let (status, code) = audit_status(refusal);

                Ok(api_error(status, code, refusal.message()))
            }
        }
    }
}

pub mod audit_retention_rules {
    //! How long each kind of row is kept. For K18; there is no route to it yet.

    use laravel::prelude::*;

    use crate::domains::analytics::delivery::http::requests::RetentionForm;
    use crate::domains::analytics::delivery::http::responses::{RuleView, audit_status};
    use crate::domains::analytics::{Category, SetRetention, govern_audit, ports};
    use crate::shared::errors::{api_data, api_error};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Response> {
        match govern_audit::rules(&ports(), &workspace.tenant, &workspace.user).await? {
            Ok(rules) => Ok(api_data(rules.iter().map(RuleView::of).collect::<Vec<_>>())),
            Err(refusal) => {
                let (status, code) = audit_status(refusal);

                Ok(api_error(status, code, refusal.message()))
            }
        }
    }

    pub async fn update(
        workspace: Workspace,
        Params(category): Params<String>,
        Valid(form): Valid<RetentionForm>,
    ) -> laravel::Result<Response> {
        let Some(category) = Category::parse(&category) else {
            return Ok(api_error(404, "not_found", "Kategori tidak dikenal."));
        };
        let command = SetRetention {
            category,
            years: form.years,
        };

        match govern_audit::set_retention(&ports(), &workspace.tenant, &workspace.user, command).await? {
            Ok(rule) => Ok(api_data(RuleView::of(&rule))),
            Err(refusal) => {
                let (status, code) = audit_status(refusal);

                Ok(api_error(status, code, refusal.message()))
            }
        }
    }
}

pub mod audit_legal_holds {
    //! What is kept from disposal. For K18; there is no route to it yet.

    use laravel::prelude::*;

    use crate::domains::analytics::delivery::http::requests::{HoldForm, ReleaseForm};
    use crate::domains::analytics::delivery::http::responses::{HoldView, audit_status};
    use crate::domains::analytics::{PlaceHold, ReleaseHold, govern_audit, ports};
    use crate::shared::errors::{api_data, api_error};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Response> {
        match govern_audit::holds(&ports(), &workspace.tenant, &workspace.user, true).await? {
            Ok(holds) => Ok(api_data(holds.iter().map(HoldView::of).collect::<Vec<_>>())),
            Err(refusal) => {
                let (status, code) = audit_status(refusal);

                Ok(api_error(status, code, refusal.message()))
            }
        }
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<HoldForm>) -> laravel::Result<Response> {
        let Some(scope) = form.scope() else {
            return Ok(api_error(422, "validation_failed", "Lingkup penahanan tidak sah."));
        };
        let command = PlaceHold {
            scope,
            reason: form.reason.clone(),
        };

        match govern_audit::place_hold(&ports(), &workspace.tenant, &workspace.user, command).await? {
            Ok(hold) => Ok(api_data(HoldView::of(&hold))),
            Err(refusal) => {
                let (status, code) = audit_status(refusal);

                Ok(api_error(status, code, refusal.message()))
            }
        }
    }

    /// Releases the hold.
    pub async fn update(
        workspace: Workspace,
        Params(hold): Params<u64>,
        Valid(form): Valid<ReleaseForm>,
    ) -> laravel::Result<Response> {
        let command = ReleaseHold {
            hold_id: hold,
            reason: form.reason.clone(),
        };

        match govern_audit::release_hold(&ports(), &workspace.tenant, &workspace.user, command).await? {
            Ok(hold) => Ok(api_data(HoldView::of(&hold))),
            Err(refusal) => {
                let (status, code) = audit_status(refusal);

                Ok(api_error(status, code, refusal.message()))
            }
        }
    }
}

pub mod audit_disposables {
    //! The report of what could be disposed of. It counts; nothing is removed. For K18; there is no
    //! route to it yet.

    use laravel::prelude::*;

    use crate::domains::analytics::delivery::http::responses::{DisposableView, audit_status};
    use crate::domains::analytics::{govern_audit, ports};
    use crate::shared::errors::{api_data, api_error};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Response> {
        match govern_audit::disposable_report(&ports(), &workspace.tenant, &workspace.user).await? {
            Ok(report) => Ok(api_data(DisposableView::of(&report))),
            Err(refusal) => {
                let (status, code) = audit_status(refusal);

                Ok(api_error(status, code, refusal.message()))
            }
        }
    }
}
