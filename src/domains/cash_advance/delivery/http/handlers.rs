//! Cash advances: one's own, and what HR and finance keep.

use laravel::validation::invalid;

use crate::domains::approvals::{Actor, ApprovalRefusal, Reply, Subject, run_approvals};
use crate::domains::cash_advance::delivery::http::requests::DecisionForm;
use crate::domains::cash_advance::delivery::http::responses::AdvanceView;
use crate::domains::cash_advance::request_cash_advance::{Line, Refused};
use crate::domains::cash_advance::{CashAdvanceRefusal, Ports, ports, request_cash_advance};
use crate::domains::organization::{Person, manage_delegations};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::TenantScope;
use crate::shared::tenancy::workspace::Workspace;

/// Whoever keeps the books of advances: HR's manager, or finance.
async fn keeps(workspace: &Workspace) -> laravel::Result<bool> {
    Ok(workspace.can_company_wide(permission::CASH_ADVANCE_MANAGE).await?
        || workspace.can_company_wide(permission::PAYROLL_MANAGE).await?)
}

async fn actor(ports: &impl Ports, workspace: &Workspace) -> laravel::Result<Actor> {
    let me = manage_delegations::person_of(ports.organization(), workspace.scope(), workspace.user.id).await?;
    let manages = if workspace.can(permission::CASH_ADVANCE_MANAGE).await? {
        vec![Subject::CashAdvance]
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

/// Advances with names and how far approval is, the newest first.
async fn advance_views(ports: &impl Ports, scope: TenantScope, lines: Vec<Line>) -> laravel::Result<Vec<AdvanceView>> {
    let names = request_cash_advance::names(ports, scope).await?;
    let ids: Vec<u64> = lines.iter().map(|line| line.advance.id).collect();
    let approvals = run_approvals::of(ports.approvals(), scope, Subject::CashAdvance, &ids).await?;
    let mut views: Vec<AdvanceView> = lines
        .into_iter()
        .map(|line| AdvanceView::of(line, &names, &approvals))
        .collect();
    views.sort_by_key(|view| std::cmp::Reverse(view.id));

    Ok(views)
}

/// The refusal as a message under the field that can put it right.
fn refuse(refusal: CashAdvanceRefusal) -> laravel::Result<()> {
    match refusal {
        CashAdvanceRefusal::NoRecord => {
            invalid!(principal => "Akun Anda belum terhubung ke data karyawan yang aktif. Hubungi HR.")
        }
        CashAdvanceRefusal::NotEligible => {
            invalid!(principal => "Masa kerja Anda belum cukup untuk mengajukan kasbon.")
        }
        CashAdvanceRefusal::NoSalary => {
            invalid!(principal => "Gaji Anda belum tercatat, jadi batas kasbon belum bisa dihitung. Hubungi HR.")
        }
        CashAdvanceRefusal::BadAmount => invalid!(principal => "Jumlah harus lebih dari nol."),
        CashAdvanceRefusal::OverCeiling => {
            invalid!(principal => "Jumlah melebihi sisa batas kasbon Anda. Kasbon yang belum lunas ikut dihitung.")
        }
        CashAdvanceRefusal::NoLongerWithinCeiling => {
            invalid!(decision => "Bersama kasbon lain yang belum lunas, jumlah ini tidak lagi dalam batas kasbon karyawan. Tolak pengajuannya.")
        }
        CashAdvanceRefusal::BadTenor => invalid!(tenor => "Lama cicilan melebihi batas yang berlaku."),
        CashAdvanceRefusal::TooManyOpen => invalid!(principal => "Kasbon Anda sebelumnya belum lunas."),
        CashAdvanceRefusal::BadTerms => invalid!(ceiling_months => "Aturan kasbon tidak masuk akal."),
        CashAdvanceRefusal::BadDate => {
            invalid!(on => "Tanggal pencairan tidak boleh di masa depan atau lebih dari 30 hari lalu.")
        }
        CashAdvanceRefusal::UnknownAdvance => invalid!(advance => "Kasbon itu tidak ada."),
        CashAdvanceRefusal::UnknownInstallment => invalid!(installment => "Cicilan itu tidak ada."),
        CashAdvanceRefusal::NotPending => invalid!(advance => "Kasbon ini sudah diputuskan atau dibatalkan."),
        CashAdvanceRefusal::NotTheirs => invalid!(advance => "Anda tidak bisa membatalkan kasbon ini."),
        CashAdvanceRefusal::NotApproved => invalid!(reference => "Hanya kasbon yang disetujui yang bisa dicairkan."),
        CashAdvanceRefusal::NotActive => invalid!(reference => "Kasbon ini tidak sedang dicicil."),
        CashAdvanceRefusal::Departed => {
            invalid!(
                reference => "Karyawan ini sudah tidak aktif, jadi kasbon tidak bisa dicairkan.",
                decision => "Karyawan ini sudah tidak aktif. Tolak pengajuannya."
            )
        }
        CashAdvanceRefusal::InPayroll => {
            invalid!(reference => "Ada cicilan yang sedang masuk periode payroll. Selesaikan periodenya dulu.")
        }
        CashAdvanceRefusal::NotFailed => invalid!(installment => "Hanya cicilan yang gagal dipotong yang bisa diatur."),
        CashAdvanceRefusal::NeedsReason => invalid!(reason => "Tulis alasannya."),
        CashAdvanceRefusal::BadInterest => {
            invalid!(interest_bps_per_year => "Bunga tidak boleh melebihi batas bunga, dan batasnya paling tinggi 100% per tahun.")
        }
    }
}

fn refuse_answer(refusal: ApprovalRefusal) -> laravel::Result<()> {
    match refusal {
        ApprovalRefusal::ReasonRequired => invalid!(note => "Tulis alasan penolakannya."),
        ApprovalRefusal::NotTheirs => invalid!(decision => "Bukan giliran Anda memutuskan kasbon ini."),
        ApprovalRefusal::Stale => {
            invalid!(decision => "Kasbon ini sudah pindah ke tingkat berikutnya. Muat ulang halaman.")
        }
        ApprovalRefusal::NotFound | ApprovalRefusal::NotPending => {
            invalid!(decision => "Kasbon ini sudah diputuskan atau dibatalkan.")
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

    match request_cash_advance::decide(&ports, &workspace.tenant, &workspace.user, &actor, id, reply).await? {
        Err(Refused::CashAdvance(refusal)) => refuse(refusal),
        Err(Refused::Approval(refusal)) => refuse_answer(refusal),
        Ok(()) => Ok(()),
    }
}

pub mod cash_advances {
    use laravel::inertia::{self, Page, props};

    use crate::domains::cash_advance::delivery::http::responses::PolicyView;
    use crate::domains::cash_advance::{ports, request_cash_advance};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        let keeps = super::keeps(&workspace).await?;
        if !keeps {
            workspace.authorize(permission::SELF_VIEW).await?;
        }
        let ports = ports();
        let scope = workspace.scope();
        let me = super::me(&ports, &workspace).await?;
        let mine = match &me {
            Some(person) => {
                let lines = request_cash_advance::lines_for(&ports, scope, person.id).await?;
                super::advance_views(&ports, scope, lines).await?
            }
            None => Vec::new(),
        };
        let book = if keeps {
            let lines = request_cash_advance::lines_all(&ports, scope).await?;
            super::advance_views(&ports, scope, lines).await?
        } else {
            Vec::new()
        };
        let policy = request_cash_advance::policy(&ports, scope).await?;
        let available = match &me {
            Some(person) => request_cash_advance::available(&ports, scope, person).await?,
            None => None,
        };
        let outstanding = if keeps {
            request_cash_advance::outstanding(&ports, scope).await?
        } else {
            0
        };

        Ok(inertia::render(
            "cash-advance/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                linked => me.is_some(),
                advances => mine,
                available => available,
                book => book,
                policy => PolicyView::from(policy),
                outstanding => outstanding,
                can => serde_json::json!({
                    "keep": keeps,
                    "policy": workspace.can_company_wide(permission::CASH_ADVANCE_MANAGE).await?,
                }),
            },
        ))
    }
}

pub mod cash_advance_requests {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::cash_advance::delivery::http::requests::{AdvanceForm, Removal};
    use crate::domains::cash_advance::{ports, request_cash_advance};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<AdvanceForm>) -> laravel::Result<Redirect> {
        let made = request_cash_advance::request(&ports(), &workspace.tenant, &workspace.user, form.command()).await?;
        if let Err(refusal) = made {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Kasbon diajukan.")?;

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<Removal>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let actor = super::actor(&ports, &workspace).await?;
        let taken = request_cash_advance::cancel(&ports, &workspace.tenant, &workspace.user, &actor, id).await?;
        if let Err(refusal) = taken {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Kasbon dibatalkan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod cash_advance_decisions {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::cash_advance::delivery::http::requests::DecisionForm;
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

pub mod cash_advance_disbursements {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::cash_advance::delivery::http::requests::DisbursementForm;
    use crate::domains::cash_advance::{ports, request_cash_advance};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<DisbursementForm>,
    ) -> laravel::Result<Redirect> {
        let paid =
            request_cash_advance::disburse(&ports(), &workspace.tenant, &workspace.user, id, form.command()).await?;
        if let Err(refusal) = paid {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Kasbon dicairkan. Cicilan mulai bulan depan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod cash_advance_settlements {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::cash_advance::delivery::http::requests::SettlementForm;
    use crate::domains::cash_advance::{ports, request_cash_advance};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<SettlementForm>,
    ) -> laravel::Result<Redirect> {
        let settled =
            request_cash_advance::settle_early(&ports(), &workspace.tenant, &workspace.user, id, &form.reference)
                .await?;
        if let Err(refusal) = settled {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Kasbon dilunasi.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod cash_advance_postponements {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::cash_advance::delivery::http::requests::PostponementForm;
    use crate::domains::cash_advance::{ports, request_cash_advance};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<PostponementForm>,
    ) -> laravel::Result<Redirect> {
        let moved = request_cash_advance::postpone(&ports(), &workspace.tenant, &workspace.user, id).await?;
        if let Err(refusal) = moved {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Cicilan digeser ke akhir jadwal.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod cash_advance_waivers {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::cash_advance::delivery::http::requests::WaiverForm;
    use crate::domains::cash_advance::{ports, request_cash_advance};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<WaiverForm>,
    ) -> laravel::Result<Redirect> {
        let waived =
            request_cash_advance::waive(&ports(), &workspace.tenant, &workspace.user, id, &form.reason).await?;
        if let Err(refusal) = waived {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Cicilan dibebaskan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod cash_advance_policies {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::cash_advance::delivery::http::requests::PolicyForm;
    use crate::domains::cash_advance::{ports, request_cash_advance};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(workspace: Workspace, Valid(form): Valid<PolicyForm>) -> laravel::Result<Redirect> {
        let saved =
            request_cash_advance::save_policy(&ports(), &workspace.tenant, &workspace.user, form.policy()).await?;
        if let Err(refusal) = saved {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Aturan kasbon disimpan.")?;

        Ok(Redirect::back().status(303))
    }
}
