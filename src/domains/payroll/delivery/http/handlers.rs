//! The payroll simulation, the salaries it reads and its cut-off; and the periods that are locked,
//! given to finance, and acknowledged.

use std::collections::HashMap;

use laravel::validation::invalid;

use crate::domains::organization::{People as _, Ports as _};
use crate::domains::payroll::{PayrollRefusal, Ports};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::TenantScope;
use crate::shared::tenancy::workspace::Workspace;

fn refuse(refusal: PayrollRefusal) -> laravel::Result<()> {
    match refusal {
        PayrollRefusal::UnknownEmployee => invalid!(employee_id => "Karyawan itu tidak ditemukan."),
        PayrollRefusal::NoWage => invalid!(basic => "Gaji pokok harus lebih dari nol."),
        PayrollRefusal::BadCutoff => invalid!(cutoff_day => "Tanggal cut-off antara 1 dan 28."),
        PayrollRefusal::BadMonth => invalid!(month => "Bulan tidak valid."),
        PayrollRefusal::UnknownCutoff => invalid!(period => "Periode itu belum disusun pratinjaunya."),
        PayrollRefusal::AlreadyFinal | PayrollRefusal::NotPreview => {
            invalid!(period => "Periode ini sudah dikunci. Buka kembali bila angkanya perlu diubah.")
        }
        PayrollRefusal::NotPrepared => invalid!(period => "Susun pratinjau periode ini dulu."),
        PayrollRefusal::NotLocked => invalid!(period => "Periode ini belum dikunci."),
        PayrollRefusal::NotExported => invalid!(period => "Periode ini belum diekspor ke Finance."),
        PayrollRefusal::SamePerson => {
            invalid!(period => "Yang menyusun pratinjau tidak boleh mengunci periodenya. Minta orang lain.")
        }
        PayrollRefusal::Blocked => {
            invalid!(period => "Masih ada yang belum beres di periode ini. Lihat daftar kesiapan.")
        }
        PayrollRefusal::Stale => {
            invalid!(
                period => "Data periode ini berubah sejak pratinjau disusun (lembur, cuti tanpa upah, gaji, karyawan, klaim, atau cicilan). Susun ulang pratinjaunya dan periksa lagi angkanya."
            )
        }
        PayrollRefusal::NeedsReason => invalid!(reason => "Tulis alasannya."),
        PayrollRefusal::NeedsReference => invalid!(reference => "Isi referensi dari penerima."),
        PayrollRefusal::TotalMismatch => invalid!(
            received_total => "Total itu tidak sama dengan snapshot. Pengecualian dibuka untuk direkonsiliasi."
        ),
        PayrollRefusal::DuplicateAck => invalid!(reference => "Periode ini sudah diakui dengan referensi lain."),
        PayrollRefusal::OtherTotal => invalid!(received_total => "Periode ini sudah diakui dengan total lain."),
        PayrollRefusal::UnknownException => invalid!(decision => "Pengecualian itu tidak ada."),
        PayrollRefusal::AlreadyResolved => invalid!(decision => "Pengecualian itu sudah diselesaikan."),
        PayrollRefusal::BadResolution => invalid!(decision => "Keputusan itu tidak cocok untuk pengecualian ini."),
        PayrollRefusal::Unresolvable => {
            invalid!(decision => "Cicilan itu tidak bisa lagi digeser atau dibebaskan.")
        }
        PayrollRefusal::UnknownExport => invalid!(period => "Berkas serah itu tidak ditemukan."),
        PayrollRefusal::Superseded => {
            invalid!(period => "Berkas itu sudah digantikan versi yang lebih baru; periodenya pernah dibuka kembali.")
        }
        PayrollRefusal::NoEndpoint => invalid!(
            period => "Belum ada titik akhir sistem akuntansi yang aktif, jadi tidak ada yang dikirim. Atur dan aktifkan di halaman Titik akuntansi."
        ),
    }
}

/// Whoever may look at the periods: those who keep payroll, lock it, or open it again.
async fn sees(workspace: &Workspace) -> laravel::Result<bool> {
    Ok(workspace.can(permission::PAYROLL_MANAGE).await?
        || workspace.can(permission::PAYROLL_LOCK).await?
        || workspace.can(permission::PAYROLL_REOPEN).await?)
}

