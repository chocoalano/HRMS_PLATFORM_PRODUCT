//! Reimbursement: one's own claims, and what HR keeps.

use laravel::time::ToSpan;
use laravel::time::civil::Date;
use laravel::validation::invalid;

use crate::domains::approvals::{Actor, ApprovalRefusal, Reply, Subject, run_approvals};
use crate::domains::organization::{Person, manage_delegations};
use crate::domains::reimbursement::delivery::http::requests::DecisionForm;
use crate::domains::reimbursement::delivery::http::responses::ClaimView;
use crate::domains::reimbursement::request_reimbursement::Refused;
use crate::domains::reimbursement::{Claim, Ports, ReimbursementRefusal, ports, request_reimbursement};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::TenantScope;
use crate::shared::tenancy::workspace::Workspace;

async fn actor(ports: &impl Ports, workspace: &Workspace) -> laravel::Result<Actor> {
    let me = manage_delegations::person_of(ports.organization(), workspace.scope(), workspace.user.id).await?;
    let manages = if workspace.can(permission::REIMBURSEMENT_MANAGE).await? {
        vec![Subject::Reimbursement]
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
            .filter(|person| !person.has_left),
    )
}

/// The refusal of a receipt sent to be read, as a message under the file.
fn refuse_receipt(refusal: ReimbursementRefusal) -> laravel::Result<()> {
    match refusal {
        ReimbursementRefusal::NoRecord => {
            invalid!(receipt => "Akun Anda belum terhubung ke data karyawan yang aktif. Hubungi HR.")
        }
        _ => invalid!(receipt => "Struk harus berisi dan paling besar 5 MB."),
    }
}

/// The days a list covers: what was spent lately.
fn listed() -> laravel::Result<(Date, Date)> {
    let today = crate::shared::tenancy::today();

    Ok((today.checked_sub(365.days())?, today))
}

/// Claims with names and how far approval is, the newest first.
async fn claim_views(ports: &impl Ports, scope: TenantScope, claims: Vec<Claim>) -> laravel::Result<Vec<ClaimView>> {
    let names = request_reimbursement::names(ports, scope).await?;
    let categories = request_reimbursement::categories(ports, scope)
        .await?
        .into_iter()
        .map(|category| (category.id, category.name))
        .collect();
    let ids: Vec<u64> = claims.iter().map(|claim| claim.id).collect();
    let approvals = run_approvals::of(ports.approvals(), scope, Subject::Reimbursement, &ids).await?;
    let mut views: Vec<ClaimView> = claims
        .into_iter()
        .map(|claim| ClaimView::of(claim, &names, &categories, &approvals))
        .collect();
    views.sort_by_key(|view| std::cmp::Reverse(view.id));

    Ok(views)
}

