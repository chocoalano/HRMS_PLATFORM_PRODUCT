//! The payroll simulation, the salaries it reads and its cut-off.

use laravel::validation::invalid;

use crate::domains::payroll::PayrollRefusal;

fn refuse(refusal: PayrollRefusal) -> laravel::Result<()> {
    match refusal {
        PayrollRefusal::UnknownEmployee => invalid!(employee_id => "Karyawan itu tidak ditemukan."),
        PayrollRefusal::NoWage => invalid!(basic => "Gaji pokok harus lebih dari nol."),
        PayrollRefusal::BadCutoff => invalid!(cutoff_day => "Tanggal cut-off antara 1 dan 28."),
        PayrollRefusal::BadMonth => invalid!(month => "Bulan tidak valid."),
    }
}

/// The month asked for, or the one today is in.
fn month_of(asked: Option<String>) -> String {
    asked
        .filter(|month| !month.is_empty())
        .unwrap_or_else(|| laravel::now().date().strftime("%Y-%m").to_string())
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