/// Everyone's name, by their id.
async fn names(ports: &impl Ports, scope: TenantScope) -> laravel::Result<HashMap<u64, String>> {
    Ok(ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .map(|person| (person.id, person.name))
        .collect())
}

/// The month asked for, or the one today is in.
fn month_of(asked: Option<String>) -> String {
    asked
        .filter(|month| !month.is_empty())
        .unwrap_or_else(|| crate::shared::tenancy::today().strftime("%Y-%m").to_string())
}

pub mod payroll {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::payroll::delivery::http::requests::MonthQuery;
    use crate::domains::payroll::delivery::http::responses::{RowView, SalaryView, warnings};
    use crate::domains::payroll::{ports, run_payroll};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace, Query(query): Query<MonthQuery>) -> laravel::Result<Page> {
        workspace.authorize(permission::PAYROLL_MANAGE).await?;
        let ports = ports();
        let scope = workspace.scope();
        let month = super::month_of(query.month);
        let simulated = run_payroll::simulate(&ports, scope, &month).await?;
        let simulation = simulated.ok().or_abort(404)?;
        let salaries = run_payroll::salaries(&ports, scope).await?;

        Ok(inertia::render(
            "payroll/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                month => month,
                from => simulation.from.to_string(),
                to => simulation.to.to_string(),
                cutoff_day => run_payroll::cutoff(&ports, scope).await?,
                warnings => warnings(&simulation.unsettled),
                rows => simulation.rows.into_iter().map(RowView::from).collect::<Vec<_>>(),
                salaries => salaries.into_iter().map(SalaryView::of).collect::<Vec<_>>(),
            },
        ))
    }
}

pub mod payroll_exports {
    use laravel::http::{Download, header};
    use laravel::prelude::*;

    use crate::domains::payroll::delivery::http::requests::MonthQuery;
    use crate::domains::payroll::{ports, run_payroll};
    use crate::shared::auth::access::permission;
    use crate::shared::files::spreadsheet::{csv_bytes, safe_cell};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Query(query): Query<MonthQuery>) -> laravel::Result<Response> {
        workspace.authorize(permission::PAYROLL_MANAGE).await?;
        let ports = ports();
        let month = super::month_of(query.month);
        let simulated = run_payroll::simulate(&ports, workspace.scope(), &month).await?;
        let simulation = simulated.ok().or_abort(404)?;
        let mut rows = vec![
            [
                "Nomor",
                "Nama",
                "Golongan",
                "Dari",
                "Sampai",
                "Hari kerja",
                "Hari dibayar",
                "Hari tanpa upah",
                "Upah",
                "Potongan tanpa upah",
                "Jam lembur setara",
                "Upah lembur",
                "Total simulasi",
            ]
            .map(str::to_owned)
            .to_vec(),
        ];
        for row in &simulation.rows {
            rows.push(vec![
                safe_cell(&row.person.number),
                safe_cell(&row.person.name),
                safe_cell(row.grade.as_deref().unwrap_or("")),
                simulation.from.to_string(),
                simulation.to.to_string(),
                row.pay.working_days.to_string(),
                row.pay.paid_days.to_string(),
                row.pay.unpaid_days.to_string(),
                row.pay.base_pay.to_string(),
                row.pay.unpaid_deduction.to_string(),
                format!("{:.2}", f64::from(row.pay.weighted_overtime) / 120.0),
                row.pay.overtime_pay.to_string(),
                row.pay.total.to_string(),
            ]);
        }
        run_payroll::record_export(
            &ports,
            &workspace.tenant,
            &workspace.user,
            &month,
            simulation.rows.len(),
        )
        .await?;
        let mut response = Download::new(format!("simulasi-payroll-{month}.csv"), csv_bytes(&rows)?).into_response();
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));

        Ok(response)
    }
}

