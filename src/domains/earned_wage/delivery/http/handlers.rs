//! Earned wage: one's own withdrawals, and what HR and finance keep.

use laravel::validation::invalid;

use crate::domains::earned_wage::EarnedWageRefusal;
use crate::domains::integrations::UrlRefusal;

/// The refusal as a message under the field that can put it right.
fn refuse(refusal: EarnedWageRefusal) -> laravel::Result<()> {
    match refusal {
        EarnedWageRefusal::NotEnabled => {
            invalid!(amount => "Perusahaan belum mengaktifkan penarikan upah lebih awal.")
        }
        EarnedWageRefusal::NoRecord => {
            invalid!(amount => "Akun Anda belum terhubung ke data karyawan yang aktif. Hubungi HR.")
        }
        EarnedWageRefusal::NotEligible => {
            invalid!(amount => "Masa kerja Anda belum cukup untuk menarik upah lebih awal.")
        }
        EarnedWageRefusal::NoWage => {
            invalid!(amount => "Gaji Anda belum tercatat, jadi upah yang sudah Anda hasilkan belum bisa dihitung. Hubungi HR.")
        }
        EarnedWageRefusal::NeedsConsent => invalid!(amount => "Setujui syarat penarikan dulu."),
        EarnedWageRefusal::StaleTerms => {
            invalid!(terms_version => "Syarat sudah berubah. Muat ulang halaman dan baca syarat yang baru.")
        }
        EarnedWageRefusal::BadAmount => invalid!(amount => "Jumlah harus lebih dari nol."),
        EarnedWageRefusal::BadKey => invalid!(client_key => "Muat ulang halaman, lalu ajukan lagi."),
        EarnedWageRefusal::BelowMinimum => invalid!(amount => "Jumlah di bawah penarikan minimum."),
        EarnedWageRefusal::AboveMaximum => invalid!(amount => "Jumlah melebihi penarikan maksimum."),
        EarnedWageRefusal::TooManyInPeriod => {
            invalid!(amount => "Penarikan Anda di periode ini sudah mencapai batasnya.")
        }
        EarnedWageRefusal::OverLimit => invalid!(amount => "Jumlah melebihi batas yang bisa Anda tarik sekarang."),
        EarnedWageRefusal::BadPolicy => {
            invalid!(percent_cap => "Aturan penarikan tidak masuk akal: periksa batas, minimum, maksimum, dan biaya.")
        }
        EarnedWageRefusal::NeedsDeclaration => {
            invalid!(declared => "Centang pernyataan bahwa perusahaan memegang izin dan perjanjian dengan penyedia.")
        }
        EarnedWageRefusal::BadProvider => invalid!(provider => "Penyedia tidak dikenal."),
        EarnedWageRefusal::NeedsUrl => invalid!(provider_url => "Isi alamat penyedia."),
        EarnedWageRefusal::BadUrl(UrlRefusal::Malformed) => invalid!(provider_url => "Alamat tidak valid."),
        EarnedWageRefusal::BadUrl(UrlRefusal::Scheme) => {
            invalid!(provider_url => "Pakai alamat https. HTTP hanya untuk localhost saat pengembangan.")
        }
        EarnedWageRefusal::BadUrl(UrlRefusal::Credentials) => {
            invalid!(provider_url => "Jangan menaruh nama pengguna dan kata sandi di alamat.")
        }
        EarnedWageRefusal::BadUrl(UrlRefusal::Internal) => {
            invalid!(provider_url => "Alamat itu mengarah ke jaringan internal dan tidak diizinkan.")
        }
        EarnedWageRefusal::WeakSecret => {
            invalid!(secret => "Rahasia penandatangan wajib diisi dan paling sedikit 24 karakter.")
        }
        EarnedWageRefusal::UnknownWithdrawal => invalid!(withdrawal => "Penarikan itu tidak ada."),
        EarnedWageRefusal::WrongState => invalid!(withdrawal => "Penarikan ini tidak dalam keadaan yang bisa diubah."),
        EarnedWageRefusal::NeedsReason => invalid!(note => "Tulis catatannya."),
        EarnedWageRefusal::NotFailed => invalid!(withdrawal => "Hanya potongan yang gagal yang bisa diatur."),
    }
}

