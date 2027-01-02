//! The rates of BPJS and PPh 21, what is kept about each employee, and the holidays THR is paid for.

use laravel::validation::invalid;

use crate::domains::statutory::StatutoryRefusal;

fn refuse(refusal: StatutoryRefusal) -> laravel::Result<()> {
    match refusal {
        StatutoryRefusal::UnknownEmployee => invalid!(status => "Karyawan itu tidak ditemukan."),
        StatutoryRefusal::BadStatus => invalid!(
            status => format!("Status PTKP tidak didukung. {} hanya mengenal TK/0 sampai TK/3 dan K/0 sampai K/3: PP 58/2023 Pasal 2 ayat (4) hanya menggolongkan delapan status itu ke tarif efektif bulanan, dan templat bukti potong BPA1 dari DJP juga tidak punya K/I. Status K/I (penghasilan istri digabung) dan HB belum didukung; tanyakan ke konsultan pajak atau DJP.", laravel::config().app.name)
        ),
        StatutoryRefusal::BadResidency => invalid!(residency => "Status subjek pajak tidak dikenal."),
        StatutoryRefusal::BadDomesticDates => invalid!(
            domestic_until => "Tanggal berakhir harus sesudah tanggal mulai, dan keduanya di tahun pajak yang sama."
        ),
        StatutoryRefusal::GrossUpNeedsBorne => invalid!(
            gross_up => "Gross-up hanya untuk karyawan yang pajaknya ditanggung perusahaan. Centang dulu pajak ditanggung perusahaan."
        ),
        StatutoryRefusal::BadRate => {
            invalid!(value => "Jenis, kode, atau nilai tarif tidak sesuai. Periksa isian dan contoh di halaman.")
        }
        StatutoryRefusal::BadTable(line) => {
            invalid!(text => format!("Baris {line} tidak terbaca. Tulis batas atas, titik koma, lalu tarif."))
        }
        StatutoryRefusal::BrokenTable => invalid!(
            text => "Batas atas harus naik dan hanya baris terakhir yang tanpa batas atas."
        ),
        StatutoryRefusal::NeedsSource => invalid!(source => "Tulis peraturan sumbernya."),
        StatutoryRefusal::RateExists => invalid!(
            effective_from => "Tarif itu sudah ada pada tanggal tersebut. Tarif tidak pernah ditimpa: pakai tanggal berlaku yang baru."
        ),
        StatutoryRefusal::BadRiskClass => invalid!(risk_class => "Kelas risiko antara 1 dan 5."),
        StatutoryRefusal::NoRates => invalid!(enabled => "Muat tarif bawaan atau isi tarif dulu sebelum mengaktifkan."),
        StatutoryRefusal::NeedsReason => invalid!(left_out => "Tulis alasan untuk tiap iuran yang dikecualikan."),
        StatutoryRefusal::BadKind => invalid!(left_out => "Jenis iuran tidak dikenal."),
        StatutoryRefusal::BadPeriod => invalid!(period => "Periode berbentuk YYYY-MM."),
        StatutoryRefusal::UnknownEvent => invalid!(holiday => "Hari raya itu tidak ada."),
    }
}

