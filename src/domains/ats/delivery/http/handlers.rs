//! Requisitions: asking for people, answering, and moving a request until it is filled or closed.

use std::collections::HashMap;

use laravel::inertia::{self, Page, props};
use laravel::prelude::Redirect;
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use laravel::validation::invalid;

use crate::domains::approvals::{Actor, ApprovalRefusal, Subject, run_approvals};
use crate::domains::ats::delivery::http::requests::PeriodQuery;
use crate::domains::ats::delivery::http::responses::{
    CandidateRow, ConsentText, DepartmentOption, RequisitionView, conversion_refusal, offer_refusal,
};
use crate::domains::ats::manage_requisitions;
use crate::domains::ats::{
    CandidateFilter, CandidateRefusal, ConversionRefusal, Download, Looker, Match, OfferRefusal, OnboardingRefusal,
    Period, PipelineRefusal, Ports, Reach, Requisition, RequisitionRefusal, SourcingRefusal, Staff as _, Worker,
    manage_candidates, ports,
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
        Refusal::MergeWaiting => {
            invalid!(duplicate_id => "Salah satu catatan masih punya permintaan pencabutan atau penghapusan yang menunggu. Jalankan atau batalkan dulu permintaan itu, lalu gabungkan.")
        }
        Refusal::ConsentBeforeRequest => {
            invalid!(obtained_on => "Kandidat meminta datanya dihapus setelah tanggal itu. Minta persetujuan baru.")
        }
        Refusal::RequestFuture => invalid!(received_on => "Tanggal diterima tidak boleh di masa depan."),
        Refusal::RequestPending => {
            invalid!(kind => "Masih ada permintaan lain yang menunggu dijalankan. Batalkan dulu permintaan itu.")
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
    use crate::domains::ats::delivery::http::responses::{
        AppliedView, CandidateView, ConsentText, KeepingView, Opening,
    };
    use crate::domains::ats::{manage_candidates, manage_pipeline, manage_retention, ports};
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
        let keeping = manage_retention::of_candidate(&ports, workspace.scope(), &found.candidate).await?;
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
                retention => KeepingView::of(keeping),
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
    use crate::domains::ats::delivery::http::responses::{Allowed, ChannelPostView};
    use crate::domains::ats::{Ports, RequisitionStatus, manage_pipeline, manage_requisitions, manage_sourcing, ports};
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
        let finished = matches!(status, Status::Closed | Status::Filled | Status::Cancelled);
        let remaining = if recruits && finished {
            manage_pipeline::remaining(&ports, scope, id).await?
        } else {
            0
        };
        let posts: Vec<ChannelPostView> = if recruits {
            manage_sourcing::posts(&ports, scope, id)
                .await?
                .into_iter()
                .map(ChannelPostView::from)
                .collect()
        } else {
            Vec::new()
        };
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
            // Where it was published is written from the time it is approved.
            post: recruits && !matches!(status, Status::Draft | Status::Pending),
            end_remaining: remaining > 0,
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
                posts => posts,
                remaining => remaining,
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
        Refusal::Cleared => {
            invalid!(scores => "Data kandidat ini sudah dihapus sesuai masa simpan; penilaian tidak lagi diterima.")
        }
        Refusal::Scored => invalid!(action => "Wawancara yang sudah dinilai tidak bisa diubah atau dibatalkan."),
        Refusal::BadScore => invalid!(scores => "Nilai setiap kriteria dengan 1 sampai 5."),
        Refusal::AlreadyScored => {
            invalid!(scores => "Anda sudah mengirim penilaian untuk wawancara ini, dan tidak bisa diubah.")
        }
        Refusal::StillOpen => {
            invalid!(action => "Lowongan ini masih berjalan. Tutup dulu sebelum mengakhiri lamarannya.")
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
    use crate::domains::ats::{
        ApplicationStatus, Change, OnboardingRepository as _, Ports as _, manage_interviews, manage_offers,
        manage_pipeline, may_change, ports,
    };
    use crate::shared::auth::access::permission;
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
        // Becoming an employee is recruitment's keeper's to do, from the hired stage.
        let conversion = if application == ApplicationStatus::Hired && workspace.can(permission::ATS_MANAGE).await? {
            let done = ports.onboarding().conversion_of(workspace.scope(), id).await?;

            Some(serde_json::json!({ "id": done.map(|one| one.id) }))
        } else {
            None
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
                conversion => conversion,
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

    use crate::domains::ats::delivery::http::requests::{InterviewForm, RecruiterAction, RescheduleForm};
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

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<RescheduleForm>,
    ) -> laravel::Result<Redirect> {
        let asked = form.rescheduling();
        let done = manage_interviews::reschedule(&ports(), &workspace.tenant, &workspace.user, id, asked).await?;
        if let Err(refusal) = done {
            super::refuse_pipeline(refusal)?;
        }
        inertia::flash("toast", "Jadwal wawancara diubah.")?;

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
        let done = manage_offers::respond(
            &ports(),
            &workspace.tenant,
            Some(&workspace.user),
            id,
            outcome,
            form.reason,
        )
        .await?;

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

/// The refusal of a conversion as a message under the field that can put it right. What no field can
/// put right is said under `action`.
fn refuse_conversion(refusal: ConversionRefusal) -> laravel::Result<()> {
    use ConversionRefusal as Refusal;

    let message = conversion_refusal(refusal);
    match refusal {
        Refusal::Unknown => laravel::abort_unless(false, 404),
        Refusal::NoOffer => invalid!(confirm_no_offer => message),
        Refusal::NumberTaken => invalid!(employee_number => message),
        Refusal::EmailTaken => invalid!(email => message),
        Refusal::NikTaken => invalid!(nik => message),
        Refusal::NoEmployee => invalid!(employee_id => message),
        Refusal::BadSalary => invalid!(salary => message),
        _ => invalid!(action => message),
    }
}

fn refuse_onboarding(refusal: OnboardingRefusal) -> laravel::Result<()> {
    use OnboardingRefusal as Refusal;

    match refusal {
        Refusal::Unknown => laravel::abort_unless(false, 404),
        Refusal::BadName => invalid!(name => "Isi nama templatnya, paling banyak 120 karakter."),
        Refusal::BadItems => invalid!(items => "Isi 1 sampai 50 tugas."),
        Refusal::BadTitle => invalid!(items => "Setiap tugas perlu judul, paling banyak 150 karakter."),
        Refusal::BadDue => {
            invalid!(items => "Tenggat paling awal 90 hari sebelum dan paling lambat 365 hari sesudah mulai.")
        }
        Refusal::BadDependency => invalid!(items => "Prasyarat menunjuk tugas yang tidak ada."),
        Refusal::Circular => invalid!(items => "Prasyarat tugas tidak boleh melingkar."),
        Refusal::BadDepartment => {
            invalid!(department_id => "Departemen itu tidak ada, atau sudah punya templat sendiri.")
        }
        Refusal::BadOwner => {
            invalid!(owner_employee_id => "Pilih karyawan yang boleh mengerjakan tugas onboarding.")
        }
        Refusal::Waiting => invalid!(action => "Selesaikan dulu tugas prasyaratnya."),
        Refusal::NeedsEvidence => invalid!(file => "Unggah berkas bukti tugas ini."),
        Refusal::BadFile => invalid!(file => "Bukti harus PDF, PNG, atau JPG."),
        Refusal::FileTooLarge => invalid!(file => "Ukuran berkas paling besar 5 MB."),
        Refusal::LongNote => invalid!(note => "Catatan paling banyak 500 karakter."),
    }
}

/// What the person is to onboarding tasks, or `403` when they have no part in them.
async fn worker(ports: &impl Ports, workspace: &Workspace) -> laravel::Result<Worker> {
    let manages = workspace.can(permission::ATS_MANAGE).await?;
    let works = workspace.can(permission::ONBOARDING_WORK).await?;
    if !manages && !works {
        workspace.authorize(permission::SELF_VIEW).await?;
    }
    let own = ports.staff().of_account(workspace.scope(), workspace.user.id).await?;

    Ok(Worker {
        employee_id: own.filter(|own| !own.status.has_left()).map(|own| own.id),
        holds_work: works || manages,
        manages,
    })
}

/// Whether the amounts of pay on tasks are for this person to read.
async fn sees_pay(workspace: &Workspace) -> laravel::Result<bool> {
    Ok(workspace.can(permission::ATS_MANAGE).await? || workspace.can(permission::PAYROLL_MANAGE).await?)
}

pub mod conversions {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;
    use laravel::validation::{Validate as _, invalid};

    use crate::domains::ats::delivery::http::requests::ConversionForm;
    use crate::domains::ats::delivery::http::responses::{
        ConversionSubject, ConversionSuggestion, MatchView, conversion_refusal,
    };
    use crate::domains::ats::{Becoming, Converting, Ports as _, Rights, convert_candidate, ports};
    use crate::domains::employees::{ContractEndProblem, EmployeeForm, EmployeeStatus, EmploymentType};
    use crate::domains::organization::manage_structure;
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn create(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Page> {
        workspace.authorize(permission::ATS_MANAGE).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let preview = convert_candidate::preview(&ports, scope, id).await?.or_abort(404)?;
        let departments = manage_structure::departments(ports.organization(), scope).await?;
        let positions = manage_structure::positions(ports.organization(), scope).await?;
        let requisition = preview.requisition;
        let candidate = preview.candidate;
        let offer = preview.offer;
        let subject = ConversionSubject {
            application_id: preview.application.id,
            candidate_name: candidate.details.full_name.clone(),
            has_cv: candidate.cv.is_some(),
            requisition_id: requisition.id,
            requisition_number: requisition.number.clone(),
            requisition_title: requisition.details.title.clone(),
        };
        let suggestion = ConversionSuggestion {
            full_name: candidate.details.full_name,
            email: candidate.details.email,
            phone: candidate.details.phone,
            birth_date: candidate.details.birth_date.map(|day| day.to_string()),
            department: departments
                .iter()
                .find(|one| Some(one.id) == requisition.details.department_id)
                .map(|one| one.name.clone()),
            position: offer
                .as_ref()
                .map_or(requisition.details.position_title.clone(), |offer| {
                    offer.terms.job_title.clone()
                }),
            hire_date: offer.as_ref().map(|offer| offer.terms.start_date.to_string()),
            salary: offer.as_ref().map(|offer| offer.terms.salary),
        };
        let can = serde_json::json!({
            "create": workspace.can(permission::EMPLOYEES_CREATE).await?,
            "link": workspace.can(permission::EMPLOYEES_VIEW).await?,
            "sensitive": workspace.can(permission::EMPLOYEES_SENSITIVE).await?,
            "payroll": workspace.can(permission::PAYROLL_MANAGE).await?,
        });
        // Who is on record is for those who may see employee records; the others are told only
        // whether that person still works here.
        let may_view = workspace.can(permission::EMPLOYEES_VIEW).await?;
        let on_record = (!may_view && !preview.matches.is_empty()).then(|| {
            let working = preview.matches.iter().any(|one| !one.employee.status.has_left());
            if working { "working" } else { "former" }
        });
        let matches: Vec<MatchView> = preview
            .matches
            .into_iter()
            .filter(|_| may_view)
            .map(MatchView::from)
            .collect();

        Ok(inertia::render(
            "ats/Conversion",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                subject => subject,
                suggestion => suggestion,
                matches => matches,
                on_record => on_record,
                blocked => preview.blocked.map(conversion_refusal),
                offer_accepted => offer.is_some(),
                conversion_id => preview.conversion.map(|conversion| conversion.id),
                departments => departments.into_iter().map(|one| one.name).collect::<Vec<_>>(),
                positions => positions.into_iter().map(|one| one.title).collect::<Vec<_>>(),
                today => tenancy::today().to_string(),
                can => can,
            },
        ))
    }

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<ConversionForm>,
    ) -> laravel::Result<Redirect> {
        let needed = if form.mode == "link" {
            permission::EMPLOYEES_VIEW
        } else {
            permission::EMPLOYEES_CREATE
        };
        workspace.authorize(needed).await?;
        let rights = Rights {
            payroll: workspace.can(permission::PAYROLL_MANAGE).await?,
            sensitive: workspace.can(permission::EMPLOYEES_SENSITIVE).await?,
        };
        let command = Converting {
            start_date: form.hire_date,
            salary: form.salary,
            record_salary: form.record_salary.unwrap_or_default(),
            keep_cv: form.keep_cv.unwrap_or_default(),
            confirm_no_offer: form.confirm_no_offer.unwrap_or_default(),
            becoming: becoming(form).await?,
        };
        let ports = ports();
        // Boxed: creating a record under this many nested transactions is deep for one thread's stack.
        let run = convert_candidate::run(&ports, &workspace.tenant, &workspace.user, id, &command, rights);
        let done = Box::pin(run).await?;
        match done {
            Ok(conversion) => {
                inertia::flash("toast", "Kandidat menjadi karyawan. Tugas onboarding dibuat.")?;

                Ok(Redirect::to(format!("/ats/onboarding/{}", conversion.id)).status(303))
            }
            Err(refusal) => {
                super::refuse_conversion(refusal)?;

                Ok(Redirect::back().status(303))
            }
        }
    }

    /// The new record is held to the same rules as one typed on the employee form.
    async fn becoming(form: ConversionForm) -> laravel::Result<Becoming> {
        if form.mode == "link" {
            let Some(employee_id) = form.employee_id else {
                invalid!(employee_id => "Pilih karyawan yang cocok dari daftar.");
            };

            return Ok(Becoming::Linked { employee_id });
        }
        let start = form.hire_date;
        let record = EmployeeForm {
            employee_number: form.employee_number.unwrap_or_default().trim().to_owned(),
            full_name: form.full_name.unwrap_or_default().trim().to_owned(),
            email: form
                .email
                .map(|email| email.trim().to_lowercase())
                .filter(|email| !email.is_empty()),
            phone: form.phone,
            birth_date: form.birth_date,
            gender: form.gender,
            department: form.department,
            position: form.position,
            hire_date: Some(start),
            status: EmployeeStatus::Active,
            address: form.address,
            reason: None,
            effective_date: None,
            employment_type: form.employment_type.clone(),
            contract_end: form.contract_end,
        };
        record.validate().await?;
        let Some(employment_type) = form.employment_type.as_deref().and_then(EmploymentType::parse) else {
            invalid!(employment_type => "Pilih jenis hubungan kerja.");
        };
        match employment_type.contract_end_problem(start, form.contract_end) {
            None => {}
            Some(ContractEndProblem::Missing) => invalid!(contract_end => "Isi akhir kontrak untuk jenis ini."),
            Some(ContractEndProblem::NotAllowed) => {
                invalid!(contract_end => "Karyawan tetap tidak punya akhir kontrak.")
            }
            Some(ContractEndProblem::BeforeItStarts) => {
                invalid!(contract_end => "Akhir kontrak tidak boleh sebelum tanggal mulai.")
            }
        }

        Ok(Becoming::Created {
            details: Box::new(record.details()),
            employment_type,
            contract_end: form.contract_end,
            nik: form.nik,
            confirm_former: form.confirm_former.unwrap_or_default(),
        })
    }
}

pub mod onboardings {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::responses::{Assignee, OnboardingEmployeeView, ReadyView, TaskView};
    use crate::domains::ats::{Ports as _, manage_onboarding, ports};
    use crate::domains::employees::may_invite;
    use crate::domains::organization::{People as _, Ports as _};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::ATS_MANAGE).await?;
        let rows: Vec<ReadyView> = manage_onboarding::board(&ports(), workspace.scope())
            .await?
            .into_iter()
            .map(ReadyView::from)
            .collect();

        Ok(inertia::render(
            "ats/Onboarding",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                rows => rows,
                today => tenancy::today().to_string(),
            },
        ))
    }

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Page> {
        workspace.authorize(permission::ATS_MANAGE).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let found = manage_onboarding::of_conversion(&ports, scope, id)
            .await?
            .or_abort(404)?;
        let names = super::people_names(&ports, &workspace).await?;
        let employee = found.employee;
        let invitable = workspace.can(permission::EMPLOYEES_INVITE).await?
            && may_invite(employee.status, employee.hire_date, tenancy::today());
        let can = serde_json::json!({
            "activate": OnboardingEmployeeView::from(&employee).waiting,
            "invite": invitable,
            "view_employee": workspace.can(permission::EMPLOYEES_VIEW).await?,
            "payroll": workspace.can(permission::PAYROLL_MANAGE).await?,
        });
        let assignees: Vec<Assignee> = manage_onboarding::assignable(&ports, &workspace.tenant)
            .await?
            .into_iter()
            .map(Assignee::from)
            .collect();
        // A manager's task may go to anyone working here.
        let everyone: Vec<Assignee> = ports
            .organization()
            .people()
            .all(scope)
            .await?
            .into_iter()
            .filter(|person| person.here())
            .map(Assignee::from)
            .collect();
        let tasks: Vec<TaskView> = found
            .tasks
            .into_iter()
            .map(|one| TaskView::of(one, &names, true))
            .collect();
        let view = OnboardingEmployeeView::from(&employee);

        Ok(inertia::render(
            "ats/OnboardingEmployee",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                conversion_id => found.conversion.id,
                mode => found.conversion.mode,
                start_date => found.conversion.start_date.to_string(),
                employee => view,
                access_state => found.access_state,
                tasks => tasks,
                assignees => assignees,
                managers => everyone,
                can => can,
            },
        ))
    }
}