pub mod earned_wages {
    use laravel::inertia::{self, Page, props};

    use crate::domains::earned_wage::delivery::http::responses::PositionView;
    use crate::domains::earned_wage::{ports, request_withdrawal};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let position = request_withdrawal::position(&ports(), &workspace.tenant, &workspace.user).await?;

        Ok(inertia::render(
            "earned-wage/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                position => PositionView::from(&position),
                can => serde_json::json!({
                    "manage": workspace.can_company_wide(permission::EARNED_WAGE_MANAGE).await?,
                }),
            },
        ))
    }
}

pub mod earned_wage_consents {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::earned_wage::delivery::http::requests::ConsentForm;
    use crate::domains::earned_wage::{ports, request_withdrawal};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<ConsentForm>) -> laravel::Result<Redirect> {
        let agreed =
            request_withdrawal::agree(&ports(), &workspace.tenant, &workspace.user, form.terms_version).await?;
        if let Err(refusal) = agreed {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Persetujuan Anda dicatat.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod earned_wage_withdrawals {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::earned_wage::delivery::http::requests::WithdrawalForm;
    use crate::domains::earned_wage::delivery::http::responses::WithdrawalView;
    use crate::domains::earned_wage::{WithdrawalStatus, ports, request_withdrawal};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<WithdrawalForm>) -> laravel::Result<Redirect> {
        let made = request_withdrawal::withdraw(&ports(), &workspace.tenant, &workspace.user, form.command()).await?;
        match made {
            Err(refusal) => super::refuse(refusal)?,
            Ok(done) => {
                let message = match done.withdrawal.status {
                    WithdrawalStatus::Paid => "Penarikan dibayarkan oleh penyedia.",
                    WithdrawalStatus::Failed => {
                        "Penarikan tidak dibayarkan dan tidak dipotong dari gaji. Alasannya ada di rincian."
                    }
                    WithdrawalStatus::Requested | WithdrawalStatus::Unknown => {
                        "Penarikan dikirim, tetapi hasilnya belum diketahui. Status diperbarui otomatis."
                    }
                };
                inertia::flash("toast", message)?;
            }
        }

        Ok(Redirect::back().status(303))
    }

    /// One's own withdrawal, or any for whoever keeps the books; anyone else gets nothing.
    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let manages = workspace.can_company_wide(permission::EARNED_WAGE_MANAGE).await?;
        let shown = request_withdrawal::show(&ports(), &workspace.tenant, &workspace.user, id, manages).await?;
        let (withdrawal, names) = shown.or_abort(404)?;

        Ok(inertia::render(
            "earned-wage/Show",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                withdrawal => WithdrawalView::of(&withdrawal, &names),
                can => serde_json::json!({ "manage": manages }),
            },
        ))
    }
}

pub mod earned_wage_settings {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::earned_wage::delivery::http::requests::PolicyForm;
    use crate::domains::earned_wage::delivery::http::responses::PolicyView;
    use crate::domains::earned_wage::{manage_policy, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize_company_wide(permission::EARNED_WAGE_MANAGE).await?;
        let policy = manage_policy::policy(&ports(), workspace.scope()).await?;

        Ok(inertia::render(
            "earned-wage/Settings",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                policy => PolicyView::from(&policy),
                declaration => crate::domains::earned_wage::DECLARATION,
                local_allowed => !laravel::config().app.env.is_production(),
            },
        ))
    }

    pub async fn update(workspace: Workspace, Valid(form): Valid<PolicyForm>) -> laravel::Result<Redirect> {
        let command = match form.command() {
            Ok(command) => command,
            Err(refusal) => {
                super::refuse(refusal)?;
                return Ok(Redirect::back().status(303));
            }
        };
        let saved = manage_policy::save(&ports(), &workspace.tenant, &workspace.user, command).await?;
        if let Err(refusal) = saved {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Aturan penarikan upah disimpan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod earned_wage_exceptions {
    use laravel::inertia::{self, Page, props};

    use crate::domains::earned_wage::delivery::http::responses::WithdrawalView;
    use crate::domains::earned_wage::{ports, request_withdrawal};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize_company_wide(permission::EARNED_WAGE_MANAGE).await?;
        let (book, names) = request_withdrawal::book(&ports(), workspace.scope()).await?;
        let waiting: Vec<WithdrawalView> = book
            .iter()
            .filter(|one| one.needs_attention())
            .map(|one| WithdrawalView::of(one, &names))
            .collect();
        let closed: Vec<WithdrawalView> = book
            .iter()
            .filter(|one| !one.needs_attention() && one.closed_at.is_some())
            .take(50)
            .map(|one| WithdrawalView::of(one, &names))
            .collect();

        Ok(inertia::render(
            "earned-wage/Exceptions",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                waiting => waiting,
                closed => closed,
            },
        ))
    }
}