/// The refusal as a message under the field that can put it right.
fn refuse(refusal: ReimbursementRefusal) -> laravel::Result<()> {
    match refusal {
        ReimbursementRefusal::NoRecord => {
            invalid!(category_id => "Akun Anda belum terhubung ke data karyawan yang aktif. Hubungi HR.")
        }
        ReimbursementRefusal::UnknownCategory => invalid!(category_id => "Kategori itu tidak ada."),
        ReimbursementRefusal::Archived => invalid!(category_id => "Kategori itu sudah tidak dipakai."),
        ReimbursementRefusal::NotEligible => {
            invalid!(category_id => "Masa kerja Anda belum cukup untuk kategori ini.")
        }
        ReimbursementRefusal::BadAmount => invalid!(amount => "Jumlah harus lebih dari nol."),
        ReimbursementRefusal::FutureDate => invalid!(expense_date => "Tanggal pengeluaran tidak boleh di masa depan."),
        ReimbursementRefusal::TooOld => {
            invalid!(expense_date => "Klaim paling lambat diajukan 60 hari setelah pengeluaran.")
        }
        ReimbursementRefusal::NeedsReceipt => invalid!(receipt => "Kategori ini wajib disertai struk."),
        ReimbursementRefusal::BadReceipt => invalid!(receipt => "Struk kosong atau lebih dari 5 MB."),
        ReimbursementRefusal::OverClaimLimit => {
            invalid!(amount => "Jumlah melebihi batas per klaim kategori ini.")
        }
        ReimbursementRefusal::OverMonthLimit => {
            invalid!(amount => "Jumlah melebihi sisa batas bulan itu untuk kategori ini.")
        }
        ReimbursementRefusal::OverYearLimit => {
            invalid!(amount => "Jumlah melebihi sisa batas tahun itu untuk kategori ini.")
        }
        ReimbursementRefusal::DuplicateReceipt => {
            invalid!(receipt => "Struk ini sudah dipakai pada klaim lain.")
        }
        ReimbursementRefusal::DuplicateClaim => {
            invalid!(amount => "Klaim dengan kategori, tanggal, dan jumlah yang sama sudah ada.")
        }
        ReimbursementRefusal::DuplicateName => invalid!(name => "Nama kategori itu sudah dipakai."),
        ReimbursementRefusal::BadLimit => invalid!(per_claim => "Batas harus lebih dari nol."),
        ReimbursementRefusal::UnknownClaim => invalid!(claim => "Klaim itu tidak ada."),
        ReimbursementRefusal::NotPending => invalid!(claim => "Klaim ini sudah diputuskan atau dibatalkan."),
        ReimbursementRefusal::NotTheirs => invalid!(claim => "Anda tidak bisa membatalkan klaim ini."),
        ReimbursementRefusal::NotApproved => invalid!(claim => "Hanya klaim yang disetujui yang bisa dibayar."),
        ReimbursementRefusal::InPayroll => {
            invalid!(claim => "Klaim ini sudah masuk periode payroll dan dibayar lewat payroll.")
        }
        ReimbursementRefusal::BadApprovedAmount => {
            invalid!(approved_amount => "Jumlah yang disetujui harus lebih dari nol dan tidak lebih dari yang diajukan.")
        }
        ReimbursementRefusal::NeedsReason => {
            invalid!(note => "Tulis alasan menyetujui lebih kecil dari yang diajukan.")
        }
    }
}

/// The refusal of an answer, under the fields the approver sees: a sum that would go over a limit is
/// told under the sum they agreed to, not under the claim's own.
fn refuse_decision(refusal: ReimbursementRefusal) -> laravel::Result<()> {
    match refusal {
        ReimbursementRefusal::OverClaimLimit => {
            invalid!(approved_amount => "Jumlah melebihi batas per klaim kategori ini.")
        }
        ReimbursementRefusal::OverMonthLimit => {
            invalid!(approved_amount => "Jumlah melebihi sisa batas bulan itu, karena yang lain sudah memakainya.")
        }
        ReimbursementRefusal::OverYearLimit => {
            invalid!(approved_amount => "Jumlah melebihi sisa batas tahun itu, karena yang lain sudah memakainya.")
        }
        ReimbursementRefusal::NotPending | ReimbursementRefusal::UnknownClaim => {
            invalid!(decision => "Klaim ini sudah diputuskan atau dibatalkan.")
        }
        other => refuse(other),
    }
}

fn refuse_answer(refusal: ApprovalRefusal) -> laravel::Result<()> {
    match refusal {
        ApprovalRefusal::ReasonRequired => invalid!(note => "Tulis alasan penolakannya."),
        ApprovalRefusal::NotTheirs => invalid!(decision => "Bukan giliran Anda memutuskan klaim ini."),
        ApprovalRefusal::Stale => {
            invalid!(decision => "Klaim ini sudah pindah ke tingkat berikutnya. Muat ulang halaman.")
        }
        ApprovalRefusal::NotFound | ApprovalRefusal::NotPending => {
            invalid!(decision => "Klaim ini sudah diputuskan atau dibatalkan.")
        }
    }
}

