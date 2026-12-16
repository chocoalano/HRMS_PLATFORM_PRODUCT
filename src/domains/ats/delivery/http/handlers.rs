//! Requisitions: asking for people, answering, and moving a request until it is filled or closed.

use std::collections::HashMap;

use laravel::inertia::{self, Page, props};
use laravel::prelude::Redirect;
use laravel::validation::invalid;

use crate::domains::approvals::{Actor, ApprovalRefusal, Subject, run_approvals};
use crate::domains::ats::delivery::http::responses::{
    CandidateRow, ConsentText, DepartmentOption, RequisitionView, offer_refusal,
};
use crate::domains::ats::manage_requisitions;
use crate::domains::ats::{
    CandidateFilter, CandidateRefusal, Download, Looker, Match, OfferRefusal, PipelineRefusal, Ports, Reach,
    Requisition, RequisitionRefusal, manage_candidates, ports,
};
use crate::domains::organization::{People as _, Ports as _, manage_delegations};
use crate::shared::auth::access::permission;
use crate::shared::tenancy::workspace::Workspace;
use crate::shared::tenancy::{self, TenantScope};

/// Whether the person recruits or keeps recruitment, and so sees every requisition.
async fn sees_all(workspace: &Workspace) -> laravel::Result<bool> {
    Ok(workspace.can(permission::ATS_MANAGE).await? || workspace.can(permission::ATS_RECRUIT).await?)
}

/// How far the person's view goes, or `403` when they have no part in recruitment.
async fn reach(workspace: &Workspace) -> laravel::Result<Reach> {
    if sees_all(workspace).await? {
        return Ok(Reach::Everything);
    }
    workspace.authorize(permission::ATS_REQUEST).await?;

    Ok(Reach::Own(workspace.user.sub.clone()))
}