pub mod earned_wage_refreshes {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::earned_wage::delivery::http::requests::ActionForm;
    use crate::domains::earned_wage::{ports, request_withdrawal};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<ActionForm>,
    ) -> laravel::Result<Redirect> {
        workspace.authorize_company_wide(permission::EARNED_WAGE_MANAGE).await?;
        let asked = request_withdrawal::refresh(&ports(), &workspace.tenant, &workspace.user, id).await?;
        match asked {
            Ok(now) => inertia::flash("toast", format!("Status sekarang: {}.", now.status.as_str()))?,
            Err(refusal) => super::refuse(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod earned_wage_confirmations {
    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::domains::earned_wage::delivery::http::requests::ConfirmationForm;
    use crate::domains::earned_wage::{ports, request_withdrawal};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<ConfirmationForm>,
    ) -> laravel::Result<Redirect> {
        workspace.authorize_company_wide(permission::EARNED_WAGE_MANAGE).await?;
        let Some(found) = form.found() else {
            invalid!(found => "Pilih hasilnya.");
        };
        let done =
            request_withdrawal::confirm(&ports(), &workspace.tenant, &workspace.user, id, found, &form.note).await?;
        if let Err(refusal) = done {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Hasil penarikan dicatat.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod earned_wage_closures {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::earned_wage::delivery::http::requests::ClosureForm;
    use crate::domains::earned_wage::{ports, request_withdrawal};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<ClosureForm>,
    ) -> laravel::Result<Redirect> {
        workspace.authorize_company_wide(permission::EARNED_WAGE_MANAGE).await?;
        let done = request_withdrawal::close(&ports(), &workspace.tenant, &workspace.user, id, &form.note).await?;
        if let Err(refusal) = done {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Penarikan yang gagal ditutup.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod earned_wage_exposure {
    use laravel::inertia::{self, Page, props};

    use crate::domains::earned_wage::delivery::http::responses::ExposureView;
    use crate::domains::earned_wage::{ports, report_exposure};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize_company_wide(permission::EARNED_WAGE_MANAGE).await?;
        let exposure = report_exposure::report(&ports(), workspace.scope()).await?;

        Ok(inertia::render(
            "earned-wage/Exposure",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                exposure => ExposureView::from(&exposure),
            },
        ))
    }
}

pub mod earned_wage_exposure_exports {
    use laravel::http::{Download, header};
    use laravel::prelude::*;

    use crate::domains::earned_wage::{ports, report_exposure};
    use crate::shared::auth::access::permission;
    use crate::shared::files::spreadsheet::{csv_bytes, safe_cell};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace) -> laravel::Result<Response> {
        workspace.authorize_company_wide(permission::EARNED_WAGE_MANAGE).await?;
        let ports = ports();
        let (book, names) = crate::domains::earned_wage::request_withdrawal::book(&ports, workspace.scope()).await?;
        let mut rows: Vec<Vec<String>> = vec![
            [
                "Nomor",
                "Nama",
                "Periode",
                "Tanggal",
                "Jumlah",
                "Biaya",
                "Penanggung biaya",
                "Dipotong dari gaji",
                "Status",
                "Pemotongan",
                "Kesalahan terakhir",
            ]
            .map(str::to_owned)
            .to_vec(),
        ];
        for one in &book {
            let (number, name) = names.get(&one.employee_id).cloned().unwrap_or_default();
            rows.push(vec![
                safe_cell(&number),
                safe_cell(&name),
                one.period.clone(),
                one.requested_on.to_string(),
                one.amount.to_string(),
                one.fee.to_string(),
                one.fee_bearer.as_str().to_owned(),
                one.owed().to_string(),
                one.status.as_str().to_owned(),
                one.repayment.as_str().to_owned(),
                safe_cell(one.last_error.as_deref().unwrap_or_default()),
            ]);
        }
        report_exposure::record_export(&ports, &workspace.tenant, &workspace.user, book.len()).await?;
        let mut response = Download::new("eksposur-penarikan-upah.csv", csv_bytes(&rows)?).into_response();
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));

        Ok(response)
    }
}

/// The bearer routes of a phone: one's own earned wage, nothing of anyone else's.
pub mod api_earned_wage {
    use laravel::prelude::*;

    use crate::domains::earned_wage::delivery::http::responses::OwnPositionView;
    use crate::domains::earned_wage::{ports, request_withdrawal};
    use crate::shared::auth::access::permission;
    use crate::shared::errors::api_data;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace) -> laravel::Result<Response> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let position = request_withdrawal::position(&ports(), &workspace.tenant, &workspace.user).await?;

        Ok(api_data(OwnPositionView::from(&position)))
    }
}