pub mod payroll_salaries {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::payroll::delivery::http::requests::SalaryForm;
    use crate::domains::payroll::{ports, run_payroll};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<SalaryForm>) -> laravel::Result<Redirect> {
        let saved = run_payroll::record_salary(&ports(), &workspace.tenant, &workspace.user, form.command()).await?;
        if let Err(refusal) = saved {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Gaji dicatat.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod payroll_settings {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::payroll::delivery::http::requests::SettingsForm;
    use crate::domains::payroll::{ports, run_payroll};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(workspace: Workspace, Valid(form): Valid<SettingsForm>) -> laravel::Result<Redirect> {
        let saved = run_payroll::save_cutoff(&ports(), &workspace.tenant, &workspace.user, form.cutoff_day).await?;
        if let Err(refusal) = saved {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Cut-off disimpan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod payroll_cutoffs {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::payroll::delivery::http::requests::PreviewForm;
    use crate::domains::payroll::delivery::http::responses::{
        CutoffView, DeliveryState, ExceptionView, ExportView, PeriodLink, ReadinessView, by_employee,
    };
    use crate::domains::payroll::{Deliveries as _, Ports as _, Statutory as _, ports, run_cutoff};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Params(month): Params<String>) -> laravel::Result<Page> {
        laravel::abort_unless(super::sees(&workspace).await?, 403)?;
        let ports = ports();
        let scope = workspace.scope();
        let overview = run_cutoff::overview(&ports, scope, &month).await?.ok().or_abort(404)?;
        let export = match &overview.cutoff {
            Some(cutoff) => run_cutoff::export_of(&ports, scope, cutoff).await?,
            None => None,
        };
        let names = super::names(&ports, scope).await?;
        let periods: Vec<PeriodLink> = run_cutoff::cutoffs(&ports, scope)
            .await?
            .iter()
            .map(PeriodLink::from)
            .collect();
        let delivery = match export.as_ref() {
            Some(export) => ports.deliveries().of(scope, &export.idempotency_key).await?,
            None => None,
        };
        let prepared_by_me = overview
            .cutoff
            .as_ref()
            .is_some_and(|cutoff| cutoff.prepared_by_sub.as_deref() == Some(workspace.user.sub.as_str()));

        Ok(inertia::render(
            "payroll/Cutoff",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                month => month,
                from => overview.from.to_string(),
                to => overview.to.to_string(),
                cutoff => CutoffView::of(&overview),
                readiness => ReadinessView::from(overview.readiness),
                employees => by_employee(&overview.lines),
                exceptions => overview.exceptions.iter().map(|one| ExceptionView::of(one, &names)).collect::<Vec<_>>(),
                export => export.map(ExportView::from),
                delivery => delivery.as_ref().map(DeliveryState::from),
                periods => periods,
                prepared_by_me => prepared_by_me,
                statutory_enabled => ports.statutory().enabled(scope).await?,
                can => serde_json::json!({
                    "manage": workspace.can(permission::PAYROLL_MANAGE).await?,
                    "lock": workspace.can(permission::PAYROLL_LOCK).await?,
                    "reopen": workspace.can(permission::PAYROLL_REOPEN).await?,
                    "statutory": workspace.can(permission::STATUTORY_MANAGE).await?,
                }),
            },
        ))
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<PreviewForm>) -> laravel::Result<Redirect> {
        let month = form.month.trim().to_owned();
        let made = run_cutoff::prepare(&ports(), &workspace.tenant, &workspace.user, &month).await?;
        if let Err(refusal) = made {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Pratinjau disusun.")?;

        Ok(Redirect::to(format!("/payroll/cutoffs/{month}")).status(303))
    }
}

pub mod payroll_locks {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::payroll::delivery::http::requests::LockForm;
    use crate::domains::payroll::{ports, run_cutoff};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(month): Params<String>,
        Valid(_): Valid<LockForm>,
    ) -> laravel::Result<Redirect> {
        let locked = run_cutoff::lock(&ports(), &workspace.tenant, &workspace.user, &month).await?;
        if let Err(refusal) = locked {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Periode dikunci.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod payroll_cutoff_exports {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::payroll::delivery::http::requests::ExportForm;
    use crate::domains::payroll::{bridge_export, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(month): Params<String>,
        Valid(_): Valid<ExportForm>,
    ) -> laravel::Result<Redirect> {
        let given = bridge_export::export(&ports(), &workspace.tenant, &workspace.user, &month).await?;
        if let Err(refusal) = given {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Periode siap diunduh Finance.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod payroll_export_files {
    use laravel::http::{Download, header};
    use laravel::prelude::*;
    use serde_json::Value;

    use crate::domains::payroll::delivery::http::requests::FormatQuery;
    use crate::domains::payroll::{EXPORT_CONTRACT, bridge_export, ports, run_cutoff, run_payroll};
    use crate::shared::auth::access::permission;
    use crate::shared::files::spreadsheet::{csv_bytes, safe_cell};
    use crate::shared::tenancy::workspace::Workspace;

    fn text(value: &Value) -> String {
        match value {
            Value::String(text) => text.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        }
    }

    /// The export as the rows finance reads: one for each line. A period that holds BPJS, PPh 21
    /// and THR (contract v2) has one more column, for what the employer pays alongside.
    fn rows(payload: &Value) -> Vec<Vec<String>> {
        let statutory = payload["contract"] != EXPORT_CONTRACT;
        let mut header: Vec<String> = [
            "Nomor",
            "Nama",
            "Komponen",
            "Jumlah",
            "Kena pajak",
            "Sumber",
            "Id sumber",
            "Rincian",
        ]
        .map(str::to_owned)
        .to_vec();
        if statutory {
            header.push("Iuran pemberi kerja".to_owned());
        }
        let mut rows = vec![header];
        for employee in payload["employees"].as_array().into_iter().flatten() {
            for line in employee["lines"].as_array().into_iter().flatten() {
                let mut row = vec![
                    safe_cell(&text(&employee["number"])),
                    safe_cell(&text(&employee["name"])),
                    text(&line["component"]),
                    text(&line["amount"]),
                    if line["taxable"] == Value::Bool(true) {
                        "ya"
                    } else {
                        "tidak"
                    }
                    .to_owned(),
                    text(&line["source_type"]),
                    text(&line["source_id"]),
                    safe_cell(&text(&line["detail"])),
                ];
                if statutory {
                    row.push(text(&line["memo"]));
                }
                rows.push(row);
            }
        }

        rows
    }

    pub async fn show(
        workspace: Workspace,
        Params(month): Params<String>,
        Query(query): Query<FormatQuery>,
    ) -> laravel::Result<Response> {
        workspace.authorize(permission::PAYROLL_MANAGE).await?;
        let ports = ports();
        let scope = workspace.scope();
        let cutoff = run_cutoff::overview(&ports, scope, &month)
            .await?
            .ok()
            .and_then(|overview| overview.cutoff)
            .or_abort(404)?;
        let export = run_cutoff::export_of(&ports, scope, &cutoff).await?.or_abort(404)?;
        let table = rows(&export.payload);
        run_payroll::record_export(&ports, &workspace.tenant, &workspace.user, &month, table.len() - 1).await?;
        let mut response = if query.format.as_deref() == Some("json") {
            let body = serde_json::to_vec_pretty(&bridge_export::canonical(&export.payload)).unwrap_or_default();
            Download::new(format!("payroll-{month}-v{}.json", export.version), body).into_response()
        } else {
            Download::new(format!("payroll-{month}-v{}.csv", export.version), csv_bytes(&table)?).into_response()
        };
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));

        Ok(response)
    }
}

pub mod payroll_acknowledgements {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::payroll::delivery::http::requests::AcknowledgementForm;
    use crate::domains::payroll::{bridge_export, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(month): Params<String>,
        Valid(form): Valid<AcknowledgementForm>,
    ) -> laravel::Result<Redirect> {
        let done = bridge_export::acknowledge(
            &ports(),
            &workspace.tenant,
            &workspace.user,
            &month,
            &form.reference,
            form.received_total,
        )
        .await?;
        if let Err(refusal) = done {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Periode diakui Finance.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod payroll_reopenings {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::payroll::delivery::http::requests::ReopeningForm;
    use crate::domains::payroll::{bridge_export, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(month): Params<String>,
        Valid(form): Valid<ReopeningForm>,
    ) -> laravel::Result<Redirect> {
        let done = bridge_export::reopen(&ports(), &workspace.tenant, &workspace.user, &month, &form.reason).await?;
        if let Err(refusal) = done {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Periode dibuka kembali sebagai pratinjau versi baru.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod payroll_exceptions {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::payroll::delivery::http::requests::ExceptionForm;
    use crate::domains::payroll::{PayrollRefusal, bridge_export, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<ExceptionForm>,
    ) -> laravel::Result<Redirect> {
        let Some(decision) = form.resolution() else {
            super::refuse(PayrollRefusal::BadResolution)?;
            return Ok(Redirect::back().status(303));
        };
        let note = form.note.clone().unwrap_or_default();
        let done =
            bridge_export::resolve_exception(&ports(), &workspace.tenant, &workspace.user, id, decision, &note).await?;
        if let Err(refusal) = done {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Pengecualian diselesaikan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod payslips {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::organization::manage_delegations;
    use crate::domains::payroll::delivery::http::responses::BreakdownView;
    use crate::domains::payroll::{Ports as _, ports, report_payroll};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    /// The account's own person, while they still work here.
    async fn me(workspace: &Workspace) -> laravel::Result<Option<u64>> {
        Ok(
            manage_delegations::person_of(ports().organization(), workspace.scope(), workspace.user.id)
                .await?
                .filter(|person| !person.has_left)
                .map(|person| person.id),
        )
    }

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let me = me(&workspace).await?;
        let periods = match me {
            Some(id) => report_payroll::breakdowns_of(&ports(), workspace.scope(), id).await?,
            None => Vec::new(),
        };

        Ok(inertia::render(
            "payslips/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                linked => me.is_some(),
                periods => periods.iter().map(BreakdownView::from).collect::<Vec<_>>(),
            },
        ))
    }

    pub async fn show(workspace: Workspace, Params(month): Params<String>) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let id = me(&workspace).await?.or_abort(404)?;
        let opened = report_payroll::open_breakdown(&ports(), &workspace.tenant, &workspace.user, id, &month).await?;
        let found = opened.ok().or_abort(404)?;

        Ok(inertia::render(
            "payslips/Show",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                period => BreakdownView::from(&found),
            },
        ))
    }
}

pub mod payroll_reports {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::payroll::delivery::http::responses::{FiguresView, ReadinessView, aging_buckets};
    use crate::domains::payroll::{ports, report_payroll, run_cutoff};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::PAYROLL_MANAGE).await?;
        let ports = ports();
        let scope = workspace.scope();
        let today = crate::shared::tenancy::today();
        let month = today.strftime("%Y-%m").to_string();
        let report = report_payroll::report(&ports, scope, today).await?;
        let readiness = run_cutoff::readiness(&ports, scope, &month).await?.ok().or_abort(404)?;

        Ok(inertia::render(
            "payroll/Reports",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                month => month,
                readiness => ReadinessView::from(readiness),
                periods => report.periods.into_iter().map(FiguresView::from).collect::<Vec<_>>(),
                aging => aging_buckets(&report.aging),
                year => report.year,
                category_use => report
                    .category_use
                    .into_iter()
                    .map(|one| serde_json::json!({ "name": one.name, "per_year": one.per_year, "used": one.used }))
                    .collect::<Vec<_>>(),
                outstanding_advances => report.outstanding_advances,
            },
        ))
    }
}

pub mod payroll_report_files {
    use laravel::http::{Download, header};
    use laravel::prelude::*;

    use crate::domains::payroll::{ports, report_payroll};
    use crate::shared::auth::access::permission;
    use crate::shared::files::spreadsheet::{csv_bytes, safe_cell};
    use crate::shared::tenancy::workspace::Workspace;

    /// One line for each person of each period the report shows, and a line for the period's total.
    pub async fn show(workspace: Workspace) -> laravel::Result<Response> {
        workspace.authorize(permission::PAYROLL_MANAGE).await?;
        let report = report_payroll::report(&ports(), workspace.scope(), crate::shared::tenancy::today()).await?;
        let mut rows = vec![
            [
                "Periode",
                "Status",
                "Nomor",
                "Nama",
                "Potongan cuti tanpa upah",
                "Lembur",
                "Reimbursement",
                "Kasbon",
                "Penarikan upah lebih awal (EWA)",
                "Bersih",
            ]
            .map(str::to_owned)
            .to_vec(),
        ];
        for period in &report.periods {
            let (month, state) = (
                safe_cell(&period.cutoff.period),
                period.cutoff.state.as_str().to_owned(),
            );
            for one in &period.people {
                rows.push(vec![
                    month.clone(),
                    state.clone(),
                    safe_cell(&one.number),
                    safe_cell(&one.name),
                    one.unpaid_leave.to_string(),
                    one.overtime.to_string(),
                    one.reimbursement.to_string(),
                    one.cash_advance.to_string(),
                    one.ewa.to_string(),
                    one.net.to_string(),
                ]);
            }
            rows.push(vec![
                month,
                state,
                String::new(),
                "Total periode".to_owned(),
                period.unpaid_leave.to_string(),
                period.overtime.to_string(),
                period.reimbursement.to_string(),
                period.cash_advance.to_string(),
                period.ewa.to_string(),
                period.total.to_string(),
            ]);
        }
        let mut response = Download::new("laporan-payroll-per-periode.csv", csv_bytes(&rows)?).into_response();
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));

        Ok(response)
    }
}

pub mod api_payroll_acknowledgements {
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::payroll::delivery::http::requests::AcknowledgementApiForm;
    use crate::domains::payroll::{PayrollRefusal, bridge_export, ports};
    use crate::shared::errors::{api_data, api_error, with_fields};
    use crate::shared::tenancy::workspace::Workspace;

    /// What another system is told when the acknowledgement is not taken: a code to act on.
    fn refused(refusal: PayrollRefusal) -> Response {
        match refusal {
            PayrollRefusal::UnknownExport | PayrollRefusal::UnknownCutoff => {
                api_error(404, "not_found", "Berkas serah itu tidak ditemukan.")
            }
            PayrollRefusal::Superseded => api_error(
                409,
                "export_superseded",
                "Berkas itu sudah digantikan versi yang lebih baru; periodenya pernah dibuka kembali.",
            ),
            PayrollRefusal::NotExported | PayrollRefusal::NotLocked | PayrollRefusal::NotPrepared => {
                api_error(409, "not_exported", "Periode itu belum diserahkan ke Finance.")
            }
            PayrollRefusal::TotalMismatch => api_error(
                409,
                "export_mismatch",
                "Total itu tidak sama dengan snapshot. Pengecualian dibuka untuk direkonsiliasi; periode belum diakui.",
            ),
            PayrollRefusal::DuplicateAck => api_error(
                409,
                "duplicate_acknowledgement",
                "Periode ini sudah diakui dengan provider_reference lain.",
            ),
            PayrollRefusal::OtherTotal => api_error(
                409,
                "duplicate_acknowledgement",
                "Periode ini sudah diakui dengan total lain.",
            ),
            PayrollRefusal::NeedsReference => with_fields(
                422,
                "validation_failed",
                "Periksa isian yang dikirim.",
                &json!({ "provider_reference": ["Isi provider_reference."] }),
            ),
            _ => api_error(409, "conflict", "Pengakuan itu tidak bisa diproses sekarang."),
        }
    }

    pub async fn store(
        workspace: Workspace,
        Params(key): Params<String>,
        Valid(form): Valid<AcknowledgementApiForm>,
    ) -> laravel::Result<Response> {
        let done = bridge_export::acknowledge_by_key(
            &ports(),
            &workspace.tenant,
            &workspace.user,
            &key,
            &form.provider_reference,
            form.total,
        )
        .await?;

        Ok(match done {
            Ok(done) => api_data(json!({
                "idempotency_key": key,
                "period": done.cutoff.period,
                "version": done.cutoff.version,
                "state": done.cutoff.state.as_str(),
                "provider_reference": form.provider_reference.trim(),
                "total": form.total,
                "replayed": done.replayed,
            })),
            Err(refusal) => refused(refusal),
        })
    }
}

pub mod payroll_reconciliations {
    use laravel::inertia::{self, Page, props};

    use crate::domains::payroll::delivery::http::responses::ReconciliationView;
    use crate::domains::payroll::{ports, reconcile_accounting};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::PAYROLL_MANAGE).await?;
        let report = reconcile_accounting::report(&ports(), workspace.scope()).await?;

        Ok(inertia::render(
            "payroll/Reconciliation",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                report => ReconciliationView::from(&report),
                can_deliveries => workspace.can_company_wide(permission::INTEGRATIONS_MANAGE).await?,
            },
        ))
    }
}

pub mod payroll_unsent_deliveries {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::payroll::delivery::http::requests::UnsentForm;
    use crate::domains::payroll::{bridge_export, ports};
    use crate::shared::tenancy::workspace::Workspace;

    /// Sends the hand-overs that were never sent, on a person's say. Nothing is sent when there is no
    /// active endpoint, and the reason is given.
    pub async fn store(workspace: Workspace, Valid(_): Valid<UnsentForm>) -> laravel::Result<Redirect> {
        let done = bridge_export::send_unsent(&ports(), &workspace.tenant, &workspace.user).await?;
        match done {
            Err(refusal) => super::refuse(refusal)?,
            Ok(queued) if queued.is_empty() => inertia::flash("toast", "Tidak ada periode yang belum dikirim.")?,
            Ok(queued) => inertia::flash(
                "toast",
                format!("{} periode dikirim ke sistem akuntansi.", queued.len()),
            )?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod payroll_reconciliation_files {
    use laravel::http::{Download, header};
    use laravel::prelude::*;

    use crate::domains::payroll::delivery::http::responses::kind_name;
    use crate::domains::payroll::reconcile_accounting::Row;
    use crate::domains::payroll::{ports, reconcile_accounting};
    use crate::shared::auth::access::permission;
    use crate::shared::files::spreadsheet::{csv_bytes, safe_cell};
    use crate::shared::tenancy::workspace::Workspace;

    fn number(value: Option<i64>) -> String {
        value.map(|value| value.to_string()).unwrap_or_default()
    }

    fn row(one: &Row) -> Vec<String> {
        let delivery = one.delivery.as_ref();

        vec![
            safe_cell(&one.cutoff.period),
            one.cutoff.version.to_string(),
            one.cutoff.state.as_str().to_owned(),
            number(one.snapshot_total),
            number(one.acknowledged_total),
            number(one.difference),
            safe_cell(one.acknowledged_ref.as_deref().unwrap_or("")),
            one.open.len().to_string(),
            safe_cell(
                &one.open
                    .iter()
                    .map(|open| kind_name(open.kind))
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
            number(one.oldest_days()),
            delivery.map_or_else(|| "belum dikirim".to_owned(), |one| one.status.as_str().to_owned()),
            delivery.map_or_else(String::new, |one| one.attempts.to_string()),
            safe_cell(delivery.and_then(|one| one.last_error.as_deref()).unwrap_or("")),
        ]
    }

    pub async fn show(workspace: Workspace) -> laravel::Result<Response> {
        workspace.authorize(permission::PAYROLL_MANAGE).await?;
        let report = reconcile_accounting::report(&ports(), workspace.scope()).await?;
        let mut rows = vec![
            [
                "Periode",
                "Versi",
                "Status periode",
                "Total snapshot",
                "Total diakui",
                "Selisih",
                "Referensi pengakuan",
                "Pengecualian terbuka",
                "Jenis pengecualian",
                "Umur tertua (hari)",
                "Status pengiriman",
                "Percobaan",
                "Kesalahan terakhir",
            ]
            .map(str::to_owned)
            .to_vec(),
        ];
        rows.extend(report.rows.iter().map(row));
        let mut response = Download::new("selisih-akuntansi.csv", csv_bytes(&rows)?).into_response();
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));

        Ok(response)
    }
}

pub mod payroll_withholdings {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::payroll::delivery::http::requests::YearQuery;
    use crate::domains::payroll::delivery::http::responses::WithholdingRowView;
    use crate::domains::payroll::{ports, report_payroll};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace, Query(query): Query<YearQuery>) -> laravel::Result<Page> {
        workspace.authorize_company_wide(permission::STATUTORY_MANAGE).await?;
        let year = query
            .year
            .unwrap_or_else(|| i32::from(crate::shared::tenancy::today().year()));
        let found = report_payroll::withholding(&ports(), workspace.scope(), year).await?;

        Ok(inertia::render(
            "payroll/Withholding",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                year => found.year,
                periods => found.periods,
                rows => found.rows.iter().map(WithholdingRowView::from).collect::<Vec<_>>(),
            },
        ))
    }
}

pub mod payroll_bpa1_files {
    use laravel::http::{Download, header};
    use laravel::prelude::*;

    use crate::domains::payroll::delivery::http::requests::YearQuery;
    use crate::domains::payroll::delivery::http::responses::{bpa1_cells, bpa1_columns};
    use crate::domains::payroll::{ports, report_payroll};
    use crate::shared::auth::access::permission;
    use crate::shared::files::spreadsheet::csv_bytes;
    use crate::shared::tenancy::workspace::Workspace;

    /// The year's figures of everyone whose year is settled, in the columns of the DJP template for
    /// the withholding slip of employees (BPA1). It is data for whoever fills the template: not the
    /// slip, not the template, and not a document of the tax office.
    pub async fn show(workspace: Workspace, Query(query): Query<YearQuery>) -> laravel::Result<Response> {
        workspace.authorize_company_wide(permission::STATUTORY_MANAGE).await?;
        let year = query
            .year
            .unwrap_or_else(|| i32::from(crate::shared::tenancy::today().year()));
        let ports = ports();
        let found = report_payroll::withholding(&ports, workspace.scope(), year).await?;
        let app = &laravel::config().app.name;
        let mut table = vec![bpa1_columns(app)];
        table.extend(found.rows.iter().filter_map(|row| bpa1_cells(year, row, app)));
        report_payroll::record_withholding_export(&ports, &workspace.tenant, &workspace.user, year, table.len() - 1)
            .await?;
        let mut response =
            Download::new(format!("data-bpa1-{year}-bukan-dokumen-djp.csv"), csv_bytes(&table)?).into_response();
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));

        Ok(response)
    }
}

pub mod payroll_withholding_files {
    use laravel::http::{Download, header};
    use laravel::prelude::*;

    use crate::domains::payroll::delivery::http::requests::YearQuery;
    use crate::domains::payroll::delivery::http::responses::withholding_cells;
    use crate::domains::payroll::{ports, report_payroll};
    use crate::domains::statutory::SLIP_COLUMNS;
    use crate::shared::auth::access::permission;
    use crate::shared::files::spreadsheet::csv_bytes;
    use crate::shared::tenancy::workspace::Workspace;

    /// The year's figures of everyone whose year is settled, in the columns of Form 1721-A1. It is
    /// data for whoever files the slip: not the slip, and not a document of the tax office.
    pub async fn show(workspace: Workspace, Query(query): Query<YearQuery>) -> laravel::Result<Response> {
        workspace.authorize_company_wide(permission::STATUTORY_MANAGE).await?;
        let year = query
            .year
            .unwrap_or_else(|| i32::from(crate::shared::tenancy::today().year()));
        let ports = ports();
        let found = report_payroll::withholding(&ports, workspace.scope(), year).await?;
        let mut table = vec![SLIP_COLUMNS.map(str::to_owned).to_vec()];
        let app = &laravel::config().app.name;
        table.extend(found.rows.iter().filter_map(|row| withholding_cells(year, row, app)));
        report_payroll::record_withholding_export(&ports, &workspace.tenant, &workspace.user, year, table.len() - 1)
            .await?;
        let mut response = Download::new(
            format!("data-bukti-potong-{year}-bukan-dokumen-djp.csv"),
            csv_bytes(&table)?,
        )
        .into_response();
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));

        Ok(response)
    }
}