pub mod onboarding_activations {
    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::domains::ats::delivery::http::requests::OnboardingAction;
    use crate::domains::ats::{manage_onboarding, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<OnboardingAction>,
    ) -> laravel::Result<Redirect> {
        match manage_onboarding::activate(&ports(), &workspace.tenant, &workspace.user, id).await? {
            Ok(true) => inertia::flash("toast", "Karyawan diaktifkan mulai hari ini.")?,
            Ok(false) => invalid!(action => "Karyawan ini tidak sedang menunggu tanggal mulai."),
            Err(refusal) => super::refuse_onboarding(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod onboarding_invitations {
    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::session::Session;
    use laravel::validation::invalid;

    use crate::domains::ats::delivery::http::requests::OnboardingAction;
    use crate::domains::ats::{InviteRefusal, manage_onboarding, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        session: Session,
        Params(id): Params<u64>,
        Valid(_): Valid<OnboardingAction>,
    ) -> laravel::Result<Redirect> {
        workspace.authorize(permission::EMPLOYEES_INVITE).await?;
        let token = sso_sas::access_token(&session).await?;
        let asked = manage_onboarding::invite(&ports(), &workspace.tenant, &workspace.user, token, id).await?;
        match asked {
            Ok(invitation) => {
                if let Some(problem) = invitation.problem {
                    invalid!(action => problem);
                }
                if invitation.invited == 0 {
                    invalid!(action => "Undangan tidak terkirim. Periksa email karyawan ini di halamannya.");
                }
                inertia::flash("toast", "Undangan dikirim.")?;
            }
            Err(InviteRefusal::Unknown) => laravel::abort_unless(false, 404)?,
            Err(InviteRefusal::NotYet) => {
                invalid!(action => "Undangan dapat dikirim paling cepat seminggu sebelum hari pertama.");
            }
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod onboarding_tasks {
    use laravel::inertia::{self, Page, props};

    use crate::domains::ats::delivery::http::responses::TaskView;
    use crate::domains::ats::{manage_onboarding, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        let ports = ports();
        let worker = super::worker(&ports, &workspace).await?;
        let listed = manage_onboarding::mine(&ports, workspace.scope(), &worker).await?;
        let names = super::people_names(&ports, &workspace).await?;
        let pay = super::sees_pay(&workspace).await?;
        let tasks: Vec<TaskView> = listed.into_iter().map(|one| TaskView::of(one, &names, pay)).collect();

        Ok(inertia::render(
            "ats/OnboardingTasks",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                tasks => tasks,
                linked => worker.employee_id.is_some(),
            },
        ))
    }
}

pub mod onboarding_task_owners {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::TaskOwnerForm;
    use crate::domains::ats::{manage_onboarding, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<TaskOwnerForm>,
    ) -> laravel::Result<Redirect> {
        let done =
            manage_onboarding::assign(&ports(), &workspace.tenant, &workspace.user, id, form.owner_employee_id).await?;
        match done {
            Ok(()) => inertia::flash("toast", "Penanggung jawab disimpan.")?,
            Err(refusal) => super::refuse_onboarding(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod onboarding_task_completions {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::TaskCompletionForm;
    use crate::domains::ats::{Finishing, Upload, manage_onboarding, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<TaskCompletionForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let worker = super::worker(&ports, &workspace).await?;
        let evidence = match form.file {
            Some(file) => Some(Upload {
                name: file.client_name().to_owned(),
                contents: file.bytes().await?.to_vec(),
            }),
            None => None,
        };
        let finishing = Finishing {
            note: form.note,
            evidence,
        };
        let done =
            manage_onboarding::complete(&ports, &workspace.tenant, &workspace.user, &worker, id, finishing).await?;
        match done {
            Ok(()) => inertia::flash("toast", "Tugas ditandai selesai.")?,
            Err(refusal) => super::refuse_onboarding(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod onboarding_task_evidence {
    use laravel::prelude::*;

    use crate::domains::ats::{Download, manage_onboarding, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Response> {
        let ports = ports();
        let worker = super::worker(&ports, &workspace).await?;
        let found = manage_onboarding::evidence(&ports, &workspace.tenant, &workspace.user, &worker, id).await?;
        let (file, contents) = match found {
            Ok(found) => found,
            Err(refusal) => {
                super::refuse_onboarding(refusal)?;
                return Err(laravel::abort_with(404, "Berkas tidak ada."));
            }
        };

        Ok(super::file(Download {
            name: file.name,
            mime: file.mime,
            contents,
        }))
    }
}

pub mod onboarding_templates {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::{OnboardingAction, TemplateForm};
    use crate::domains::ats::delivery::http::responses::{Assignee, DepartmentOption, TemplateView};
    use crate::domains::ats::{Ports as _, manage_onboarding, ports};
    use crate::domains::organization::manage_structure;
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::ATS_MANAGE).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let templates: Vec<TemplateView> = manage_onboarding::templates(&ports, scope)
            .await?
            .into_iter()
            .map(TemplateView::from)
            .collect();
        let departments: Vec<DepartmentOption> = manage_structure::departments(ports.organization(), scope)
            .await?
            .into_iter()
            .map(|one| DepartmentOption {
                id: one.id,
                name: one.name,
            })
            .collect();
        let assignees: Vec<Assignee> = manage_onboarding::assignable(&ports, &workspace.tenant)
            .await?
            .into_iter()
            .map(Assignee::from)
            .collect();

        Ok(inertia::render(
            "ats/OnboardingTemplates",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                templates => templates,
                departments => departments,
                assignees => assignees,
            },
        ))
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<TemplateForm>) -> laravel::Result<Redirect> {
        let asked = form.templating()?;
        match manage_onboarding::save_template(&ports(), &workspace.tenant, &workspace.user, asked).await? {
            Ok(()) => inertia::flash("toast", "Templat disimpan.")?,
            Err(refusal) => super::refuse_onboarding(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<OnboardingAction>,
    ) -> laravel::Result<Redirect> {
        match manage_onboarding::remove_template(&ports(), &workspace.tenant, &workspace.user, id).await? {
            Ok(()) => inertia::flash("toast", "Templat dihapus.")?,
            Err(refusal) => super::refuse_onboarding(refusal)?,
        }

        Ok(Redirect::back().status(303))
    }
}

fn refuse_sourcing(refusal: SourcingRefusal) -> laravel::Result<()> {
    use SourcingRefusal as Refusal;

    match refusal {
        Refusal::Unknown => laravel::abort_unless(false, 404),
        Refusal::BadChannel => invalid!(channel => "Isi nama kanal, paling banyak 80 karakter."),
        Refusal::BadLink => invalid!(link => "Tautan harus diawali http:// atau https://, tanpa spasi."),
        Refusal::BadDate => invalid!(posted_on => "Tanggalnya tidak boleh di masa depan."),
        Refusal::BadAmount => invalid!(amount => "Biaya antara Rp1 dan Rp1.000.000.000.000."),
        Refusal::BadNote => invalid!(note => "Catatan paling banyak 200 karakter."),
    }
}

/// The days a report looks at: the last twelve months unless asked otherwise.
fn period(asked: PeriodQuery) -> Period {
    let to = asked.to.unwrap_or_else(tenancy::today);
    let from = asked.from.unwrap_or_else(|| a_year_before(to));
    if from > to {
        Period { from: to, to: from }
    } else {
        Period { from, to }
    }
}

fn a_year_before(day: Date) -> Date {
    day.checked_sub(12.months())
        .and_then(|earlier| earlier.tomorrow())
        .unwrap_or(day)
}

pub mod recruitment_reports {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::PeriodQuery;
    use crate::domains::ats::delivery::http::responses::{FunnelView, ReportView, SourceCostView};
    use crate::domains::ats::{ports, report_recruitment};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace, Query(asked): Query<PeriodQuery>) -> laravel::Result<Page> {
        let manages = workspace.can(permission::ATS_MANAGE).await?;
        if !manages {
            workspace.authorize(permission::ATS_RECRUIT).await?;
        }
        let ports = ports();
        let scope = workspace.scope();
        let period = super::period(asked);
        let funnel = report_recruitment::funnel(&ports, scope, period).await?;
        let report = if manages {
            Some(ReportView::from(
                Box::pin(report_recruitment::overview(&ports, scope, period)).await?,
            ))
        } else {
            None
        };
        let costs: Vec<SourceCostView> = report_recruitment::costs(&ports, scope)
            .await?
            .into_iter()
            .map(SourceCostView::from)
            .collect();

        Ok(inertia::render(
            "ats/Reports",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                from => period.from.to_string(),
                to => period.to.to_string(),
                today => tenancy::today().to_string(),
                funnel => FunnelView::from(funnel),
                report => report,
                costs => costs,
            },
        ))
    }
}

pub mod recruitment_report_files {
    use laravel::http::{Download, IntoResponse, header};
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::PeriodQuery;
    use crate::domains::ats::delivery::http::responses::{funnel_rows, report_rows};
    use crate::domains::ats::{ports, report_recruitment};
    use crate::shared::auth::access::permission;
    use crate::shared::files::spreadsheet::csv_bytes;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(
        workspace: Workspace,
        Params(section): Params<String>,
        Query(asked): Query<PeriodQuery>,
    ) -> laravel::Result<Response> {
        // Those who recruit read the funnel; the rest is for whoever keeps recruitment.
        let manages = workspace.can(permission::ATS_MANAGE).await?;
        if !manages {
            workspace.authorize(permission::ATS_RECRUIT).await?;
            laravel::abort_unless(section == "funnel", 403)?;
        }
        let ports = ports();
        let scope = workspace.scope();
        let period = super::period(asked);
        let rows = if section == "funnel" {
            funnel_rows(&report_recruitment::funnel(&ports, scope, period).await?)
        } else {
            let report = Box::pin(report_recruitment::overview(&ports, scope, period)).await?;
            report_rows(&section, &report).or_abort(404)?
        };
        let contents = csv_bytes(&rows)?;
        report_recruitment::exported(&ports, &workspace.tenant, &workspace.user, &section, period).await?;

        let name = format!("rekrutmen-{section}-{}_{}.csv", period.from, period.to);
        let mut response = Download::new(name, contents).into_response();
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));

        Ok(response)
    }
}

pub mod source_costs {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::{RecruitmentAction, SourceCostForm};
    use crate::domains::ats::{manage_sourcing, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<SourceCostForm>) -> laravel::Result<Redirect> {
        let asked = form.spending()?;
        let done = manage_sourcing::spend(&ports(), &workspace.tenant, &workspace.user, asked).await?;
        if let Err(refusal) = done {
            // A cost has one date, under its own name on the form.
            if refusal == crate::domains::ats::SourcingRefusal::BadDate {
                laravel::validation::invalid!(spent_on => "Tanggal biaya tidak boleh di masa depan.");
            }
            super::refuse_sourcing(refusal)?;
        }
        inertia::flash("toast", "Biaya dicatat.")?;

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<RecruitmentAction>,
    ) -> laravel::Result<Redirect> {
        let done = manage_sourcing::remove_cost(&ports(), &workspace.tenant, &workspace.user, id).await?;
        if let Err(refusal) = done {
            super::refuse_sourcing(refusal)?;
        }
        inertia::flash("toast", "Catatan biaya dihapus.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod requisition_channel_posts {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::{ChannelPostForm, RecruitmentAction};
    use crate::domains::ats::{manage_sourcing, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<ChannelPostForm>,
    ) -> laravel::Result<Redirect> {
        let done = manage_sourcing::post(&ports(), &workspace.tenant, &workspace.user, id, form.posting()).await?;
        if let Err(refusal) = done {
            super::refuse_sourcing(refusal)?;
        }
        inertia::flash("toast", "Publikasi dicatat.")?;

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params((id, post)): Params<(u64, u64)>,
        Valid(_): Valid<RecruitmentAction>,
    ) -> laravel::Result<Redirect> {
        let done = manage_sourcing::remove_post(&ports(), &workspace.tenant, &workspace.user, id, post).await?;
        if let Err(refusal) = done {
            super::refuse_sourcing(refusal)?;
        }
        inertia::flash("toast", "Catatan publikasi dihapus.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod requisition_closures {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::RecruitmentAction;
    use crate::domains::ats::{manage_pipeline, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<RecruitmentAction>,
    ) -> laravel::Result<Redirect> {
        let done = manage_pipeline::end_remaining(&ports(), &workspace.tenant, &workspace.user, id).await?;
        let ended = match done {
            Ok(ended) => ended,
            Err(refusal) => {
                super::refuse_pipeline(refusal)?;

                return Ok(Redirect::back().status(303));
            }
        };
        let mut said = format!("{} lamaran diakhiri.", ended.ended);
        if ended.left > 0 {
            said.push_str(&format!(
                " {} dibiarkan karena sudah diterima atau ada di tahap Hired.",
                ended.left
            ));
        }
        inertia::flash("toast", said)?;

        Ok(Redirect::back().status(303))
    }
}

pub mod candidate_data_requests {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::{DataRequestForm, RecruiterAction};
    use crate::domains::ats::{manage_retention, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<DataRequestForm>,
    ) -> laravel::Result<Redirect> {
        let asked = form.requesting()?;
        let done = manage_retention::record_request(&ports(), &workspace.tenant, &workspace.user, id, asked).await?;
        if let Err(refusal) = done {
            super::refuse_candidate(refusal)?;
        }
        inertia::flash("toast", "Permintaan dicatat.")?;

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params((id, asked)): Params<(u64, u64)>,
        Valid(_): Valid<RecruiterAction>,
    ) -> laravel::Result<Redirect> {
        let done = manage_retention::cancel_request(&ports(), &workspace.tenant, &workspace.user, id, asked).await?;
        if let Err(refusal) = done {
            super::refuse_candidate(refusal)?;
        }
        inertia::flash("toast", "Permintaan dibatalkan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod candidate_shared_cvs {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::{CvForm, RecruiterAction};
    use crate::domains::ats::{manage_candidates, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Response> {
        workspace.authorize(permission::ATS_RECRUIT).await?;
        let found = manage_candidates::download_shared_cv(&ports(), &workspace.tenant, &workspace.user, id)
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
        let kept =
            manage_candidates::attach_shared_cv(&ports(), &workspace.tenant, &workspace.user, id, upload).await?;
        if let Err(refusal) = kept {
            super::refuse_candidate(refusal)?;
        }
        inertia::flash("toast", "CV tanpa kontak disimpan.")?;

        Ok(Redirect::back().status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<RecruiterAction>,
    ) -> laravel::Result<Redirect> {
        let done = manage_candidates::remove_shared_cv(&ports(), &workspace.tenant, &workspace.user, id).await?;
        if let Err(refusal) = done {
            super::refuse_candidate(refusal)?;
        }
        inertia::flash("toast", "CV tanpa kontak dihapus.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod application_shared_cvs {
    use laravel::prelude::*;

    use crate::domains::ats::{manage_interviews, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Response> {
        let ports = ports();
        let looker = super::looker(&ports, &workspace).await?;
        let found = manage_interviews::shared_cv(&ports, &workspace.tenant, &workspace.user, looker, id)
            .await?
            .or_abort(404)?;

        Ok(super::file(found))
    }
}

pub mod retention_settings {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::ats::delivery::http::requests::RetentionForm;
    use crate::domains::ats::delivery::http::responses::WaitingRequest;
    use crate::domains::ats::{MAX_RETENTION_MONTHS, RetentionRefusal, manage_retention, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::ATS_MANAGE).await?;
        let ports = ports();
        let settings = manage_retention::settings(&ports, workspace.scope()).await?;
        // Names are recruitment's to read; keeping the setting does not by itself show them.
        let named = workspace.can(permission::ATS_RECRUIT).await?;
        let waiting: Vec<WaitingRequest> = manage_retention::waiting(&ports, workspace.scope())
            .await?
            .into_iter()
            .map(|(request, candidate)| WaitingRequest::of(request, &candidate, named))
            .collect();

        Ok(inertia::render(
            "ats/Retention",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                settings => serde_json::json!({ "months": settings.months, "mode": settings.mode.as_str() }),
                max_months => MAX_RETENTION_MONTHS,
                waiting => waiting,
                can => serde_json::json!({ "open_candidates": named }),
            },
        ))
    }

    pub async fn update(workspace: Workspace, Valid(form): Valid<RetentionForm>) -> laravel::Result<Redirect> {
        let asked = form.settings()?;
        let saved = manage_retention::save_settings(&ports(), &workspace.tenant, &workspace.user, asked).await?;
        if let Err(RetentionRefusal::BadMonths) = saved {
            laravel::validation::invalid!(months => "Masa simpan 1 sampai 12 bulan.");
        }
        inertia::flash("toast", "Pengaturan retensi disimpan.")?;

        Ok(Redirect::back().status(303))
    }
}