pub mod api_earned_wage_consents {
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::earned_wage::delivery::http::requests::ConsentForm;
    use crate::domains::earned_wage::{ports, request_withdrawal};
    use crate::shared::errors::api_data;
    use crate::shared::tenancy::workspace::Workspace;

    /// Agreeing to a version again changes nothing, so it needs no key.
    pub async fn store(workspace: Workspace, Valid(form): Valid<ConsentForm>) -> laravel::Result<Response> {
        let agreed =
            request_withdrawal::agree(&ports(), &workspace.tenant, &workspace.user, form.terms_version).await?;
        if let Err(refusal) = agreed {
            super::refuse(refusal)?;
        }

        Ok(api_data(
            json!({ "consented": true, "terms_version": form.terms_version }),
        ))
    }
}

pub mod api_earned_wage_withdrawals {
    use laravel::axum::http::HeaderMap;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::earned_wage::delivery::http::requests::ApiWithdrawalForm;
    use crate::domains::earned_wage::delivery::http::responses::OwnWithdrawalView;
    use crate::domains::earned_wage::{Drawing, ports, request_withdrawal};
    use crate::domains::integrations::digest;
    use crate::shared::auth::access::permission;
    use crate::shared::errors::api_data;
    use crate::shared::events::idempotency::{done, guarded, key_of};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Response> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let position = request_withdrawal::position(&ports(), &workspace.tenant, &workspace.user).await?;
        let own: Vec<OwnWithdrawalView> = position.history.iter().map(OwnWithdrawalView::from).collect();

        Ok(api_data(own))
    }

    /// One of one's own, and nothing at all of anyone else's: not even for whoever keeps the books.
    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Response> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let shown = request_withdrawal::show(&ports(), &workspace.tenant, &workspace.user, id, false).await?;
        let (withdrawal, _) = shown.or_abort(404)?;

        Ok(api_data(OwnWithdrawalView::from(&withdrawal)))
    }

    /// The key a call carries is what makes a withdrawal one: the form's key is made from it, so
    /// that a call sent again after a lost answer finds the withdrawal the first one made.
    pub async fn store(
        workspace: Workspace,
        headers: HeaderMap,
        Valid(form): Valid<ApiWithdrawalForm>,
    ) -> laravel::Result<Response> {
        let asked = format!("POST /earned-wage/withdrawals {}", form.amount);

        guarded(
            &workspace.tenant,
            &workspace.user.sub,
            &headers,
            &asked,
            &[],
            async || {
                let key = key_of(&headers).unwrap_or_default();
                let drawing = Drawing {
                    amount: form.amount,
                    client_key: format!("api-{}", &digest(key.as_bytes())[..40]),
                };
                let made = request_withdrawal::withdraw(&ports(), &workspace.tenant, &workspace.user, drawing).await?;
                match made {
                    Err(refusal) => Err(super::refuse(refusal).expect_err("a refusal is an error")),
                    Ok(made) => Ok(done(
                        201,
                        json!({ "withdrawal": OwnWithdrawalView::from(&made.withdrawal), "replayed": made.replayed }),
                    )),
                }
            },
        )
        .await
    }
}