pub mod statutory_rates {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::statutory::delivery::http::requests::RateForm;
    use crate::domains::statutory::delivery::http::responses::groups;
    use crate::domains::statutory::{manage_rates, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize_company_wide(permission::STATUTORY_MANAGE).await?;
        let found = manage_rates::overview(&ports(), workspace.scope()).await?;
        let today = crate::shared::tenancy::today();
        let grouped = groups(&found.rows, today);
        let unverified = grouped.iter().filter(|group| !group.verified).count();

        Ok(inertia::render(
            "statutory/Rates",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                settings => serde_json::json!({
                    "enabled": found.settings.enabled,
                    "risk_class": found.settings.risk_class,
                }),
                groups => grouped,
                unverified => unverified,
                has_rates => !found.rows.is_empty(),
            },
        ))
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<RateForm>) -> laravel::Result<Redirect> {
        let command = match form.command() {
            Ok(command) => command,
            Err(refusal) => {
                super::refuse(refusal)?;
                return Ok(Redirect::back().status(303));
            }
        };
        let added = manage_rates::add_rate(&ports(), &workspace.tenant, &workspace.user, command).await?;
        if let Err(refusal) = added {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Tarif ditambahkan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod statutory_rate_tables {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::statutory::delivery::http::requests::TableForm;
    use crate::domains::statutory::{manage_rates, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<TableForm>) -> laravel::Result<Redirect> {
        let command = match form.command() {
            Ok(command) => command,
            Err(refusal) => {
                super::refuse(refusal)?;
                return Ok(Redirect::back().status(303));
            }
        };
        let added = manage_rates::add_table(&ports(), &workspace.tenant, &workspace.user, command).await?;
        match added {
            Ok(rows) => inertia::flash("toast", format!("{rows} baris tarif ditambahkan."))?,
            Err(refusal) => super::refuse(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod statutory_default_rates {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::statutory::delivery::http::requests::ActionForm;
    use crate::domains::statutory::{manage_rates, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(_): Valid<ActionForm>) -> laravel::Result<Redirect> {
        let loaded = manage_rates::load_defaults(&ports(), &workspace.tenant, &workspace.user).await?;
        match loaded {
            Ok(0) => inertia::flash("toast", "Tarif bawaan sudah termuat semua.")?,
            Ok(rows) => inertia::flash("toast", format!("{rows} baris tarif bawaan dimuat."))?,
            Err(refusal) => super::refuse(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod statutory_settings {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::statutory::delivery::http::requests::SettingsForm;
    use crate::domains::statutory::{Settings, manage_settings, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(workspace: Workspace, Valid(form): Valid<SettingsForm>) -> laravel::Result<Redirect> {
        let settings = Settings {
            enabled: form.enabled.unwrap_or(false),
            risk_class: u8::try_from(form.risk_class).unwrap_or(0),
        };
        let saved = manage_settings::save(&ports(), &workspace.tenant, &workspace.user, settings).await?;
        if let Err(refusal) = saved {
            super::refuse(refusal)?;
        }
        inertia::flash(
            "toast",
            "Pengaturan disimpan. Berlaku untuk pratinjau yang disusun berikutnya.",
        )?;

        Ok(Redirect::back().status(303))
    }
}

pub mod statutory_employees {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::statutory::delivery::http::requests::EmployeeForm;
    use crate::domains::statutory::delivery::http::responses::EmployeeView;
    use crate::domains::statutory::{ContributionKind, PTKP_STATUSES, manage_employees, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize_company_wide(permission::STATUTORY_MANAGE).await?;
        let rows = manage_employees::employees(&ports(), workspace.scope()).await?;

        Ok(inertia::render(
            "statutory/Employees",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                employees => rows.into_iter().map(EmployeeView::from).collect::<Vec<_>>(),
                statuses => PTKP_STATUSES,
                kinds => ContributionKind::ALL.map(ContributionKind::as_str),
            },
        ))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<EmployeeForm>,
    ) -> laravel::Result<Redirect> {
        let saved = manage_employees::save(&ports(), &workspace.tenant, &workspace.user, id, form.command()).await?;
        if let Err(refusal) = saved {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Data pajak karyawan disimpan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod statutory_holidays {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::statutory::delivery::http::requests::{ActionForm, HolidayForm};
    use crate::domains::statutory::delivery::http::responses::HolidayView;
    use crate::domains::statutory::{manage_thr, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize_company_wide(permission::STATUTORY_MANAGE).await?;
        let events = manage_thr::events(&ports(), workspace.scope()).await?;

        Ok(inertia::render(
            "statutory/Holidays",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                month => crate::shared::tenancy::today().strftime("%Y-%m").to_string(),
                holidays => events.iter().map(HolidayView::from).collect::<Vec<_>>(),
            },
        ))
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<HolidayForm>) -> laravel::Result<Redirect> {
        let added = manage_thr::add(&ports(), &workspace.tenant, &workspace.user, form.command()).await?;
        if let Err(refusal) = added {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Hari raya ditambahkan. THR muncul di pratinjau periodenya.")?;

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<ActionForm>,
    ) -> laravel::Result<Redirect> {
        let removed = manage_thr::remove(&ports(), &workspace.tenant, &workspace.user, id).await?;
        if let Err(refusal) = removed {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Hari raya dihapus. Susun ulang pratinjau periodenya.")?;

        Ok(Redirect::back().status(303))
    }
}