async fn answer(workspace: &Workspace, id: u64, form: &DecisionForm) -> laravel::Result<()> {
    let ports = ports();
    let actor = actor(&ports, workspace).await?;
    let reply = Reply {
        level: form.level,
        approved: form.approved,
        note: form.note.as_deref(),
    };

    let decided = request_reimbursement::decide(
        &ports,
        &workspace.tenant,
        &workspace.user,
        &actor,
        id,
        reply,
        form.approved_amount,
    )
    .await?;

    match decided {
        Err(Refused::Reimbursement(refusal)) => refuse_decision(refusal),
        Err(Refused::Approval(refusal)) => refuse_answer(refusal),
        Ok(()) => Ok(()),
    }
}

pub mod reimbursements {
    use laravel::inertia::{self, Page, props};

    use crate::domains::reimbursement::delivery::http::responses::CategoryView;
    use crate::domains::reimbursement::{ports, request_reimbursement};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        let manage = workspace.can(permission::REIMBURSEMENT_MANAGE).await?;
        if !manage {
            workspace.authorize(permission::SELF_VIEW).await?;
        }
        let ports = ports();
        let scope = workspace.scope();
        let me = super::me(&ports, &workspace).await?;
        let (from, to) = super::listed()?;
        let mine = match &me {
            Some(person) => {
                let claims = request_reimbursement::claims_of(&ports, scope, person.id).await?;
                super::claim_views(&ports, scope, claims).await?
            }
            None => Vec::new(),
        };
        let book = if manage {
            let claims = request_reimbursement::claims_between(&ports, scope, from, to).await?;
            super::claim_views(&ports, scope, claims).await?
        } else {
            Vec::new()
        };
        let categories: Vec<CategoryView> = request_reimbursement::categories(&ports, scope)
            .await?
            .into_iter()
            .filter(|category| manage || !category.archived)
            .map(CategoryView::from)
            .collect();

        Ok(inertia::render(
            "reimbursement/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                linked => me.is_some(),
                claims => mine,
                book => book,
                categories => categories,
                reader_on => crate::domains::integrations::read_receipt::settings(
                    &crate::domains::integrations::ports(),
                    scope,
                )
                .await?
                .enabled,
                can => serde_json::json!({ "manage": manage }),
            },
        ))
    }
}