async fn actor(ports: &impl Ports, workspace: &Workspace) -> laravel::Result<Actor> {
    let me = manage_delegations::person_of(ports.organization(), workspace.scope(), workspace.user.id).await?;
    let manages = if workspace.can(permission::ATS_MANAGE).await? {
        vec![Subject::Requisition, Subject::Offer]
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

async fn departments(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<DepartmentOption>> {
    Ok(manage_requisitions::departments(ports, scope)
        .await?
        .into_iter()
        .map(|one| DepartmentOption {
            id: one.id,
            name: one.name,
        })
        .collect())
}

/// Requisitions with the names of who asked and of the department, and how far approval is.
async fn views(
    ports: &impl Ports,
    workspace: &Workspace,
    found: Vec<Requisition>,
) -> laravel::Result<Vec<RequisitionView>> {
    let scope = workspace.scope();
    let people: HashMap<u64, String> = ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .map(|person| (person.id, person.name))
        .collect();
    // Archived departments still name the requisitions made under them.
    let departments: HashMap<u64, String> =
        crate::domains::organization::manage_structure::departments(ports.organization(), scope)
            .await?
            .into_iter()
            .map(|one| (one.id, one.name))
            .collect();
    let ids: Vec<u64> = found.iter().map(|one| one.id).collect();
    let approvals = run_approvals::of(ports.approvals(), scope, Subject::Requisition, &ids).await?;

    Ok(found
        .into_iter()
        .map(|one| RequisitionView::of(one, &workspace.user.sub, &people, &departments, &approvals))
        .collect())
}

/// The refusal as a message under the field that can put it right.
fn refuse(refusal: RequisitionRefusal) -> laravel::Result<()> {
    use RequisitionRefusal as Refusal;

    match refusal {
        Refusal::Unknown => laravel::abort_unless(false, 404),
        Refusal::NotTheirs => laravel::abort_unless(false, 403),
        Refusal::NoRecord => {
            invalid!(title => "Akun Anda belum terhubung ke data karyawan yang aktif. Hubungi HR.")
        }
        Refusal::BadTitle => invalid!(title => "Isi judul, paling banyak 150 karakter."),
        Refusal::BadPosition => invalid!(position_title => "Isi posisi, paling banyak 150 karakter."),
        Refusal::BadDepartment => invalid!(department_id => "Departemen itu tidak ada atau sudah diarsipkan."),
        Refusal::BadHeadcount => invalid!(headcount => "Jumlah orang antara 1 dan 1000."),
        Refusal::BadRange => {
            invalid!(salary_max => "Rentang gaji harus lebih dari nol, dan gaji tertinggi tidak di bawah gaji terendah.")
        }
        Refusal::BadReason => invalid!(reason_note => "Jelaskan alasannya, paling banyak 1000 karakter."),
        Refusal::BadDate => invalid!(target_date => "Tanggal target tidak boleh sudah lewat."),
        Refusal::BadStatus => invalid!(action => "Status permintaan ini sudah berubah. Muat ulang halaman."),
        Refusal::BelowHired => invalid!(headcount => "Jumlah tidak boleh di bawah yang sudah dipekerjakan."),
        Refusal::BelowPicked => {
            invalid!(headcount => "Jumlah tidak boleh di bawah kandidat yang ada di tahap Hired atau yang sudah menerima offer. Pindahkan atau tarik dulu.")
        }
        Refusal::AboveApproved => {
            invalid!(headcount => "Tidak boleh melebihi jumlah yang disetujui. Untuk tambahan orang, buat permintaan baru.")
        }
        Refusal::OverHeadcount => invalid!(headcount => "Semua orang yang diminta sudah dipekerjakan."),
        Refusal::NeedsReason => invalid!(reason => "Tulis alasan penutupannya."),
        Refusal::OwnRequest => invalid!(decision => "Anda tidak bisa memutuskan permintaan Anda sendiri."),
    }
}

fn refuse_answer(refusal: ApprovalRefusal) -> laravel::Result<()> {
    match refusal {
        ApprovalRefusal::ReasonRequired => invalid!(note => "Tulis alasan penolakannya."),
        ApprovalRefusal::NotTheirs => invalid!(decision => "Bukan giliran Anda memutuskan permintaan ini."),
        ApprovalRefusal::Stale => {
            invalid!(decision => "Permintaan ini sudah pindah ke tingkat berikutnya. Muat ulang halaman.")
        }
        ApprovalRefusal::NotFound | ApprovalRefusal::NotPending => {
            invalid!(decision => "Permintaan ini sudah diputuskan atau dibatalkan.")
        }
    }
}

/// One page of the candidate list, narrowed by the filters and what was typed.
async fn candidate_list(
    workspace: &Workspace,
    filter: CandidateFilter,
    search: Option<&str>,
    page: Option<u32>,
) -> laravel::Result<Page> {
    let today = tenancy::today();
    let search = search.map(str::trim).filter(|text| !text.is_empty());
    let (found, consents) =
        manage_candidates::list(&ports(), workspace.scope(), &filter, search, page.map(u64::from)).await?;
    let candidates = found.map(|one| CandidateRow::of(&one, consents.get(&one.id), today));

    Ok(inertia::render(
        "ats/Candidates",
        props! {
            tenant => workspace.tenant.sso_tenant_id.clone(),
            candidates => candidates,
            filters => filter,
            search => search,
            today => today.to_string(),
            consent => ConsentText::current(),
        },
    ))
}

/// The refusal about a candidate as a message under the field that can put it right.
fn refuse_candidate(refusal: CandidateRefusal) -> laravel::Result<()> {
    use CandidateRefusal as Refusal;

    match refusal {
        Refusal::Unknown => laravel::abort_unless(false, 404),
        Refusal::BadName => {
            invalid!(full_name => "Nama paling banyak 150 karakter dan tidak diawali =, +, -, atau @.")
        }
        Refusal::BadEmail => invalid!(email => "Email tidak valid."),
        Refusal::BadPhone => invalid!(phone => "Nomor telepon 9 sampai 15 angka."),
        Refusal::NoContact => invalid!(email => "Isi email atau nomor telepon."),
        Refusal::BadBirthDate => invalid!(birth_date => "Tanggal lahir harus sebelum hari ini."),
        Refusal::BadSourceNote => invalid!(source_note => "Catatan sumber paling banyak 300 karakter."),
        Refusal::ConsentFuture => invalid!(obtained_on => "Tanggal persetujuan tidak boleh di masa depan."),
        Refusal::ConsentExpired => {
            invalid!(obtained_on => "Persetujuan itu sudah lebih dari 12 bulan. Minta persetujuan baru.")
        }
        Refusal::EvidenceRequired => invalid!(evidence => "Unggah formulir yang ditandatangani."),
        Refusal::BadEvidence => invalid!(evidence => "Bukti harus PDF, PNG, atau JPG, paling besar 5 MB."),
        Refusal::BadCv => invalid!(file => "CV harus PDF atau DOCX, paling besar 5 MB."),
        Refusal::Duplicate(found, id) => {
            let message = match found {
                Match::Email => "Email sama dengan kandidat yang sudah ada.",
                Match::Phone => "Telepon sama dengan kandidat yang sudah ada.",
                Match::NameAndBirth => "Nama dan tanggal lahir sama dengan kandidat yang sudah ada.",
            };
            invalid!(duplicate => message, duplicate_id => id.to_string())
        }
        Refusal::NotDuplicate => {
            invalid!(duplicate_id => "Kedua catatan itu tidak tampak sebagai orang yang sama.")
        }
        Refusal::CannotMerge => {
            invalid!(duplicate_id => "Catatan yang sudah diterima tidak bisa dilebur. Gabungkan dari halaman catatan itu.")
        }
    }
}

/// A file handed back under its cleaned name, not to be kept by anything on the way.
fn file(download: Download) -> laravel::http::Response {
    use laravel::http::{Download as Attachment, IntoResponse, header};

    let mut response = Attachment::new(download.name, download.contents)
        .content_type(download.mime)
        .into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));

    response
}

pub mod candidates {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::{CandidateForm, CandidateListQuery, RegistrationForm};
    use crate::domains::ats::delivery::http::responses::{AppliedView, CandidateView, ConsentText, Opening};
    use crate::domains::ats::{manage_candidates, manage_pipeline, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace, Query(asked): Query<CandidateListQuery>) -> laravel::Result<Page> {
        workspace.authorize(permission::ATS_RECRUIT).await?;

        super::candidate_list(&workspace, asked.filter(), None, asked.page).await
    }

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Response> {
        workspace.authorize(permission::ATS_RECRUIT).await?;
        let ports = ports();
        let Some(found) = manage_candidates::open(&ports, &workspace.tenant, &workspace.user, id).await? else {
            // A record folded into another still answers at its old address.
            let into = manage_candidates::find(&ports, workspace.scope(), id)
                .await?
                .and_then(|record| record.merged_into_id)
                .or_abort(404)?;

            return Ok(Redirect::to(format!("/ats/candidates/{into}")).into_response());
        };
        let today = tenancy::today();
        let applications: Vec<AppliedView> = manage_pipeline::applied(&ports, workspace.scope(), &[id])
            .await?
            .remove(&id)
            .unwrap_or_default()
            .into_iter()
            .map(AppliedView::from)
            .collect();
        let openings: Vec<Opening> = manage_pipeline::openings(&ports, workspace.scope())
            .await?
            .into_iter()
            .map(Opening::from)
            .collect();

        Ok(inertia::render(
            "ats/Candidate",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                applications => applications,
                openings => openings,
                candidate => CandidateView::of(found, today),
                today => today.to_string(),
                consent => ConsentText::current(),
            },
        )
        .into_response())
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<RegistrationForm>) -> laravel::Result<Redirect> {
        let registration = form.registration().await?;
        let made = manage_candidates::register(&ports(), &workspace.tenant, &workspace.user, registration).await?;
        match made {
            Ok(candidate) => {
                inertia::flash("toast", "Kandidat disimpan.")?;

                Ok(Redirect::to(format!("/ats/candidates/{}", candidate.id)).status(303))
            }
            Err(refusal) => {
                super::refuse_candidate(refusal)?;

                Ok(Redirect::back().status(303))
            }
        }
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<CandidateForm>,
    ) -> laravel::Result<Redirect> {
        let (details, allow_duplicate) = form.details()?;
        let saved = manage_candidates::update(
            &ports(),
            &workspace.tenant,
            &workspace.user,
            id,
            details,
            allow_duplicate,
        )
        .await?;
        if let Err(refusal) = saved {
            super::refuse_candidate(refusal)?;
        }
        inertia::flash("toast", "Data kandidat diperbarui.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod candidate_searches {
    use laravel::inertia::Page;
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::CandidateSearchForm;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<CandidateSearchForm>) -> laravel::Result<Page> {
        let filter = form.filter();

        super::candidate_list(&workspace, filter, form.q.as_deref(), form.page).await
    }
}

pub mod candidate_cvs {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::CvForm;
    use crate::domains::ats::{manage_candidates, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Response> {
        workspace.authorize(permission::ATS_RECRUIT).await?;
        let found = manage_candidates::download_cv(&ports(), &workspace.tenant, &workspace.user, id)
            .await?
            .or_abort(404)?;

        Ok(super::file(found))
    }

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<CvForm>,
    ) -> laravel::Result<Redirect> {
        let upload = form.upload().await?;
        let kept = manage_candidates::attach_cv(&ports(), &workspace.tenant, &workspace.user, id, upload).await?;
        if let Err(refusal) = kept {
            super::refuse_candidate(refusal)?;
        }
        inertia::flash("toast", "CV disimpan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod candidate_consents {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::ConsentForm;
    use crate::domains::ats::{manage_candidates, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<ConsentForm>,
    ) -> laravel::Result<Redirect> {
        let consenting = form.consenting().await?;
        let kept =
            manage_candidates::record_consent(&ports(), &workspace.tenant, &workspace.user, id, consenting).await?;
        if let Err(refusal) = kept {
            super::refuse_candidate(refusal)?;
        }
        inertia::flash("toast", "Persetujuan dicatat.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod candidate_consent_evidence {
    use laravel::prelude::*;

    use crate::domains::ats::{manage_candidates, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Params((id, consent)): Params<(u64, u64)>) -> laravel::Result<Response> {
        workspace.authorize(permission::ATS_RECRUIT).await?;
        let found = manage_candidates::evidence(&ports(), &workspace.tenant, &workspace.user, id, consent)
            .await?
            .or_abort(404)?;

        Ok(super::file(found))
    }
}

pub mod candidate_talent_pool {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::TalentPoolForm;
    use crate::domains::ats::{manage_candidates, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<TalentPoolForm>,
    ) -> laravel::Result<Redirect> {
        let on = form.talent_pool;
        let done = manage_candidates::set_talent_pool(&ports(), &workspace.tenant, &workspace.user, id, on).await?;
        if let Err(refusal) = done {
            super::refuse_candidate(refusal)?;
        }
        inertia::flash(
            "toast",
            if on {
                "Dimasukkan ke talent pool."
            } else {
                "Dikeluarkan dari talent pool."
            },
        )?;

        Ok(Redirect::back().status(303))
    }
}

pub mod candidate_merges {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::MergeForm;
    use crate::domains::ats::{manage_candidates, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<MergeForm>,
    ) -> laravel::Result<Redirect> {
        let merged =
            manage_candidates::merge(&ports(), &workspace.tenant, &workspace.user, id, form.duplicate_id).await?;
        let combined = match merged {
            Ok(combined) => combined,
            Err(refusal) => {
                super::refuse_candidate(refusal)?;
                0
            }
        };
        inertia::flash(
            "toast",
            match combined {
                0 => "Catatan digabungkan.".to_owned(),
                combined => format!(
                    "Catatan digabungkan. Lamaran pada {combined} lowongan yang sama disatukan; riwayat, wawancara, dan skornya tetap ada."
                ),
            },
        )?;

        Ok(Redirect::back().status(303))
    }
}

pub mod candidate_import_templates {
    use laravel::prelude::*;

    use crate::domains::ats::import_candidates::COLUMNS;
    use crate::shared::auth::access::permission;
    use crate::shared::files::spreadsheet;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace) -> laravel::Result<Response> {
        workspace.authorize(permission::ATS_RECRUIT).await?;
        let example = [
            "Siti Aminah",
            "siti@contoh.com",
            "081234567890",
            "1998-05-04",
            "job_board",
            "Contoh, hapus sebelum mengimpor",
        ];
        let rows =
            [COLUMNS.to_vec(), example.to_vec()].map(|row| row.into_iter().map(str::to_owned).collect::<Vec<_>>());
        let bytes = spreadsheet::csv_bytes(&rows)?;

        Ok(Response::new(bytes)
            .with_header("content-type", "text/csv; charset=utf-8")
            .with_header("content-disposition", "attachment; filename=\"template-kandidat.csv\""))
    }
}

pub mod candidate_imports {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::domains::ats::delivery::http::requests::CandidateImportForm;
    use crate::domains::ats::delivery::http::responses::{ConsentText, ImportPreview};
    use crate::domains::ats::import_candidates::{self, COLUMNS};
    use crate::domains::ats::{manage_candidates, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::files::spreadsheet;
    use crate::shared::tenancy;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn create(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::ATS_RECRUIT).await?;

        Ok(page(&workspace, None))
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<CandidateImportForm>) -> laravel::Result<Response> {
        let consent = form.consent()?;
        let bytes = form.file.bytes().await?;
        let rows = match spreadsheet::read_rows(&bytes, form.file.client_name()) {
            Ok(rows) => rows,
            Err(error) => invalid!(file => error.to_string()),
        };
        let ports = ports();
        let confirm = form.confirm.unwrap_or(false);
        let report = if confirm {
            import_candidates::run(&ports, &workspace.tenant, &workspace.user, &rows, consent).await?
        } else {
            import_candidates::preview(&ports, &workspace.tenant, &rows, consent).await?
        };
        let report = match report {
            Ok(report) => report,
            Err(refusal) => {
                // A file says how, not who signed what, so a signed form is not a way it can name.
                match refusal {
                    crate::domains::ats::CandidateRefusal::EvidenceRequired => {
                        invalid!(method => "Formulir bertanda tangan dicatat per kandidat, bukan lewat impor.")
                    }
                    other => super::refuse_candidate(other)?,
                }
                return Ok(Redirect::back().status(303).into_response());
            }
        };
        if confirm && report.error == 0 {
            inertia::flash(
                "toast",
                format!(
                    "{} kandidat ditambahkan, {} duplikat dilewati.",
                    report.new, report.duplicate
                ),
            )?;

            return Ok(Redirect::to("/ats/candidates").status(303).into_response());
        }

        Ok(page(&workspace, Some(report.into())).into_response())
    }

    fn page(workspace: &Workspace, preview: Option<ImportPreview>) -> Page {
        inertia::render(
            "ats/CandidateImport",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                today => tenancy::today().to_string(),
                consent => ConsentText::current(),
                columns => COLUMNS,
                max_rows => spreadsheet::MAX_ROWS,
                max_bytes => manage_candidates::MAX_FILE_BYTES,
                preview => preview,
            },
        )
    }
}

pub mod requisitions {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::approvals::{Subject, ports as approval_ports, run_approvals};
    use crate::domains::ats::delivery::http::requests::RequisitionForm;
    use crate::domains::ats::delivery::http::responses::Allowed;
    use crate::domains::ats::{Ports, RequisitionStatus, manage_requisitions, ports};
    use crate::domains::organization::manage_delegations;
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        let reach = super::reach(&workspace).await?;
        let ports = ports();
        let scope = workspace.scope();
        let found = manage_requisitions::list(&ports, scope, &reach, None).await?;
        let linked = manage_delegations::person_of(ports.organization(), scope, workspace.user.id)
            .await?
            .is_some_and(|person| !person.has_left);

        Ok(inertia::render(
            "ats/Requisitions",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                requisitions => super::views(&ports, &workspace, found).await?,
                departments => super::departments(&ports, scope).await?,
                today => tenancy::today().to_string(),
                linked => linked,
                can => serde_json::json!({
                    "request": workspace.can(permission::ATS_REQUEST).await?,
                    "see_all": super::sees_all(&workspace).await?,
                }),
            },
        ))
    }

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Page> {
        let reach = super::reach(&workspace).await?;
        let ports = ports();
        let scope = workspace.scope();
        let found = manage_requisitions::show(&ports, scope, &reach, id)
            .await?
            .or_abort(404)?;
        let actor = super::actor(&ports, &workspace).await?;
        let turn = run_approvals::inbox(&approval_ports(), scope, &actor)
            .await?
            .into_iter()
            .find(|one| one.request.subject == Subject::Requisition && one.request.subject_id == id)
            .and_then(|one| one.request.current().map(|step| step.level));

        let mine = found.requested_by_sub == workspace.user.sub;
        let requests = workspace.can(permission::ATS_REQUEST).await?;
        let recruits = super::sees_all(&workspace).await?;
        let manages = workspace.can(permission::ATS_MANAGE).await?;
        use RequisitionStatus as Status;
        let status = found.status;
        let allowed = Allowed {
            edit: mine && requests && status == Status::Draft,
            submit: mine && requests && status == Status::Draft,
            cancel: mine && requests && matches!(status, Status::Draft | Status::Pending),
            open: recruits && status == Status::Approved,
            hold: recruits && status == Status::Open,
            resume: recruits && status == Status::OnHold,
            close: recruits && matches!(status, Status::Open | Status::OnHold),
            headcount: manages && matches!(status, Status::Approved | Status::Open | Status::OnHold),
            decide: turn,
            pipeline: found.opened_at.is_some() && workspace.can(permission::ATS_RECRUIT).await?,
        };
        let view = super::views(&ports, &workspace, vec![found]).await?.pop();

        Ok(inertia::render(
            "ats/Requisition",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                requisition => view,
                departments => super::departments(&ports, scope).await?,
                today => tenancy::today().to_string(),
                can => allowed,
            },
        ))
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<RequisitionForm>) -> laravel::Result<Redirect> {
        let drafting = form.drafting()?;
        let made = manage_requisitions::create_draft(&ports(), &workspace.tenant, &workspace.user, drafting).await?;
        if let Err(refusal) = made {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Draf permintaan disimpan.")?;

        Ok(Redirect::back().status(303))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<RequisitionForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let reach = super::reach(&workspace).await?;
        manage_requisitions::show(&ports, workspace.scope(), &reach, id)
            .await?
            .or_abort(404)?;
        let details = form.drafting()?.details;
        let saved = manage_requisitions::update_draft(&ports, &workspace.tenant, &workspace.user, id, details).await?;
        if let Err(refusal) = saved {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Draf permintaan diperbarui.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod requisition_submissions {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::SubmissionForm;
    use crate::domains::ats::{manage_requisitions, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<SubmissionForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let reach = super::reach(&workspace).await?;
        manage_requisitions::show(&ports, workspace.scope(), &reach, id)
            .await?
            .or_abort(404)?;
        let sent = manage_requisitions::submit(&ports, &workspace.tenant, &workspace.user, id).await?;
        if let Err(refusal) = sent {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", "Permintaan diajukan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod requisition_decisions {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::approvals::{Reply, Subject, run_approvals};
    use crate::domains::ats::delivery::http::requests::DecisionForm;
    use crate::domains::ats::{Ports, Reach, Refused, manage_requisitions, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    /// Whether the person may know this requisition is there: they see it, or were asked about it.
    /// Anyone else is told it does not exist.
    async fn concerns(
        ports: &impl Ports,
        workspace: &Workspace,
        actor: &crate::domains::approvals::Actor,
        id: u64,
    ) -> laravel::Result<bool> {
        let scope = workspace.scope();
        let reach = if super::sees_all(workspace).await? {
            Some(Reach::Everything)
        } else if workspace.can(permission::ATS_REQUEST).await? {
            Some(Reach::Own(workspace.user.sub.clone()))
        } else {
            None
        };
        if let Some(reach) = reach
            && manage_requisitions::show(ports, scope, &reach, id).await?.is_some()
        {
            return Ok(true);
        }
        let requests = run_approvals::of(ports.approvals(), scope, Subject::Requisition, &[id]).await?;

        Ok(requests.iter().flat_map(|request| &request.steps).any(|step| {
            step.decided_by_sub.as_deref() == Some(actor.sub.as_str())
                || actor.employee_id.is_some()
                    && (step.approver_id == actor.employee_id || step.standing_in_for == actor.employee_id)
        }))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<DecisionForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let actor = super::actor(&ports, &workspace).await?;
        let reply = Reply {
            level: form.level,
            approved: form.approved,
            note: form.note.as_deref(),
        };
        let answered =
            manage_requisitions::decide(&ports, &workspace.tenant, &workspace.user, &actor, id, reply).await?;
        if let Err(refused) = answered {
            laravel::abort_unless(concerns(&ports, &workspace, &actor, id).await?, 404)?;
            match refused {
                Refused::Requisition(refusal) => super::refuse(refusal)?,
                Refused::Approval(refusal) => super::refuse_answer(refusal)?,
            }
        }
        inertia::flash("toast", if form.approved { "Disetujui." } else { "Ditolak." })?;

        Ok(Redirect::back().status(303))
    }
}

pub mod requisition_status {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::StatusForm;
    use crate::domains::ats::{Move, manage_requisitions, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<StatusForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let reach = super::reach(&workspace).await?;
        manage_requisitions::show(&ports, workspace.scope(), &reach, id)
            .await?
            .or_abort(404)?;
        let asked = form.asked()?;
        match &asked {
            Move::Cancel => workspace.authorize(permission::ATS_REQUEST).await?,
            Move::Headcount { .. } => workspace.authorize(permission::ATS_MANAGE).await?,
            Move::Open | Move::Hold | Move::Resume | Move::Close { .. } => {
                laravel::abort_unless(super::sees_all(&workspace).await?, 403)?;
            }
        }
        let done = match &asked {
            Move::Open => "Permintaan dibuka untuk rekrutmen.",
            Move::Hold => "Rekrutmen ditahan.",
            Move::Resume => "Rekrutmen dilanjutkan.",
            Move::Close { .. } => "Permintaan ditutup.",
            Move::Cancel => "Permintaan dibatalkan.",
            Move::Headcount { .. } => "Jumlah orang diubah.",
        };
        let actor = super::actor(&ports, &workspace).await?;
        let moved = manage_requisitions::advance(&ports, &workspace.tenant, &workspace.user, &actor, id, asked).await?;
        if let Err(refusal) = moved {
            super::refuse(refusal)?;
        }
        inertia::flash("toast", done)?;

        Ok(Redirect::back().status(303))
    }
}

/// Who looks at an application or an interview, or `403` when they neither recruit nor score.
async fn looker(ports: &impl Ports, workspace: &Workspace) -> laravel::Result<Looker> {
    let recruits = workspace.can(permission::ATS_RECRUIT).await?;
    let evaluates = workspace.can(permission::ATS_EVALUATE).await?;
    laravel::abort_unless(recruits || evaluates, 403)?;
    let me = manage_delegations::person_of(ports.organization(), workspace.scope(), workspace.user.id).await?;

    Ok(Looker {
        employee_id: me.map(|person| person.id),
        recruits,
        evaluates,
    })
}

/// The refusal about the pipeline as a message under the field that can put it right. What no field
/// can put right is said under `action`.
fn refuse_pipeline(refusal: PipelineRefusal) -> laravel::Result<()> {
    use PipelineRefusal as Refusal;

    match refusal {
        Refusal::Unknown => laravel::abort_unless(false, 404),
        Refusal::NotOpen => {
            invalid!(action => "Status lowongan ini tidak mengizinkan tindakan itu. Muat ulang halaman.")
        }
        Refusal::NoConsent => {
            invalid!(action => "Persetujuan data kandidat tidak berlaku. Catat persetujuan baru di halaman kandidat.")
        }
        Refusal::CandidateHired => invalid!(action => "Kandidat ini sudah diterima sebagai karyawan."),
        Refusal::Stale => invalid!(action => "Kartu ini sudah diubah orang lain. Muat ulang halaman, lalu coba lagi."),
        Refusal::NeedsReason => invalid!(reason => "Tulis alasan penolakannya."),
        Refusal::LongReason => invalid!(reason => "Alasan paling banyak 500 karakter."),
        Refusal::HiredFull => {
            invalid!(action => "Semua orang yang diminta sudah ada di tahap Hired. Pindahkan salah satunya dulu.")
        }
        Refusal::Ended => invalid!(action => "Lamaran ini sudah berakhir."),
        Refusal::BadStageName => invalid!(name => "Isi nama tahap, paling banyak 60 karakter."),
        Refusal::StageNameTaken => invalid!(name => "Sudah ada tahap dengan nama itu."),
        Refusal::TooManyStages => invalid!(name => "Paling banyak 20 tahap."),
        Refusal::StageInUse => invalid!(action => "Masih ada kandidat di tahap ini. Pindahkan mereka dulu."),
        Refusal::LastStage => invalid!(action => "Sisakan paling sedikit satu tahap proses."),
        Refusal::FixedStage => invalid!(action => "Tahap Hired dan Rejected tidak bisa dihapus."),
        Refusal::BadOrder => invalid!(action => "Daftar tahap sudah berubah. Muat ulang halaman."),
        Refusal::BadTime => invalid!(ends => "Tulis jam seperti 09:00, dan jam selesai setelah jam mulai."),
        Refusal::BadPlace => invalid!(place => "Isi tempat atau tautan rapat, paling banyak 200 karakter."),
        Refusal::BadNote => invalid!(note => "Catatan terlalu panjang."),
        Refusal::BadCriteria => {
            invalid!(criteria => "Isi 1 sampai 10 kriteria dengan nama berbeda dan bobot 1 sampai 100.")
        }
        Refusal::BadInterviewers => invalid!(interviewers => "Pilih 1 sampai 10 pewawancara yang masih bekerja."),
        Refusal::Cancelled => invalid!(scores => "Wawancara ini sudah dibatalkan."),
        Refusal::Scored => invalid!(action => "Wawancara yang sudah dinilai tidak bisa dibatalkan."),
        Refusal::BadScore => invalid!(scores => "Nilai setiap kriteria dengan 1 sampai 5."),
        Refusal::AlreadyScored => {
            invalid!(scores => "Anda sudah mengirim penilaian untuk wawancara ini, dan tidak bisa diubah.")
        }
    }
}

/// The names of employees by their id.
async fn people_names(ports: &impl Ports, workspace: &Workspace) -> laravel::Result<HashMap<u64, String>> {
    Ok(ports
        .organization()
        .people()
        .all(workspace.scope())
        .await?
        .into_iter()
        .map(|person| (person.id, person.name))
        .collect())
}

pub mod pipelines {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::responses::{
        CardView, Choice, PipelineAllowed, PipelineRequisition, StageView,
    };
    use crate::domains::ats::{Change, manage_pipeline, may_change, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Page> {
        workspace.authorize(permission::ATS_RECRUIT).await?;
        let ports = ports();
        let scope = workspace.scope();
        let board = manage_pipeline::board(&ports, scope, id).await?.or_abort(404)?;
        let status = board.requisition.status;
        let can = |change| may_change(status, change).is_ok();
        let allowed = PipelineAllowed {
            add: can(Change::Forward),
            forward: can(Change::Forward),
            end: can(Change::End),
            stages: can(Change::Stages),
        };
        let choices: Vec<Choice> = if allowed.add {
            manage_pipeline::choices(&ports, scope, &board)
                .await?
                .into_iter()
                .map(|one| Choice {
                    id: one.id,
                    name: one.details.full_name,
                })
                .collect()
        } else {
            Vec::new()
        };

        Ok(inertia::render(
            "ats/Pipeline",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                requisition => PipelineRequisition::from(&board.requisition),
                stages => board.stages.iter().map(StageView::from).collect::<Vec<_>>(),
                cards => CardView::all(&board, tenancy::today()),
                choices => choices,
                can => allowed,
            },
        ))
    }
}

pub mod pipeline_stages {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::{RecruiterAction, StageForm};
    use crate::domains::ats::{StageEdit, manage_pipeline, ports};
    use crate::shared::tenancy::workspace::Workspace;

    async fn edit(workspace: &Workspace, requisition: u64, edit: StageEdit, done: &str) -> laravel::Result<Redirect> {
        let made =
            manage_pipeline::edit_stages(&ports(), &workspace.tenant, &workspace.user, requisition, edit).await?;
        if let Err(refusal) = made {
            super::refuse_pipeline(refusal)?;
        }
        inertia::flash("toast", done)?;

        Ok(Redirect::back().status(303))
    }

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<StageForm>,
    ) -> laravel::Result<Redirect> {
        edit(&workspace, id, form.adding(), "Tahap ditambahkan.").await
    }

    pub async fn update(
        workspace: Workspace,
        Params((id, stage)): Params<(u64, u64)>,
        Valid(form): Valid<StageForm>,
    ) -> laravel::Result<Redirect> {
        edit(&workspace, id, form.renaming(stage), "Nama tahap diubah.").await
    }

    pub async fn destroy(
        workspace: Workspace,
        Params((id, stage)): Params<(u64, u64)>,
        Valid(_): Valid<RecruiterAction>,
    ) -> laravel::Result<Redirect> {
        edit(&workspace, id, StageEdit::Remove { stage_id: stage }, "Tahap dihapus.").await
    }
}

pub mod pipeline_stage_orders {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::StageOrderForm;
    use crate::domains::ats::{StageEdit, manage_pipeline, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<StageOrderForm>,
    ) -> laravel::Result<Redirect> {
        let order = StageEdit::Order {
            stage_ids: form.stage_ids,
        };
        let made = manage_pipeline::edit_stages(&ports(), &workspace.tenant, &workspace.user, id, order).await?;
        if let Err(refusal) = made {
            super::refuse_pipeline(refusal)?;
        }
        inertia::flash("toast", "Urutan tahap disimpan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod applications {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::ApplicationForm;
    use crate::domains::ats::delivery::http::responses::{
        ApplicationAllowed, ApplicationPage, PanelistView, PipelineRequisition, StageView, offer_page,
    };
    use crate::domains::ats::{Change, manage_interviews, manage_offers, manage_pipeline, may_change, ports};
    use crate::shared::tenancy;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<ApplicationForm>) -> laravel::Result<Redirect> {
        let added = manage_pipeline::add(
            &ports(),
            &workspace.tenant,
            &workspace.user,
            form.requisition_id,
            form.candidate_id,
        )
        .await?;
        if let Err(refusal) = added {
            super::refuse_pipeline(refusal)?;
        }
        inertia::flash("toast", "Kandidat dimasukkan ke lowongan.")?;

        Ok(Redirect::back().status(303))
    }

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Page> {
        let ports = ports();
        let looker = super::looker(&ports, &workspace).await?;
        let file = manage_interviews::open(&ports, workspace.scope(), looker, id)
            .await?
            .or_abort(404)?;
        let people = super::people_names(&ports, &workspace).await?;
        let status = file.requisition.status;
        let application = file.application.status;
        let can = |change| looker.recruits && may_change(status, change).is_ok();
        let allowed = ApplicationAllowed {
            recruit: looker.recruits,
            forward: can(Change::Forward),
            end: can(Change::End),
            schedule: can(Change::Forward) && application.runs() && file.covered,
        };
        let requisition = PipelineRequisition::from(&file.requisition);
        let stages: Vec<StageView> = file.stages.iter().map(StageView::from).collect();
        let panel: Vec<PanelistView> = if allowed.schedule {
            manage_interviews::panelists(&ports, &workspace.tenant)
                .await?
                .into_iter()
                .map(PanelistView::from)
                .collect()
        } else {
            Vec::new()
        };
        let page = ApplicationPage::of(file, looker, &people);
        // Pay is told to whoever may act on offers, never to an evaluator.
        let (offers, offering) = if super::keeps_offers(&workspace).await? {
            manage_offers::of_application(&ports, workspace.scope(), id)
                .await?
                .map(|file| offer_page(file, tenancy::today()))
                .unzip()
        } else {
            (None, None)
        };

        Ok(inertia::render(
            "ats/Application",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                application => page.application,
                candidate => page.candidate,
                requisition => requisition,
                stages => stages,
                history => page.history,
                interviews => page.interviews,
                scorecards => page.scorecards,
                hidden_scores => page.hidden_scores,
                panel => panel,
                can => allowed,
                offers => offers,
                offering => offering,
            },
        ))
    }
}

pub mod application_moves {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::MoveForm;
    use crate::domains::ats::{manage_pipeline, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<MoveForm>,
    ) -> laravel::Result<Redirect> {
        let moved = manage_pipeline::move_to(&ports(), &workspace.tenant, &workspace.user, id, form.moving()).await?;
        if let Err(refusal) = moved {
            super::refuse_pipeline(refusal)?;
        }
        inertia::flash("toast", "Kandidat dipindahkan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod application_withdrawals {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::WithdrawalForm;
    use crate::domains::ats::{manage_pipeline, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<WithdrawalForm>,
    ) -> laravel::Result<Redirect> {
        let (version, reason) = (form.version, form.reason);
        let done = manage_pipeline::withdraw(&ports(), &workspace.tenant, &workspace.user, id, version, reason).await?;
        if let Err(refusal) = done {
            super::refuse_pipeline(refusal)?;
        }
        inertia::flash("toast", "Dicatat mundur dari proses.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod interviews {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::{InterviewForm, RecruiterAction};
    use crate::domains::ats::{manage_interviews, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<InterviewForm>,
    ) -> laravel::Result<Redirect> {
        let asked = form.scheduling();
        let made = manage_interviews::schedule(&ports(), &workspace.tenant, &workspace.user, id, asked).await?;
        let unable = match made {
            Ok(scheduled) => scheduled.unable,
            Err(refusal) => {
                super::refuse_pipeline(refusal)?;
                Vec::new()
            }
        };
        inertia::flash(
            "toast",
            if unable.is_empty() {
                "Wawancara dijadwalkan.".to_owned()
            } else {
                format!(
                    "Wawancara dijadwalkan. {} belum bisa mengisi penilaian: akun atau izin menilai belum ada.",
                    unable.join(", ")
                )
            },
        )?;

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<RecruiterAction>,
    ) -> laravel::Result<Redirect> {
        let done = manage_interviews::call_off(&ports(), &workspace.tenant, &workspace.user, id).await?;
        if let Err(refusal) = done {
            super::refuse_pipeline(refusal)?;
        }
        inertia::flash("toast", "Wawancara dibatalkan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod interview_calendars {
    use laravel::prelude::*;

    use crate::domains::ats::{manage_interviews, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Response> {
        let ports = ports();
        let looker = super::looker(&ports, &workspace).await?;
        let invite = manage_interviews::invitation(&ports, &workspace.tenant, looker, id)
            .await?
            .or_abort(404)?;

        Ok(Response::new(invite.into_bytes())
            .with_header("content-type", "text/calendar; charset=utf-8")
            .with_header(
                "content-disposition",
                format!("attachment; filename=\"wawancara-{id}.ics\""),
            )
            .with_header("cache-control", "no-store"))
    }
}

pub mod scorecards {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::ScorecardForm;
    use crate::domains::ats::{manage_interviews, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<ScorecardForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let me = super::looker(&ports, &workspace).await?.employee_id.or_abort(404)?;
        let asked = form.submitting();
        let done =
            manage_interviews::submit_scorecard(&ports, &workspace.tenant, &workspace.user, me, id, asked).await?;
        if let Err(refusal) = done {
            super::refuse_pipeline(refusal)?;
        }
        inertia::flash("toast", "Penilaian dikirim.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod my_interviews {
    use laravel::inertia::{self, Page, props};

    use crate::domains::ats::delivery::http::responses::MyInterview;
    use crate::domains::ats::{manage_interviews, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::ATS_EVALUATE).await?;
        let ports = ports();
        let me = super::looker(&ports, &workspace).await?.employee_id;
        let found = match me {
            Some(employee) => manage_interviews::mine(&ports, workspace.scope(), employee).await?,
            None => Vec::new(),
        };

        Ok(inertia::render(
            "ats/MyInterviews",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                interviews => found.into_iter().map(MyInterview::from).collect::<Vec<_>>(),
                linked => me.is_some(),
            },
        ))
    }
}

pub mod talent_pool {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::CandidateListQuery;
    use crate::domains::ats::delivery::http::responses::{AppliedView, CandidateRow, Opening, TalentRow};
    use crate::domains::ats::{CandidateFilter, manage_candidates, manage_pipeline, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace, Query(asked): Query<CandidateListQuery>) -> laravel::Result<Page> {
        workspace.authorize(permission::ATS_RECRUIT).await?;
        let ports = ports();
        let scope = workspace.scope();
        let today = tenancy::today();
        let filter = CandidateFilter {
            talent_pool: Some(true),
            ..CandidateFilter::default()
        };
        let (found, consents) =
            manage_candidates::list(&ports, scope, &filter, None, asked.page.map(u64::from)).await?;
        let ids: Vec<u64> = found.items().iter().map(|one| one.id).collect();
        let mut applied = manage_pipeline::applied(&ports, scope, &ids).await?;
        let candidates = found.map(|one| TalentRow {
            row: CandidateRow::of(&one, consents.get(&one.id), today),
            applications: applied
                .remove(&one.id)
                .unwrap_or_default()
                .into_iter()
                .map(AppliedView::from)
                .collect(),
        });
        let openings: Vec<Opening> = manage_pipeline::openings(&ports, scope)
            .await?
            .into_iter()
            .map(Opening::from)
            .collect();

        Ok(inertia::render(
            "ats/TalentPool",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                candidates => candidates,
                openings => openings,
            },
        ))
    }
}

/// Whether the person may see and act on offers: they recruit, or keep recruitment for HR.
async fn keeps_offers(workspace: &Workspace) -> laravel::Result<bool> {
    Ok(workspace.can(permission::ATS_RECRUIT).await? || workspace.can(permission::ATS_MANAGE).await?)
}

/// The refusal about an offer as a message under the field that can put it right. What no field can
/// put right is said under `action`.
fn refuse_offer(refusal: OfferRefusal) -> laravel::Result<()> {
    use OfferRefusal as Refusal;

    let message = offer_refusal(&refusal);
    match refusal {
        Refusal::Unknown => laravel::abort_unless(false, 404),
        Refusal::BadTitle => invalid!(job_title => message),
        Refusal::BadSalary => invalid!(salary => message),
        Refusal::BadStart => invalid!(start_date => message),
        Refusal::BadExpiry => invalid!(expires_on => message),
        Refusal::NoTemplate | Refusal::Missing(_) => invalid!(template_id => message),
        Refusal::NeedsReason | Refusal::LongReason => invalid!(reason => message),
        Refusal::OwnRequest => invalid!(decision => message),
        _ => invalid!(action => message),
    }
}

/// What the person is told after an offer was changed, or why it was not.
fn offer_done<T>(done: Result<T, OfferRefusal>, said: &str) -> laravel::Result<Redirect> {
    if let Err(refusal) = done {
        refuse_offer(refusal)?;
    }
    inertia::flash("toast", said)?;

    Ok(Redirect::back().status(303))
}

pub mod application_offers {
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::OfferForm;
    use crate::domains::ats::{manage_offers, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<OfferForm>,
    ) -> laravel::Result<Redirect> {
        let done = manage_offers::create(&ports(), &workspace.tenant, &workspace.user, id, form.writing()).await?;

        super::offer_done(done, "Draf offer disimpan.")
    }
}

pub mod offers {
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::OfferForm;
    use crate::domains::ats::{manage_offers, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<OfferForm>,
    ) -> laravel::Result<Redirect> {
        let done = manage_offers::revise(&ports(), &workspace.tenant, &workspace.user, id, form.writing()).await?;

        super::offer_done(done, "Offer disimpan.")
    }
}

pub mod offer_submissions {
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::OfferAction;
    use crate::domains::ats::{manage_offers, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<OfferAction>,
    ) -> laravel::Result<Redirect> {
        let done = manage_offers::submit(&ports(), &workspace.tenant, &workspace.user, id).await?;

        super::offer_done(done, "Offer diajukan untuk persetujuan.")
    }
}

pub mod offer_decisions {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::approvals::{Actor, Reply, Subject, run_approvals};
    use crate::domains::ats::delivery::http::requests::DecisionForm;
    use crate::domains::ats::manage_offers::{self, Refused};
    use crate::domains::ats::{OfferRepository as _, Ports, ports};
    use crate::shared::tenancy::workspace::Workspace;

    /// Whether the person may know this offer is there: they act on offers, or were asked about it.
    /// Anyone else is told it does not exist.
    async fn concerns(ports: &impl Ports, workspace: &Workspace, actor: &Actor, id: u64) -> laravel::Result<bool> {
        let scope = workspace.scope();
        if super::keeps_offers(workspace).await? && ports.offers().find(scope, id).await?.is_some() {
            return Ok(true);
        }
        let requests = run_approvals::of(ports.approvals(), scope, Subject::Offer, &[id]).await?;

        Ok(requests.iter().flat_map(|request| &request.steps).any(|step| {
            step.decided_by_sub.as_deref() == Some(actor.sub.as_str())
                || actor.employee_id.is_some()
                    && (step.approver_id == actor.employee_id || step.standing_in_for == actor.employee_id)
        }))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<DecisionForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let actor = super::actor(&ports, &workspace).await?;
        let reply = Reply {
            level: form.level,
            approved: form.approved,
            note: form.note.as_deref(),
        };
        let answered = manage_offers::decide(&ports, &workspace.tenant, &workspace.user, &actor, id, reply).await?;
        if let Err(refused) = answered {
            laravel::abort_unless(concerns(&ports, &workspace, &actor, id).await?, 404)?;
            match refused {
                Refused::Offer(refusal) => super::refuse_offer(refusal)?,
                Refused::Approval(refusal) => super::refuse_answer(refusal)?,
            }
        }
        inertia::flash("toast", if form.approved { "Disetujui." } else { "Ditolak." })?;

        Ok(Redirect::back().status(303))
    }
}

pub mod offer_dispatches {
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::OfferAction;
    use crate::domains::ats::{manage_offers, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<OfferAction>,
    ) -> laravel::Result<Redirect> {
        let done = manage_offers::send(&ports(), &workspace.tenant, &workspace.user, id).await?;

        super::offer_done(done, "Offer dikirim. Unduh PDF-nya dan teruskan ke kandidat.")
    }
}

pub mod offer_responses {
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::OfferResponseForm;
    use crate::domains::ats::{manage_offers, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<OfferResponseForm>,
    ) -> laravel::Result<Redirect> {
        let outcome = form.outcome()?;
        let done =
            manage_offers::respond(&ports(), &workspace.tenant, &workspace.user, id, outcome, form.reason).await?;

        super::offer_done(done, "Jawaban kandidat dicatat.")
    }
}

pub mod offer_withdrawals {
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::OfferWithdrawalForm;
    use crate::domains::ats::{manage_offers, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<OfferWithdrawalForm>,
    ) -> laravel::Result<Redirect> {
        let done = manage_offers::withdraw(&ports(), &workspace.tenant, &workspace.user, id, form.reason).await?;

        super::offer_done(done, "Offer ditarik.")
    }
}

pub mod offer_letters {
    use laravel::prelude::*;

    use crate::domains::ats::{manage_offers, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Response> {
        laravel::abort_unless(super::keeps_offers(&workspace).await?, 403)?;
        let found = manage_offers::download(&ports(), &workspace.tenant, &workspace.user, id)
            .await?
            .or_abort(404)?;

        Ok(super::file(found))
    }
}