pub mod reimbursement_claims {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::reimbursement::delivery::http::requests::{ClaimForm, Removal};
    use crate::domains::reimbursement::{ports, request_reimbursement};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<ClaimForm>) -> laravel::Result<Redirect> {
        let asked = form.command().await?;
        let made = request_reimbursement::request(&ports(), &workspace.tenant, &workspace.user, asked).await?;
        if let Err(refusal) = made {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Klaim diajukan.")?;

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<Removal>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let actor = super::actor(&ports, &workspace).await?;
        let taken = request_reimbursement::cancel(&ports, &workspace.tenant, &workspace.user, &actor, id).await?;
        if let Err(refusal) = taken {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Klaim dibatalkan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod reimbursement_receipt_readings {
    use laravel::inertia;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::reimbursement::delivery::http::requests::ReadingForm;
    use crate::domains::reimbursement::read_receipt::Proposal;
    use crate::domains::reimbursement::{Unreadable, ports, read_receipt};
    use crate::shared::tenancy::workspace::Workspace;

    /// Reads a receipt for the form. What comes back is a proposal, shown once; a reader that is off
    /// or fails is a message, and never stops the claim.
    pub async fn store(workspace: Workspace, Valid(form): Valid<ReadingForm>) -> laravel::Result<Redirect> {
        let receipt = form.receipt().await?;
        let read = read_receipt::read(&ports(), &workspace.tenant, &workspace.user, &receipt).await?;
        let reading = match read {
            Err(refusal) => {
                super::refuse_receipt(refusal)?;
                return Ok(Redirect::back().status(303));
            }
            Ok(Proposal::Read(reading)) => json!({
                "status": "read",
                "merchant": reading.merchant,
                "date": reading.date.map(|day| day.to_string()),
                "total": reading.total,
                "confidence": reading.confidence_bps.map(|bps| f64::from(bps) / 10_000.0),
            }),
            Ok(Proposal::Without(why)) => json!({
                "status": match why {
                    Unreadable::Disabled => "disabled",
                    Unreadable::Failed => "failed",
                    Unreadable::Nothing => "nothing",
                },
            }),
        };
        inertia::flash("receipt_reading", reading)?;

        Ok(Redirect::back().status(303))
    }
}

/// A receipt read for a phone's claim form. Only a proposal comes back: nothing is kept on a claim,
/// and the person decides what goes into the form.
pub mod api_receipt_readings {
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::reimbursement::delivery::http::requests::ReadingForm;
    use crate::domains::reimbursement::read_receipt::Proposal;
    use crate::domains::reimbursement::{Unreadable, ports, read_receipt};
    use crate::shared::errors::api_data;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<ReadingForm>) -> laravel::Result<Response> {
        let receipt = form.receipt().await?;
        let read = read_receipt::read(&ports(), &workspace.tenant, &workspace.user, &receipt).await?;
        let reading = match read {
            Err(refusal) => {
                super::refuse_receipt(refusal)?;
                unreachable!("a refusal is an error")
            }
            Ok(Proposal::Read(reading)) => json!({
                "status": "read",
                "proposal": true,
                "merchant": reading.merchant,
                "date": reading.date.map(|day| day.to_string()),
                "total": reading.total,
                "confidence": reading.confidence_bps.map(|bps| f64::from(bps) / 10_000.0),
            }),
            Ok(Proposal::Without(why)) => json!({
                "status": match why {
                    Unreadable::Disabled => "disabled",
                    Unreadable::Failed => "failed",
                    Unreadable::Nothing => "nothing",
                },
                "proposal": false,
            }),
        };

        Ok(api_data(reading))
    }
}

pub mod reimbursement_decisions {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::reimbursement::delivery::http::requests::DecisionForm;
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

pub mod reimbursement_receipts {
    use laravel::http::{Download, header};
    use laravel::prelude::*;

    use crate::domains::reimbursement::{ports, request_reimbursement};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Response> {
        let ports = ports();
        let actor = super::actor(&ports, &workspace).await?;
        let (name, contents) = request_reimbursement::receipt(&ports, &workspace.tenant, &workspace.user, &actor, id)
            .await?
            .or_abort(404)?;
        let mut response = Download::new(name, contents).into_response();
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));

        Ok(response)
    }
}

pub mod reimbursement_payments {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::reimbursement::delivery::http::requests::PaymentForm;
    use crate::domains::reimbursement::{ports, request_reimbursement};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<PaymentForm>,
    ) -> laravel::Result<Redirect> {
        let paid =
            request_reimbursement::mark_paid(&ports(), &workspace.tenant, &workspace.user, id, &form.reference).await?;
        if let Err(refusal) = paid {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Klaim ditandai dibayar.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod reimbursement_categories {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::reimbursement::delivery::http::requests::{CategoryForm, Removal};
    use crate::domains::reimbursement::{ports, request_reimbursement};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<CategoryForm>) -> laravel::Result<Redirect> {
        let saved =
            request_reimbursement::save_category(&ports(), &workspace.tenant, &workspace.user, None, form.details())
                .await?;
        if let Err(refusal) = saved {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Kategori disimpan.")?;

        Ok(Redirect::back().status(303))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<CategoryForm>,
    ) -> laravel::Result<Redirect> {
        let saved = request_reimbursement::save_category(
            &ports(),
            &workspace.tenant,
            &workspace.user,
            Some(id),
            form.details(),
        )
        .await?;
        if let Err(refusal) = saved {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Kategori disimpan.")?;

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<Removal>,
    ) -> laravel::Result<Redirect> {
        workspace
            .authorize_company_wide(crate::shared::auth::access::permission::REIMBURSEMENT_MANAGE)
            .await?;
        let archived =
            request_reimbursement::archive_category(&ports(), &workspace.tenant, &workspace.user, id).await?;
        if let Err(refusal) = archived {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Kategori diarsipkan.")?;

        Ok(Redirect::back().status(303))
    }
}
