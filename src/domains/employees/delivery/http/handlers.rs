//! One module per resource; the routes name them.

use laravel::validation::invalid;

use crate::domains::employees::delivery::http::requests::ProfileChangeForm;
use crate::domains::employees::{
    ChangeRefusal, ContractEndProblem, DeletionRefusal, Employee, EmploymentTerms, Ports, ProfileRefusal,
    ProfileRequest, browse_employees, change_profile, manage_documents, movement_only_message, ports,
};
use crate::domains::organization::LineRefusal;
use crate::shared::tenancy::TenantScope;
use crate::shared::tenancy::workspace::Workspace;

pub mod employee_access {
    //! Giving one employee a login, sending the invitation again, and taking it away.

    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::session::Session;
    use laravel::validation::invalid;

    use super::employee_invitations::report;
    use crate::domains::employees::delivery::http::requests::AccessRequest;
    use crate::domains::employees::{browse_employees, link_account as linking, manage_access, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        session: Session,
        Params(id): Params<u64>,
        Valid(_): Valid<AccessRequest>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let employee = browse_employees::find(&ports, workspace.scope(), id).await?;
        let back = format!("/employees/{}", employee.id);
        let token = sso_sas::access_token(&session).await?;
        report(manage_access::invite(&ports, &workspace.tenant, &workspace.user, token, vec![employee]).await?)?;

        Ok(Redirect::to(back).status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<AccessRequest>,
    ) -> laravel::Result<Redirect> {
        let (ports, scope) = (ports(), workspace.scope());
        let employee = browse_employees::find(&ports, scope, id).await?;
        let sub = linking::account_of(&ports, &employee).await?.map(|account| account.sub);
        if sub.is_none() && employee.email.is_none() {
            invalid!(access => "Karyawan ini tidak punya email maupun akun.");
        }
        let free =
            manage_access::not_held_by_others(&ports, scope, employee.id, sub.as_deref(), employee.email.as_deref())
                .await?;
        if free == (None, None) {
            invalid!(access => "Akses ini dipakai data karyawan lain yang masih bekerja. Cabut dari data itu.");
        }
        manage_access::revoke(&ports, &workspace.tenant, &workspace.user, &employee, sub).await?;
        inertia::flash("toast", "Pencabutan akses diproses.")?;

        Ok(Redirect::to(format!("/employees/{}", employee.id)).status(303))
    }
}

pub mod employee_accounts {
    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::domains::employees::delivery::http::requests::{Linking, Unlinking};
    use crate::domains::employees::{LinkRefusal, browse_employees, link_account as linking, ports};
    use crate::shared::tenancy::workspace::Workspace;

    const UNAVAILABLE: &str = "Akun yang dipilih tidak tersedia untuk ditautkan.";
    const ALREADY_LINKED: &str = "Karyawan ini sudah tertaut ke akun. Lepas akun lebih dulu.";

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<Linking>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let mut employee = browse_employees::find(&ports, workspace.scope(), id).await?;
        let linked =
            linking::link_chosen(&ports, &workspace.tenant, &workspace.user, &mut employee, form.user_id).await?;
        match linked {
            Ok(()) => {}
            Err(LinkRefusal::AlreadyLinked) => invalid!(user_id => ALREADY_LINKED),
            Err(LinkRefusal::Unavailable) => invalid!(user_id => UNAVAILABLE),
        }
        inertia::flash("toast", "Akun ditautkan.")?;

        Ok(Redirect::to(format!("/employees/{}", employee.id)).status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<Unlinking>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let mut employee = browse_employees::find(&ports, workspace.scope(), id).await?;
        if linking::unlink_chosen(&ports, &workspace.tenant, &workspace.user, &mut employee).await? {
            inertia::flash("toast", "Akun dilepas.")?;
        }

        Ok(Redirect::to(format!("/employees/{}", employee.id)).status(303))
    }
}

/// What a refused removal says.
fn refuse_deletion(refusal: DeletionRefusal) -> &'static str {
    match refusal {
        DeletionRefusal::HoldsAssets => "Karyawan ini masih memegang aset. Catat pengembaliannya dulu.",
        DeletionRefusal::ChangeWaiting => {
            "Masih ada perubahan kerja yang menunggu keputusan. Putuskan atau batalkan dulu."
        }
    }
}

/// What a refused change says, and under which field of the form it was asked with.
fn refuse_change(refusal: ChangeRefusal) -> (&'static str, &'static str) {
    match refusal {
        ChangeRefusal::NotFound => ("decision", "Perubahan itu tidak ditemukan."),
        ChangeRefusal::NotPending => ("decision", "Perubahan ini sudah diputuskan atau dibatalkan."),
        ChangeRefusal::OwnProposal => ("decision", "Pengajuan Anda sendiri harus diputuskan orang lain."),
        ChangeRefusal::OwnRecord => ("decision", "Anda tidak bisa memutuskan perubahan atas diri sendiri."),
        ChangeRefusal::OwnCancellation => (
            "change",
            "Pemberhentian yang sudah disetujui dibatalkan oleh orang selain pencatatnya.",
        ),
        ChangeRefusal::UnknownDepartment => ("department", "Departemen itu tidak ada di struktur."),
        ChangeRefusal::UnknownPosition => ("position", "Jabatan itu tidak ada di struktur."),
        ChangeRefusal::UnknownBranch => ("branch_id", "Cabang itu tidak ada."),
        ChangeRefusal::UnknownManager => (
            "manager_id",
            "Atasan itu tidak ditemukan, sudah berhenti, atau karyawan itu sendiri.",
        ),
        ChangeRefusal::Manager(LineRefusal::Cycle) => (
            "manager_id",
            "Atasan baru membuat lingkaran atasan. Ubah garis atasan lebih dulu.",
        ),
        ChangeRefusal::Manager(_) => ("manager_id", "Atasan baru tidak bisa ditetapkan. Periksa bagan atasan."),
    }
}

/// What in the terms this record cannot take: the field and what to say there.
async fn terms_problem(
    ports: &impl Ports,
    scope: TenantScope,
    employee: &Employee,
    terms: &EmploymentTerms,
) -> laravel::Result<Option<(&'static str, &'static str)>> {
    let problem = match terms.movement.ends() {
        Some(_) => None,
        None => terms
            .employment_type
            .contract_end_problem(terms.effective_date, terms.contract_end),
    };
    if let Some(problem) = problem {
        let message = match problem {
            ContractEndProblem::Missing => "Isi akhir kontrak untuk jenis ini.",
            ContractEndProblem::NotAllowed => "Karyawan tetap tidak punya akhir kontrak.",
            ContractEndProblem::BeforeItStarts => "Akhir kontrak tidak boleh sebelum tanggal berlaku.",
        };
        return Ok(Some(("contract_end", message)));
    }
    if let Some(document) = terms.document_id {
        let documents = manage_documents::of_employee(ports, scope, employee).await?;
        if !documents.iter().any(|kept| kept.id == document) {
            return Ok(Some(("document_id", "Dokumen itu bukan milik karyawan ini.")));
        }
    }

    Ok(None)
}

pub mod api_employment_changes {
    //! Another system asking for a change, which waits for a second person like any other.

    use laravel::axum::http::HeaderMap;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::employees::delivery::http::requests::{ApiEmploymentChangeForm, EmploymentChangeForm};
    use crate::domains::employees::delivery::http::responses::ApiEmploymentChangeView;
    use crate::domains::employees::{browse_employees, manage_employment, ports};
    use crate::shared::events::correlation_id;
    use crate::shared::events::idempotency::{self, Answer};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        headers: HeaderMap,
        Valid(form): Valid<ApiEmploymentChangeForm>,
    ) -> laravel::Result<Response> {
        let Some(key) = idempotency::key_of(&headers) else {
            return Ok(idempotency::no_key());
        };
        let terms = EmploymentChangeForm::from(form).terms();
        let asked = format!("POST /employees/{id}/employment-changes");
        let fingerprint = idempotency::fingerprint(&asked, format!("{terms:?}").as_bytes());

        idempotency::once(&workspace.tenant, &workspace.user.sub, &key, fingerprint, async || {
            let ports = ports();
            let employee = browse_employees::find(&ports, workspace.scope(), id).await?;
            if let Some((field, message)) = super::terms_problem(&ports, workspace.scope(), &employee, &terms).await? {
                return Ok(idempotency::refused(field, message));
            }
            let recorded =
                manage_employment::record(&ports, &workspace.tenant, &workspace.user, &employee, terms).await?;

            Ok(match recorded {
                Ok(change) => Answer {
                    status: 201,
                    body: json!({
                        "data": ApiEmploymentChangeView::from(change),
                        "correlation_id": correlation_id(),
                    }),
                },
                Err(refusal) => {
                    let (field, message) = super::refuse_change(refusal);
                    idempotency::refused(field, message)
                }
            })
        })
        .await
    }
}

pub mod employment_changes {
    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::domains::employees::delivery::http::requests::{Cancellation, EmploymentChangeForm};
    use crate::domains::employees::{ChangeRefusal, browse_employees, manage_employment, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<EmploymentChangeForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let employee = browse_employees::find(&ports, workspace.scope(), id).await?;
        let terms = form.terms();
        if let Some((field, message)) = super::terms_problem(&ports, workspace.scope(), &employee, &terms).await? {
            invalid!(field.to_owned() => message);
        }
        let back = format!("/employees/{}", employee.id);
        let asked = manage_employment::record(&ports, &workspace.tenant, &workspace.user, &employee, terms).await?;
        if let Err(refusal) = asked {
            let (field, message) = super::refuse_change(refusal);
            invalid!(field.to_owned() => message);
        }
        inertia::flash("toast", "Perubahan diajukan. Orang lain perlu menyetujuinya.")?;

        Ok(Redirect::to(back).status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params((id, change)): Params<(u64, u64)>,
        Valid(form): Valid<Cancellation>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let employee = browse_employees::find(&ports, workspace.scope(), id).await?;
        let cancelled = manage_employment::cancel(
            &ports,
            &workspace.tenant,
            &workspace.user,
            &employee,
            change,
            &form.reason,
        )
        .await?;
        if let Err(refusal) = cancelled {
            let message = match refusal {
                ChangeRefusal::Manager(_) => {
                    "Atasan sebelumnya akan membuat lingkaran atasan. Ubah garis atasan lebih dulu."
                }
                _ => "Hanya perubahan yang belum diterapkan yang bisa dibatalkan.",
            };
            invalid!(change => message);
        }
        inertia::flash("toast", "Perubahan dibatalkan.")?;

        Ok(Redirect::to(format!("/employees/{}", employee.id)).status(303))
    }
}

pub mod assets {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::employees::delivery::http::requests::AssetForm;
    use crate::domains::employees::{browse_employees, manage_assets, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<AssetForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let employee = browse_employees::find(&ports, workspace.scope(), id).await?;
        let handover = form.handover();
        let kept = manage_assets::hand_over(&ports, &workspace.tenant, &workspace.user, &employee, handover).await?;
        if let Err(refusal) = kept {
            super::company_assets::refuse(refusal)?;
        }
        inertia::flash("toast", "Serah terima dicatat.")?;

        Ok(Redirect::to(format!("/employees/{}", employee.id)).status(303))
    }
}

pub mod asset_returns {
    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::domains::employees::delivery::http::requests::AssetReturnForm;
    use crate::domains::employees::manage_assets::{self, TakingBack};
    use crate::domains::employees::{browse_employees, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params((id, asset)): Params<(u64, u64)>,
        Valid(form): Valid<AssetReturnForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let employee = browse_employees::find(&ports, workspace.scope(), id).await?;
        let taken = manage_assets::take_back(
            &ports,
            &workspace.tenant,
            &workspace.user,
            &employee,
            asset,
            form.returned(),
        )
        .await?;
        match taken {
            TakingBack::Done => {}
            TakingBack::NotHeld => invalid!(asset => "Aset ini tidak sedang dipegang karyawan tersebut."),
            TakingBack::BeforeHandover => {
                invalid!(returned_on => "Tanggal kembali tidak boleh sebelum tanggal serah terima.")
            }
        }
        inertia::flash("toast", "Pengembalian dicatat.")?;

        Ok(Redirect::to(format!("/employees/{}", employee.id)).status(303))
    }
}

pub mod company_assets {
    //! The company's inventory, and where each thing of it stands.

    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;
    use laravel::validation::invalid;
    use serde_json::json;

    use crate::domains::employees::delivery::http::requests::InventoryForm;
    use crate::domains::employees::delivery::http::responses::InventoryView;
    use crate::domains::employees::manage_assets::{self, Change};
    use crate::domains::employees::{AssetRefusal, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::EMPLOYEES_VIEW).await?;
        let assets = manage_assets::inventory(&ports(), workspace.scope()).await?;

        Ok(inertia::render(
            "company-assets/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                assets => assets.into_iter().map(InventoryView::from).collect::<Vec<_>>(),
                can => json!({
                    "update": workspace.can(permission::EMPLOYEES_UPDATE).await? && !workspace.restricted,
                }),
            },
        ))
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<InventoryForm>) -> laravel::Result<Redirect> {
        let (code, details) = (form.code.clone(), form.details());
        let added = manage_assets::register(&ports(), &workspace.tenant, &workspace.user, code, details).await?;
        if let Err(refusal) = added {
            refuse(refusal)?;
        }
        inertia::flash("toast", "Aset ditambahkan.")?;

        Ok(Redirect::to("/company-assets").status(303))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<InventoryForm>,
    ) -> laravel::Result<Redirect> {
        let (details, status) = (form.details(), form.status());
        let changed = manage_assets::change(&ports(), &workspace.tenant, &workspace.user, id, details, status).await?;
        match changed {
            Change::Done => {}
            Change::NotFound => laravel::abort_unless(false, 404)?,
            Change::SerialTaken => refuse(AssetRefusal::SerialTaken)?,
            Change::Held => {
                invalid!(status => "Aset yang sedang dipegang hanya berubah lewat pencatatan pengembalian.")
            }
        }
        inertia::flash("toast", "Aset diperbarui.")?;

        Ok(Redirect::to("/company-assets").status(303))
    }

    /// Says on the form why the inventory would not take it.
    pub(super) fn refuse(refusal: AssetRefusal) -> laravel::Result<()> {
        match refusal {
            AssetRefusal::CodeTaken => invalid!(code => "Kode aset sudah dipakai."),
            AssetRefusal::SerialTaken => invalid!(serial => "Nomor seri ini sudah terdaftar pada aset lain."),
            AssetRefusal::CodeUnavailable => {
                invalid!(code => "Aset dengan kode ini sedang tidak tersedia.")
            }
            AssetRefusal::SerialUnavailable => {
                invalid!(serial => "Aset dengan nomor seri ini sedang tidak tersedia.")
            }
        }
    }
}

pub mod documents {
    use laravel::http::{Download, header};
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::employees::delivery::http::requests::{DocumentRemoval, DocumentUpload};
    use crate::domains::employees::manage_documents::{self, Upload};
    use crate::domains::employees::{Document, browse_employees, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Params((id, document)): Params<(u64, u64)>) -> laravel::Result<Response> {
        workspace.authorize(permission::EMPLOYEES_SENSITIVE).await?;
        let ports = ports();
        let employee = browse_employees::find(&ports, workspace.scope(), id).await?;
        let file = manage_documents::read(&ports, &workspace.tenant, &workspace.user, &employee, document)
            .await?
            .or_abort(404)?;

        Ok(download(file))
    }

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<DocumentUpload>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let employee = browse_employees::find(&ports, workspace.scope(), id).await?;
        let upload = Upload {
            kind: form.kind(),
            name: form.file.client_name().to_owned(),
            // The `mimes` rule read it from the content, so there is one.
            mime: form.file.content_type().or_abort(422)?.to_owned(),
            expires_on: form.expires_on,
            contents: form.file.bytes().await?.to_vec(),
        };
        manage_documents::add(&ports, &workspace.tenant, &workspace.user, &employee, upload).await?;
        inertia::flash("toast", "Dokumen disimpan.")?;

        Ok(Redirect::to(format!("/employees/{}", employee.id)).status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params((id, document)): Params<(u64, u64)>,
        Valid(_): Valid<DocumentRemoval>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let employee = browse_employees::find(&ports, workspace.scope(), id).await?;
        let removed = manage_documents::remove(&ports, &workspace.tenant, &workspace.user, &employee, document).await?;
        laravel::abort_unless(removed, 404)?;
        inertia::flash("toast", "Dokumen dihapus.")?;

        Ok(Redirect::to(format!("/employees/{}", employee.id)).status(303))
    }

    /// The file under its own name, not to be kept by anything on the way.
    pub(super) fn download((document, contents): (Document, Vec<u8>)) -> Response {
        let mut response = Download::new(document.details.name, contents)
            .content_type(document.details.mime)
            .into_response();
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));

        response
    }
}

pub mod own_documents {
    use laravel::prelude::*;

    use crate::domains::employees::{browse_employees, manage_documents, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    /// A person's own paper. Whose it is comes from the session, never from the address.
    pub async fn show(workspace: Workspace, Params(document): Params<u64>) -> laravel::Result<Response> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let ports = ports();
        let own = browse_employees::of_account(&ports, workspace.scope(), workspace.user.id)
            .await?
            .or_abort(404)?;
        let file = manage_documents::read(&ports, &workspace.tenant, &workspace.user, &own, document)
            .await?
            .or_abort(404)?;

        Ok(super::documents::download(file))
    }
}

pub mod identity_export_requests {
    //! Asking for the file of identity numbers, and deciding what someone else asked.

    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::domains::employees::delivery::http::requests::{IdentityDecision, IdentityExportForm};
    use crate::domains::employees::export_identities::{self, Decided};
    use crate::domains::employees::ports;
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<IdentityExportForm>) -> laravel::Result<Redirect> {
        workspace.authorize(permission::EMPLOYEES_EXPORT).await?;
        export_identities::request(&ports(), &workspace.tenant, &workspace.user, form.wanted()).await?;
        inertia::flash(
            "toast",
            "Permintaan dikirim. Berkas bisa diunduh setelah disetujui orang lain.",
        )?;

        Ok(Redirect::to("/employee-reports").status(303))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<IdentityDecision>,
    ) -> laravel::Result<Redirect> {
        workspace.authorize(permission::EMPLOYEES_EXPORT).await?;
        let decided = export_identities::decide(&ports(), &workspace.tenant, &workspace.user, id, form.approve).await?;
        match decided {
            Decided::Done => inertia::flash("toast", "Keputusan disimpan.")?,
            Decided::NotFound => laravel::abort_unless(false, 404)?,
            Decided::OwnRequest => invalid!(decision => "Permintaan sendiri harus diputuskan orang lain."),
            Decided::AlreadyDecided => invalid!(decision => "Permintaan ini sudah diputuskan."),
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod identity_export_files {
    //! The file of an approved request, for the one who asked.

    use laravel::http::{Download, header};
    use laravel::prelude::*;

    use super::employee_exports::{content_type, file_name};
    use crate::domains::employees::export_identities::{self, Taken};
    use crate::domains::employees::ports;
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Response> {
        workspace.authorize(permission::EMPLOYEES_EXPORT).await?;
        workspace.authorize(permission::EMPLOYEES_SENSITIVE).await?;
        let (bytes, format) = match export_identities::take(&ports(), &workspace.tenant, &workspace.user, id).await? {
            Taken::File(bytes, format) => (bytes, format),
            Taken::NotFound => return Err(laravel::abort_with(404, "Permintaan tidak ditemukan.")),
            Taken::NotApproved => return Err(laravel::abort_with(403, "Permintaan ini belum disetujui.")),
            Taken::Expired => return Err(laravel::abort_with(410, "Persetujuan sudah kedaluwarsa. Ajukan lagi.")),
        };
        let mut response = Download::new(file_name(&workspace, "identitas", format), bytes)
            .content_type(content_type(format))
            .into_response();
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));

        Ok(response)
    }
}

pub mod employee_reports {
    use laravel::inertia::{self, Page, props};
    use serde_json::json;

    use crate::domains::employees::delivery::http::responses::{
        EndingContractView, IdentityRequestView, MissingDocumentsView, UnreturnedAssetsView, WaitingDecision,
    };
    use crate::domains::employees::{
        Ports as _, export_identities, ports, purge_former, report_attention, report_turnover,
    };
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::EMPLOYEES_VIEW).await?;
        let update = workspace.can(permission::EMPLOYEES_UPDATE).await?;
        let attention = report_attention::run(&ports(), workspace.scope(), crate::shared::tenancy::today()).await?;
        let export = workspace.can(permission::EMPLOYEES_EXPORT).await?
            && workspace.can(permission::EMPLOYEES_SENSITIVE).await?;
        let turnover = report_turnover::run(
            ports().organization(),
            workspace.scope(),
            crate::shared::tenancy::today(),
        )
        .await?;
        let contracts: Vec<_> = attention
            .contracts
            .into_iter()
            .map(|contract| EndingContractView {
                employee: contract.employee.into(),
                ends: contract.ends,
                days_left: contract.days_left,
                manager: contract.manager,
                decision: contract.decision.map(|change| WaitingDecision {
                    movement: change.terms.movement,
                    approved: !change.is_pending(),
                    effective_date: change.terms.effective_date,
                }),
            })
            .collect();
        let missing: Vec<_> = attention
            .missing_documents
            .into_iter()
            .map(|(employee, missing)| MissingDocumentsView {
                employee: employee.into(),
                missing,
            })
            .collect();
        let unreturned: Vec<_> = attention
            .unreturned
            .into_iter()
            .map(|(employee, assets)| UnreturnedAssetsView {
                employee: employee.into(),
                assets,
            })
            .collect();

        let identity_exports = match export {
            true => {
                let ports = ports();
                let now = laravel::now().timestamp();
                let requests: Vec<_> = export_identities::listed(&ports, &workspace.tenant)
                    .await?
                    .into_iter()
                    .map(|(request, asked, decided)| {
                        let mine = request.requested_by_sub == workspace.user.sub;

                        IdentityRequestView::new(request, asked, decided, mine, now)
                    })
                    .collect();
                let others = export_identities::approvers(&ports, &workspace.tenant, &workspace.user.sub).await?;

                Some(json!({ "requests": requests, "other_approvers": others.len() }))
            }
            false => None,
        };

        // Deciding what is deleted concerns the whole company.
        let retention = if workspace.can_company_wide(permission::EMPLOYEES_SENSITIVE).await? {
            Some(json!({ "years": purge_former::years(workspace.scope()).await? }))
        } else {
            None
        };

        Ok(inertia::render(
            "employee-reports/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                contracts => contracts,
                missing_documents => missing,
                unreturned => unreturned,
                turnover => turnover,
                can => json!({ "export_identities": export, "update": update }),
                identity_exports => identity_exports,
                retention => retention,
            },
        ))
    }
}

pub mod employee_retention {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::employees::delivery::http::requests::RetentionForm;
    use crate::domains::employees::{ports, purge_former};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn update(workspace: Workspace, Valid(form): Valid<RetentionForm>) -> laravel::Result<Redirect> {
        purge_former::keep(&ports(), &workspace.tenant, &workspace.user, form.years).await?;
        inertia::flash("toast", "Retensi data mantan karyawan disimpan.")?;

        Ok(Redirect::to("/employee-reports").status(303))
    }
}

pub mod employee_exports {
    use laravel::http::Download;
    use laravel::prelude::*;

    use crate::domains::employees::delivery::http::requests::ExportOptions;
    use crate::domains::employees::export_employees::{self, Format};
    use crate::domains::employees::{EmployeeFilters, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    const XLSX_TYPE: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
    const CSV_TYPE: &str = "text/csv; charset=utf-8";

    /// Downloads the tenant's employees that the list filters match, as a spreadsheet, CSV or PDF
    /// file.
    pub async fn index(
        workspace: Workspace,
        Query(filters): Query<EmployeeFilters>,
        Query(options): Query<ExportOptions>,
    ) -> laravel::Result<Download> {
        workspace.authorize(permission::EMPLOYEES_EXPORT).await?;

        // A download link has no form to go back to, so these are plain 422s and not redirects.
        let Some(format) = Format::parse(options.format.as_deref()) else {
            return Err(laravel::abort_with(422, "Format ekspor harus xlsx, csv, atau pdf."));
        };
        let Some(columns) = export_employees::columns(options.columns.as_deref()) else {
            return Err(laravel::abort_with(422, "Pilih kolom dari daftar yang boleh diekspor."));
        };
        let purpose = options.purpose.as_deref().unwrap_or_default().trim();
        if !(10..=200).contains(&purpose.chars().count()) {
            return Err(laravel::abort_with(
                422,
                "Tulis keperluan ekspor, 10 sampai 200 karakter.",
            ));
        }
        let request = export_employees::Request {
            filters: &filters,
            format,
            columns: &columns,
            purpose,
        };
        let bytes = export_employees::run(&ports(), &workspace.tenant, &workspace.user, request).await?;

        Ok(Download::new(file_name(&workspace, "karyawan", format), bytes).content_type(content_type(format)))
    }

    pub(super) const fn content_type(format: Format) -> &'static str {
        match format {
            Format::Xlsx => XLSX_TYPE,
            Format::Csv => CSV_TYPE,
            Format::Pdf => "application/pdf",
        }
    }

    /// `karyawan-<tenant>-<date>.<format>`. The tenant is named by its slug, cleaned to letters, digits
    /// and dashes, or by its id when it has no slug fit to use.
    pub(super) fn file_name(workspace: &Workspace, stem: &str, format: Format) -> String {
        let slug: String = workspace
            .tenant
            .slug
            .as_deref()
            .unwrap_or_default()
            .chars()
            .filter(|character| character.is_ascii_alphanumeric() || *character == '-')
            .collect();
        let tenant = if slug.is_empty() {
            workspace.tenant.id.to_string()
        } else {
            slug
        };

        format!(
            "{stem}-{tenant}-{}.{}",
            crate::shared::tenancy::today().strftime("%Y%m%d"),
            format.extension()
        )
    }
}

pub mod employee_import_templates {
    use laravel::http::Download;

    use crate::domains::employees::COLUMNS;
    use crate::shared::auth::access::permission;
    use crate::shared::files::spreadsheet;
    use crate::shared::tenancy::workspace::Workspace;

    /// Downloads an empty CSV file with the columns the import reads, for filling in.
    pub async fn index(workspace: Workspace) -> laravel::Result<Download> {
        workspace.authorize(permission::EMPLOYEES_IMPORT).await?;

        let header = vec![COLUMNS.map(str::to_owned).to_vec()];
        let bytes = spreadsheet::csv_bytes(&header)?;

        Ok(Download::new("template-karyawan.csv", bytes).content_type("text/csv; charset=utf-8"))
    }
}

pub mod employee_identities {
    //! Identity and pay numbers in full, for those granted to see them.

    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;
    use laravel::validation::invalid;
    use serde_json::json;

    use crate::domains::employees::delivery::http::responses::IdentityView;
    use crate::domains::employees::{IdentityForm, PTKP_STATUSES, browse_employees, manage_identity, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    const NIK_TAKEN: &str = "NIK sudah dipakai karyawan lain.";

    pub async fn edit(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Page> {
        workspace.authorize(permission::EMPLOYEES_SENSITIVE).await?;
        let ports = ports();
        let employee = browse_employees::find(&ports, workspace.scope(), id).await?;
        let identity = manage_identity::view(&ports, &workspace.tenant, &workspace.user, &employee).await?;

        Ok(inertia::render(
            "employees/Identity",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                employee => json!({
                    "id": employee.id,
                    "employee_number": employee.employee_number,
                    "full_name": employee.full_name,
                }),
                identity => IdentityView::from(identity),
                ptkp_statuses => PTKP_STATUSES,
            },
        ))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<IdentityForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let employee = browse_employees::find(&ports, workspace.scope(), id).await?;
        let note = super::employees::note(form.reason.clone(), form.effective_date)?;
        let saved = manage_identity::update(
            &ports,
            &workspace.tenant,
            &workspace.user,
            &employee,
            form.identity(),
            note,
        )
        .await?;
        if saved.is_err() {
            invalid!(nik => NIK_TAKEN);
        }
        inertia::flash("toast", "Data identitas disimpan.")?;

        Ok(Redirect::to(format!("/employees/{}", employee.id)).status(303))
    }
}

pub mod employee_imports {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::domains::employees::delivery::http::requests::ImportFile;
    use crate::domains::employees::delivery::http::responses::ImportRunView;
    use crate::domains::employees::import_employees::{self, MAX_ROWS, Outcome, RowError};
    use crate::domains::employees::{COLUMNS, ports, review_history};
    use crate::shared::auth::access::permission;
    use crate::shared::files::spreadsheet;
    use crate::shared::tenancy::workspace::Workspace;

    /// The largest file the import takes, the `max_kilobytes` of `ImportFile::file` in bytes.
    const MAX_BYTES: u64 = 5 * 1024 * 1024;
    /// How many problems the page gets. It lists the first 100 and offers all it gets as a file to
    /// download; any beyond these are only counted.
    const SENT_ERRORS: usize = 10_000;

    pub async fn create(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::EMPLOYEES_IMPORT).await?;

        page(&workspace, &[]).await
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<ImportFile>) -> laravel::Result<Response> {
        let bytes = form.file.bytes().await?;
        let name = form.file.client_name();
        let rows = match spreadsheet::read_rows(&bytes, name) {
            Ok(rows) => rows,
            Err(error) => {
                let unreadable = RowError {
                    row: 0,
                    column: "file".to_owned(),
                    message: error.to_string(),
                };
                keep(&workspace, name, (0, 0), &[unreadable]).await?;
                invalid!(file => error.to_string())
            }
        };

        match import_employees::run(&ports(), &workspace.tenant, &workspace.user, rows).await? {
            Outcome::Imported { created, updated } => {
                keep(&workspace, name, (created as u64, updated as u64), &[]).await?;
                inertia::flash(
                    "toast",
                    format!("{created} karyawan ditambahkan, {updated} diperbarui."),
                )?;

                Ok(Redirect::to("/employees").status(303).into_response())
            }
            Outcome::Rejected(errors) => {
                keep(&workspace, name, (0, 0), &errors).await?;

                Ok((StatusCode::UNPROCESSABLE_ENTITY, page(&workspace, &errors).await?).into_response())
            }
        }
    }

    async fn keep(
        workspace: &Workspace,
        file_name: &str,
        written: (u64, u64),
        errors: &[RowError],
    ) -> laravel::Result<()> {
        let actor = &workspace.user.sub;

        review_history::keep_import(&ports(), &workspace.tenant, actor, file_name, written, errors).await
    }

    /// The import page. The file's problems are `row_errors`: `errors` is Inertia's own, where a
    /// refused upload's message for `file` arrives after the redirect back.
    async fn page(workspace: &Workspace, row_errors: &[RowError]) -> laravel::Result<Page> {
        let (runs, names) = review_history::imports(&ports(), workspace.scope()).await?;
        let runs: Vec<_> = runs.into_iter().map(|run| ImportRunView::new(run, &names)).collect();

        Ok(inertia::render(
            "employee-imports/Create",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                columns => COLUMNS,
                max_rows => MAX_ROWS,
                max_bytes => MAX_BYTES,
                row_errors => row_errors.iter().take(SENT_ERRORS).collect::<Vec<_>>(),
                total_errors => row_errors.len(),
                runs => runs,
            },
        ))
    }
}

pub mod employee_invitations {
    //! Giving many employees a login at once: the ones ticked, or everyone still without one.

    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::session::Session;
    use laravel::validation::invalid;

    use crate::domains::employees::delivery::http::requests::Selection;
    use crate::domains::employees::manage_access::{self, Invitation};
    use crate::domains::employees::{browse_employees, ports};
    use crate::shared::tenancy::workspace::Workspace;

    /// The most one press invites.
    const MOST: usize = 500;

    pub async fn store(
        workspace: Workspace,
        session: Session,
        Valid(selection): Valid<Selection>,
    ) -> laravel::Result<Redirect> {
        let (ports, scope) = (ports(), workspace.scope());
        let employees = if selection.all.unwrap_or_default() {
            manage_access::waiting(&ports, scope, MOST).await?
        } else {
            browse_employees::selected(&ports, scope, selection.employees.unwrap_or_default()).await?
        };
        if employees.is_empty() {
            invalid!(access => "Tidak ada karyawan yang bisa diundang.");
        }
        let token = sso_sas::access_token(&session).await?;
        report(manage_access::invite(&ports, &workspace.tenant, &workspace.user, token, employees).await?)?;

        Ok(Redirect::back().status(303))
    }

    /// Tells the person how it went: what stopped it as an error of `access`, the counts as a toast.
    pub(super) fn report(invitation: Invitation) -> laravel::Result<()> {
        let mut parts = vec![format!("{} undangan dikirim", invitation.invited)];
        if invitation.failed > 0 {
            parts.push(format!("{} gagal", invitation.failed));
        }
        if invitation.skipped > 0 {
            parts.push(format!("{} dilewati", invitation.skipped));
        }
        let counts = format!("{}.", parts.join(", "));
        if let Some(problem) = invitation.problem {
            // Earlier batches may have gone out before this one was stopped.
            if invitation.invited > 0 {
                invalid!(access => format!("{problem} Sebelum itu: {counts}"));
            }
            invalid!(access => problem);
        }
        inertia::flash("toast", counts)?;

        Ok(())
    }
}

pub mod employee_revocations {
    //! Trying again to take away the access of deleted employees, who have no page of their own.

    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::employees::delivery::http::requests::Retry;
    use crate::domains::employees::{manage_access, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(_): Valid<Retry>) -> laravel::Result<Redirect> {
        let ports = ports();
        for (employee, _) in manage_access::unrevoked(&ports, workspace.scope()).await? {
            manage_access::revoke(&ports, &workspace.tenant, &workspace.user, &employee, None).await?;
        }
        inertia::flash("toast", "Pencabutan akses diproses.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod employees {
    use super::movement_only_message;
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::employees::Ports;
    use crate::domains::employees::delivery::http::responses::{
        BranchChoice, EmploymentChoices, OffboardingView, PersonName, StructureNames,
    };
    use crate::domains::organization::manage_reporting;
    use crate::domains::organization::{People, Ports as _, manage_structure};
    use crate::shared::tenancy::TenantScope;
    use laravel::time::civil::Date;
    use laravel::validation::invalid;
    use serde_json::{Value, json};

    use crate::domains::employees::delivery::http::requests::Removal;
    use crate::domains::employees::delivery::http::responses::{
        AccessView, AccountView, AssetView, DocumentView, EmployeeView, Employment, HistoryView, IdentityView,
        InventoryView, ListedEmployee, SignatureView, TemplateView,
    };
    use crate::domains::employees::{
        Conflict, ContractEndProblem, Employee, EmployeeFilters, EmployeeForm, EmploymentType, HistorySource, Note,
        Starting, browse_employees, create_employee, delete_employee, link_account as linking, manage_access,
        manage_identity, ports, update_employee,
    };
    use crate::domains::employees::{
        manage_assets, manage_documents, manage_employment, manage_offboarding, manage_signatures, manage_templates,
    };
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::branch_access;
    use crate::shared::tenancy::workspace::Workspace;

    const PER_PAGE: u64 = 25;
    pub(super) const NUMBER_TAKEN: &str = "Nomor karyawan sudah dipakai.";
    pub(super) const EMAIL_TAKEN: &str = "Email sudah dipakai karyawan lain.";
    pub(super) const NIK_HELD: &str = "NIK karyawan ini sedang dipakai karyawan lain yang masih bekerja.";

    pub async fn index(workspace: Workspace, Query(filters): Query<EmployeeFilters>) -> laravel::Result<Page> {
        workspace.authorize(permission::EMPLOYEES_VIEW).await?;

        let (ports, scope) = (ports(), workspace.scope());
        let page = browse_employees::page(&ports, scope, &filters, PER_PAGE).await?;
        let logins = browse_employees::logins(&ports, scope, page.items()).await?;
        let employees = page
            .map(|employee| ListedEmployee {
                access: AccessView::of(&employee, logins.rows.get(&employee.id)),
                email_problem: logins.problems.get(&employee.id).copied(),
                employee: EmployeeView::from(employee),
            })
            .with_query_string();

        // Only someone who can do something about them is told.
        let unrevoked = if workspace.can(permission::EMPLOYEES_INVITE).await? {
            manage_access::unrevoked(&ports, scope).await?
        } else {
            Vec::new()
        };
        let unrevoked: Vec<Value> = unrevoked
            .into_iter()
            .map(|(_, row)| json!({ "email": row.email, "message": row.message }))
            .collect();

        Ok(inertia::render(
            "employees/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                employees => employees,
                filters => filters,
                unrevoked => unrevoked,
                counts => browse_employees::status_counts(&ports, scope).await?,
                statuses => statuses(),
                can => abilities(&workspace).await?,
            },
        ))
    }

    pub async fn create(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::EMPLOYEES_CREATE).await?;

        form_page(&workspace, None).await
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<EmployeeForm>) -> laravel::Result<Redirect> {
        let starting = starting(&form)?;
        let details = form.details();
        let created = create_employee::run(&ports(), &workspace.tenant, &workspace.user, details, starting).await?;
        let employee = match created {
            Ok(employee) => employee,
            Err(conflict) => return refuse(conflict),
        };
        inertia::flash("toast", "Karyawan ditambahkan.")?;

        Ok(Redirect::to(format!("/employees/{}", employee.id)).status(303))
    }

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Page> {
        workspace.authorize(permission::EMPLOYEES_VIEW).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let employee = browse_employees::find(&ports, scope, id).await?;
        let account = linking::account_of(&ports, &employee).await?;
        // Only someone who can link gets to see who could be linked.
        let candidates = if workspace.can(permission::EMPLOYEES_UPDATE).await? {
            let people = linking::candidates(&ports, scope).await?;
            Some(people.into_iter().map(AccountView::from).collect::<Vec<_>>())
        } else {
            None
        };

        let mut logins = browse_employees::logins(&ports, scope, std::slice::from_ref(&employee)).await?;
        let row = logins.rows.remove(&employee.id);
        let problem = logins.problems.remove(&employee.id);
        let identity = manage_identity::masked(&ports, scope, &employee).await?;
        let employment = manage_employment::history(&ports, scope, &employee).await?;
        let cutoff = manage_reporting::pay_cutoff(ports.organization(), scope).await?;
        let choices = employment_choices(&ports, scope).await?;
        let assets = manage_assets::of_employee(&ports, scope, &employee).await?;
        let documents = manage_documents::of_employee(&ports, scope, &employee).await?;
        let history = browse_employees::history(&ports, scope, &employee).await?;
        // Only someone who hands things over is told what is in stock.
        let available = if workspace.can(permission::EMPLOYEES_UPDATE).await? {
            manage_assets::available(&ports, scope).await?
        } else {
            Vec::new()
        };

        let offboarding = manage_offboarding::of_employee(&ports, scope, &employee)
            .await?
            .map(|lines| lines.into_iter().map(OffboardingView::from).collect::<Vec<_>>());

        // The letters hold what only the holders of the sensitive permission may read.
        let signatures = if workspace.can(permission::EMPLOYEES_SENSITIVE).await? {
            let letters = manage_signatures::of_employee(&ports, scope, &employee).await?;
            let templates = manage_templates::list(&ports, scope).await?;
            Some(json!({
                "requests": letters.into_iter().map(SignatureView::from).collect::<Vec<_>>(),
                "templates": templates.into_iter().map(TemplateView::from).collect::<Vec<_>>(),
            }))
        } else {
            None
        };

        Ok(inertia::render(
            "employees/Show",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                access => AccessView::of(&employee, row.as_ref()),
                email_problem => problem,
                account => account.map(AccountView::from),
                candidates => candidates,
                identity => identity.map(IdentityView::from),
                employment => Employment::new(employment, cutoff),
                employment_choices => choices,
                assets => assets.into_iter().map(AssetView::from).collect::<Vec<_>>(),
                documents => documents.into_iter().map(DocumentView::from).collect::<Vec<_>>(),
                history => history.into_iter().map(HistoryView::from).collect::<Vec<_>>(),
                available_assets => available
                    .into_iter()
                    .map(|item| InventoryView::from((item, None)))
                    .collect::<Vec<_>>(),
                signatures => signatures,
                offboarding => offboarding,
                employee => EmployeeView::from(employee),
                can => abilities(&workspace).await?,
            },
        ))
    }

    async fn employment_choices(ports: &impl Ports, scope: TenantScope) -> laravel::Result<EmploymentChoices> {
        let organization = ports.organization();
        let names = structure_names(ports, scope).await?;
        let branches = manage_structure::branches(organization).await?;
        let mut people = organization.people().all(scope).await?;
        people.retain(|person| branch_access::sees(person.id));

        Ok(EmploymentChoices {
            departments: names.departments,
            positions: names.positions,
            branches: branches
                .into_iter()
                .map(|branch| BranchChoice {
                    id: branch.id,
                    name: format!("{} — {}", branch.company, branch.name),
                })
                .collect(),
            people: people
                .into_iter()
                .filter(|person| !person.has_left)
                .map(PersonName::from)
                .collect(),
        })
    }

    pub async fn edit(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Page> {
        workspace.authorize(permission::EMPLOYEES_UPDATE).await?;
        let employee = browse_employees::find(&ports(), workspace.scope(), id).await?;

        form_page(&workspace, Some(employee)).await
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<EmployeeForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let employee = browse_employees::find(&ports, workspace.scope(), id).await?;
        let id = employee.id;
        let note = note(form.reason.clone(), form.effective_date)?;
        let saved = update_employee::run(
            &ports,
            &workspace.tenant,
            &workspace.user,
            employee,
            form.details(),
            note,
        )
        .await?;
        if let Err(conflict) = saved {
            return refuse(conflict);
        }
        inertia::flash("toast", "Perubahan disimpan.")?;

        Ok(Redirect::to(format!("/employees/{id}")).status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(removal): Valid<Removal>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let employee = browse_employees::find(&ports, workspace.scope(), id).await?;
        let removed =
            delete_employee::run(&ports, &workspace.tenant, &workspace.user, employee, removal.reason).await?;
        if let Err(refusal) = removed {
            invalid!(reason => super::refuse_deletion(refusal));
        }
        inertia::flash("toast", "Karyawan dihapus.")?;

        Ok(Redirect::to("/employees").status(303))
    }

    /// Why a kept record changes, and from which day. It cannot be dated ahead: what takes effect
    /// later is recorded as an employment change.
    pub(super) fn note(reason: Option<String>, effective_date: Option<Date>) -> laravel::Result<Note> {
        let today: Date = crate::shared::tenancy::today();
        let Some(reason) = reason else {
            invalid!(reason => "Tulis alasan perubahan.");
        };
        let effective_date = effective_date.unwrap_or(today);
        if effective_date > today {
            invalid!(effective_date => "Perubahan yang berlaku nanti dicatat di Hubungan kerja.");
        }

        Ok(Note {
            reason,
            effective_date,
            source: HistorySource::Form,
        })
    }

    /// What a new record starts with, checked as an employment change is.
    fn starting(form: &EmployeeForm) -> laravel::Result<Starting> {
        let employment_type = form.employment_type.as_deref().and_then(EmploymentType::parse);
        let starts = form
            .effective_date
            .or(form.hire_date)
            .unwrap_or_else(crate::shared::tenancy::today);
        let employment = match (employment_type, form.contract_end) {
            (None, None) => None,
            (None, Some(_)) => invalid!(employment_type => "Pilih jenis hubungan kerja."),
            (Some(kind), end) => match kind.contract_end_problem(starts, end) {
                None => Some((kind, end)),
                Some(ContractEndProblem::Missing) => invalid!(contract_end => "Isi akhir kontrak untuk jenis ini."),
                Some(ContractEndProblem::NotAllowed) => {
                    invalid!(contract_end => "Karyawan tetap tidak punya akhir kontrak.")
                }
                Some(ContractEndProblem::BeforeItStarts) => {
                    invalid!(contract_end => "Akhir kontrak tidak boleh sebelum tanggal berlaku.")
                }
            },
        };

        Ok(Starting {
            reason: form.reason.clone(),
            effective_date: form.effective_date,
            employment,
        })
    }

    /// Says on the form which value another employee holds.
    fn refuse(conflict: Conflict) -> laravel::Result<Redirect> {
        match conflict {
            Conflict::Number => invalid!(employee_number => NUMBER_TAKEN),
            Conflict::Email => invalid!(email => EMAIL_TAKEN),
            Conflict::Nik => invalid!(status => NIK_HELD),
            Conflict::MovementOnly(field) => invalid!(field.to_owned() => movement_only_message(field)),
        }
    }

    /// The names the organization keeps; both empty when it keeps none and the fields are typed.
    async fn structure_names(ports: &impl Ports, scope: TenantScope) -> laravel::Result<StructureNames> {
        let organization = ports.organization();
        let departments = manage_structure::departments(organization, scope).await?;
        let positions = manage_structure::positions(organization, scope).await?;

        Ok(StructureNames {
            departments: departments.into_iter().map(|one| one.name).collect(),
            positions: positions.into_iter().map(|one| one.title).collect(),
        })
    }

    async fn form_page(workspace: &Workspace, employee: Option<Employee>) -> laravel::Result<Page> {
        let structure = structure_names(&ports(), workspace.scope()).await?;

        Ok(inertia::render(
            "employees/Form",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                structure => structure,
                employee => employee.map(EmployeeView::from),
                statuses => statuses(),
                genders => json!([
                    { "value": "male", "label": "Laki-laki" },
                    { "value": "female", "label": "Perempuan" },
                ]),
            },
        ))
    }

    fn statuses() -> Value {
        json!([
            { "value": "active", "label": "Aktif" },
            { "value": "inactive", "label": "Tidak aktif" },
            { "value": "terminated", "label": "Berhenti" },
            { "value": "resigned", "label": "Mengundurkan diri" },
        ])
    }

    /// What the person may do with employees, for pages to show only the buttons that work. The server
    /// checks again on every request.
    async fn abilities(workspace: &Workspace) -> laravel::Result<Value> {
        Ok(json!({
            "create": workspace.can(permission::EMPLOYEES_CREATE).await?,
            "update": workspace.can(permission::EMPLOYEES_UPDATE).await?,
            "delete": workspace.can(permission::EMPLOYEES_DELETE).await?,
            "invite": workspace.can(permission::EMPLOYEES_INVITE).await?,
            "sensitive": workspace.can(permission::EMPLOYEES_SENSITIVE).await?,
        }))
    }
}

pub mod people {
    //! Who may do what in the tenant.

    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;
    use laravel::validation::invalid;
    use serde_json::json;

    use crate::domains::employees::delivery::http::requests::{AccessForm, Paging};
    use crate::domains::employees::delivery::http::responses::{BranchChoice, PersonView};
    use crate::domains::employees::{
        Member, PermissionRefusal, Ports as _, browse_employees, manage_permissions, ports,
    };
    use crate::domains::organization::manage_structure;
    use crate::shared::auth::access::{permission, role};
    use crate::shared::tenancy::branch_access;
    use crate::shared::tenancy::workspace::Workspace;

    const PER_PAGE: u64 = 50;
    const UNKNOWN_ROLE: &str = "Peran yang dipilih tidak dikenal.";
    const UNKNOWN_PERMISSION: &str = "Izin yang dipilih tidak dikenal.";
    const MANAGE_ONLY_BY_ADMINS: &str = "Hanya admin platform yang boleh mengubah izin kelola izin.";

    pub async fn index(workspace: Workspace, Query(paging): Query<Paging>) -> laravel::Result<Page> {
        workspace.authorize(permission::PERMISSIONS_MANAGE).await?;

        let ports = ports();
        let people = manage_permissions::page(&ports, &workspace.tenant, paging.page.map(u64::from), PER_PAGE).await?;
        let ids: Vec<u64> = people.items().iter().map(|member| member.account.id).collect();
        let mut employees = browse_employees::of_accounts(&ports, workspace.scope(), ids).await?;
        let people = people
            .map(|member| {
                let employee = employees.remove(&member.account.id);
                PersonView::new(member, employee, workspace.user.id)
            })
            .with_query_string();

        Ok(inertia::render(
            "people/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                people => people,
                roles => role::ALL,
                permissions => permission::ALL,
            },
        ))
    }

    pub async fn edit(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Page> {
        workspace.authorize(permission::PERMISSIONS_MANAGE).await?;
        let person = find(&workspace, id).await?;
        refuse_own_unless_admin(&workspace, &person)?;
        let account = person.account;
        let ports = ports();
        let branches = manage_structure::branches(ports.organization()).await?;
        let limited_to = branch_access::of(workspace.scope(), account.id).await?;

        Ok(inertia::render(
            "people/Edit",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                person => json!({ "id": account.id, "name": account.name, "email": account.email }),
                roles => person.roles,
                permissions => person.permissions,
                available_roles => role::ALL,
                available_permissions => permission::ALL,
                branches => branches
                    .into_iter()
                    .map(|branch| BranchChoice {
                        id: branch.id,
                        name: format!("{} — {}", branch.company, branch.name),
                    })
                    .collect::<Vec<_>>(),
                limited_to => limited_to,
            },
        ))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<AccessForm>,
    ) -> laravel::Result<Redirect> {
        let person = find(&workspace, id).await?;
        refuse_own_unless_admin(&workspace, &person)?;

        let (roles, permissions) = form.chosen();
        if roles.iter().any(|name| !role::ALL.contains(&name.as_str())) {
            invalid!(roles => UNKNOWN_ROLE);
        }
        if permissions.iter().any(|name| !permission::ALL.contains(&name.as_str())) {
            invalid!(permissions => UNKNOWN_PERMISSION);
        }

        let changed = manage_permissions::update(
            &ports(),
            &workspace.tenant,
            &workspace.user,
            workspace.is_admin,
            person.account.id,
            roles,
            permissions,
        )
        .await?;
        let toast = match changed {
            Ok(true) => "Akses diperbarui.",
            Ok(false) => "Tidak ada perubahan akses.",
            Err(PermissionRefusal::ManageOnlyByAdmins) => invalid!(permissions => MANAGE_ONLY_BY_ADMINS),
        };
        inertia::flash("toast", toast)?;

        Ok(Redirect::to("/people").status(303))
    }

    pub mod branches {
        use laravel::inertia;
        use laravel::prelude::*;
        use laravel::validation::invalid;

        use crate::domains::employees::delivery::http::requests::BranchLimitForm;
        use crate::domains::employees::{Ports as _, manage_permissions, ports};
        use crate::domains::organization::manage_structure;
        use crate::shared::tenancy::workspace::Workspace;

        pub async fn update(
            workspace: Workspace,
            Params(id): Params<u64>,
            Valid(form): Valid<BranchLimitForm>,
        ) -> laravel::Result<Redirect> {
            let person = super::find(&workspace, id).await?;
            super::refuse_own_unless_admin(&workspace, &person)?;
            let ports = ports();
            let chosen = form.branch_ids.unwrap_or_default();
            let known = manage_structure::branches(ports.organization()).await?;
            if chosen.iter().any(|id| known.iter().all(|branch| branch.id != *id)) {
                invalid!(branch_ids => "Cabang yang dipilih tidak dikenal.");
            }
            let changed = manage_permissions::limit_branches(
                &ports,
                &workspace.tenant,
                &workspace.user,
                person.account.id,
                chosen,
            )
            .await?;
            let toast = if changed {
                "Batas cabang diperbarui."
            } else {
                "Tidak ada perubahan batas cabang."
            };
            inertia::flash("toast", toast)?;

            Ok(Redirect::back().status(303))
        }
    }

    /// The person of the active tenant, or `404`. Someone of another tenant, who left it or was
    /// deleted is answered like someone who never existed.
    async fn find(workspace: &Workspace, id: u64) -> laravel::Result<Member> {
        manage_permissions::find(&ports(), &workspace.tenant, id)
            .await?
            .or_abort(404)
    }

    /// Stops with `403` when someone who manages permissions without being a platform administrator
    /// opens their own access: they could widen it. An administrator may, or a tenant whose only
    /// administrator holds no role yet could never be set up.
    fn refuse_own_unless_admin(workspace: &Workspace, person: &Member) -> laravel::Result<()> {
        laravel::abort_unless(workspace.is_admin || person.account.id != workspace.user.id, 403)
    }
}

pub mod profiles {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::employees::delivery::http::requests::ProfileForm;
    use crate::domains::employees::delivery::http::responses::{
        AssetView, DocumentView, IdentityView, OwnChangeView, ProfileView, SignatureView,
    };
    use crate::domains::employees::{
        SignatureState, browse_employees, change_profile, manage_assets, manage_documents, manage_identity,
        manage_signatures, ports, update_employee,
    };
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        // It is the only record a person ever reaches here: the person comes from the session and the
        // tenant from the workspace, never from a request.
        let (ports, scope) = (ports(), workspace.scope());
        let own = browse_employees::of_account(&ports, scope, workspace.user.id).await?;
        let (assets, documents) = match &own {
            Some(employee) => (
                manage_assets::of_employee(&ports, scope, employee).await?,
                manage_documents::of_employee(&ports, scope, employee).await?,
            ),
            None => (Vec::new(), Vec::new()),
        };

        let letters = match &own {
            Some(employee) => manage_signatures::of_employee(&ports, scope, employee).await?,
            None => Vec::new(),
        };
        let letters: Vec<_> = letters
            .into_iter()
            .filter(|letter| letter.state != SignatureState::Draft)
            .map(SignatureView::from)
            .collect();

        let (identity, changes) = match &own {
            Some(employee) => (
                manage_identity::masked(&ports, scope, employee).await?,
                change_profile::mine(&ports, scope, employee).await?,
            ),
            None => (None, Vec::new()),
        };

        Ok(inertia::render(
            "profiles/Show",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                employee => own.map(ProfileView::from),
                documents => documents.into_iter().map(DocumentView::from).collect::<Vec<_>>(),
                assets => assets.into_iter().map(AssetView::from).collect::<Vec<_>>(),
                can_update => workspace.can(permission::SELF_UPDATE).await?,
                signatures => letters,
                identity => identity.map(IdentityView::from),
                changes => changes.into_iter().map(OwnChangeView::from).collect::<Vec<_>>(),
            },
        ))
    }

    pub async fn update(workspace: Workspace, Valid(form): Valid<ProfileForm>) -> laravel::Result<Redirect> {
        let ports = ports();
        let own = browse_employees::of_account(&ports, workspace.scope(), workspace.user.id)
            .await?
            .or_abort(404)?;
        update_employee::contact(
            &ports,
            &workspace.tenant,
            &workspace.user,
            own,
            form.phone,
            form.address,
        )
        .await?;
        inertia::flash("toast", "Profil diperbarui.")?;

        Ok(Redirect::to("/profile").status(303))
    }
}

pub mod employee_access_logs {
    //! Who saw, took or removed confidential data.

    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::employees::delivery::http::requests::Paging;
    use crate::domains::employees::delivery::http::responses::AccessLogView;
    use crate::domains::employees::{ports, review_history};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    const PER_PAGE: u64 = 25;

    pub async fn index(workspace: Workspace, Query(paging): Query<Paging>) -> laravel::Result<Page> {
        workspace
            .authorize_company_wide(permission::EMPLOYEES_SENSITIVE)
            .await?;
        let page = paging.page.map(u64::from);
        let (entries, names) = review_history::access_log(&ports(), workspace.scope(), PER_PAGE, page).await?;
        let entries = entries.map(|entry| AccessLogView::new(&entry, &names));

        Ok(inertia::render(
            "employee-access-logs/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                entries => entries,
            },
        ))
    }
}

pub mod employee_reconciliations {
    //! Where the records disagree, among themselves and with Finance's or a branch's list.

    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;
    use laravel::validation::invalid;
    use serde_json::json;

    use crate::domains::employees::delivery::http::requests::{ComparisonFile, IssueChange};
    use crate::domains::employees::delivery::http::responses::{
        DuplicateView, IssueView, StaleDocumentView, UnsignedView,
    };
    use crate::domains::employees::ports;
    use crate::domains::employees::reconcile::{self, Assignment};
    use crate::shared::auth::access::permission;
    use crate::shared::files::spreadsheet::{self, MAX_ROWS};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize_company_wide(permission::EMPLOYEES_VIEW).await?;
        let (ports, scope, today) = (ports(), workspace.scope(), crate::shared::tenancy::today());
        let checks = reconcile::checks(&ports, scope, today).await?;
        let duplicates: Vec<_> = checks
            .duplicates
            .into_iter()
            .map(|(field, employees)| DuplicateView {
                field,
                employees: employees.into_iter().map(Into::into).collect(),
            })
            .collect();
        let unlinked: Vec<_> = checks
            .unlinked
            .into_iter()
            .map(crate::domains::employees::delivery::http::responses::ReportedEmployee::from)
            .collect();
        let stale: Vec<_> = checks
            .stale_documents
            .into_iter()
            .map(|(employee, document)| StaleDocumentView {
                employee: employee.into(),
                kind: document.details.kind,
                name: document.details.name,
                expired_on: document.details.expires_on,
            })
            .collect();
        let unsigned: Vec<_> = checks
            .unsigned
            .into_iter()
            .map(|(employee, request)| UnsignedView {
                employee: employee.into(),
                title: request.title,
                state: request.state.as_str(),
                reason: request.decline_reason,
                sent_at: request.hr_signed_at,
            })
            .collect();
        let issues: Vec<_> = reconcile::issues(&ports, scope)
            .await?
            .into_iter()
            .map(|(issue, owner)| IssueView::new(issue, owner, today))
            .collect();
        let update = workspace.can(permission::EMPLOYEES_UPDATE).await?;
        let owners: Vec<_> = match update {
            true => reconcile::owners(&ports, &workspace.tenant)
                .await?
                .into_iter()
                .map(|account| json!({ "sub": account.sub, "name": account.name }))
                .collect(),
            false => Vec::new(),
        };

        Ok(inertia::render(
            "employee-reconciliations/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                checks => json!({
                    "duplicates": duplicates,
                    "unlinked": unlinked,
                    "stale_documents": stale,
                    "unsigned": unsigned,
                }),
                issues => issues,
                owners => owners,
                can => json!({ "update": update }),
            },
        ))
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<ComparisonFile>) -> laravel::Result<Redirect> {
        let bytes = form.file.bytes().await?;
        let rows = match spreadsheet::read_rows(&bytes, form.file.client_name()) {
            Ok(rows) => rows,
            Err(error) => invalid!(file => error.to_string()),
        };
        if rows.len() > MAX_ROWS + 1 {
            invalid!(file => format!("Satu file berisi paling banyak {MAX_ROWS} baris data."));
        }
        let rows = match reconcile::source_rows(rows) {
            Ok(rows) => rows,
            Err(problem) => invalid!(file => problem),
        };
        let found = reconcile::upload(&ports(), &workspace.tenant, &workspace.user, form.source(), rows).await?;
        inertia::flash("toast", format!("Perbandingan selesai: {found} selisih."))?;

        Ok(Redirect::to("/employee-reconciliations").status(303))
    }

    pub async fn update(
        workspace: Workspace,
        Params(issue): Params<u64>,
        Valid(change): Valid<IssueChange>,
    ) -> laravel::Result<Redirect> {
        let (ports, tenant, actor) = (ports(), &workspace.tenant, &workspace.user);
        if let Some(resolution) = &change.resolution {
            let done = reconcile::resolve(&ports, tenant, actor, issue, resolution).await?;
            laravel::abort_unless(done, 404)?;
            inertia::flash("toast", "Selisih ditandai selesai.")?;
        } else {
            match reconcile::assign(&ports, tenant, actor, issue, change.owner.as_deref()).await? {
                Assignment::Done => inertia::flash("toast", "Penanggung jawab disimpan.")?,
                Assignment::NotOpen => laravel::abort_unless(false, 404)?,
                Assignment::NotEligible => invalid!(owner => "Pilih orang yang boleh mengubah data karyawan."),
            }
        }

        Ok(Redirect::back().status(303))
    }
}

pub mod api_employees {
    //! The employee records, for other systems.

    use super::movement_only_message;
    use laravel::prelude::*;
    use serde_json::{Value, json};

    use super::employees::{EMAIL_TAKEN, NIK_HELD, NUMBER_TAKEN};
    use crate::domains::employees::delivery::http::requests::{
        ApiEmployeeQuery, Current, Fields, api_status, employee_form, idempotency_key, removal_reason, wrong,
    };
    use crate::domains::employees::delivery::http::responses::ApiEmployeeView;
    use crate::domains::employees::{
        Conflict, Employed, Employee, EmployeeFilters, EmploymentTerms, HistorySource, Movement, Note, Ports, Starting,
        browse_employees, create_employee, delete_employee, link_account as linking, manage_employment, ports,
        update_employee,
    };
    use crate::shared::auth::access::permission;
    use crate::shared::errors::with_fields;
    use crate::shared::events::correlation_id;
    use crate::shared::events::idempotency::{self, Answer};
    use crate::shared::tenancy::workspace::Workspace;

    const PER_PAGE: u64 = 25;
    const MOST_PER_PAGE: u64 = 100;

    pub async fn index(workspace: Workspace, Query(query): Query<ApiEmployeeQuery>) -> laravel::Result<Response> {
        workspace.authorize(permission::EMPLOYEES_VIEW).await?;

        let mut fields = Fields::new();
        let mut number = |name: &str, given: &Option<String>, default: u64, most: u64| match given.as_deref() {
            None => default,
            Some(text) => match text.parse() {
                Ok(number) if (1..=most).contains(&number) => number,
                _ => {
                    wrong(&mut fields, name, &format!("Isi dengan angka 1 sampai {most}."));
                    default
                }
            },
        };
        let per_page = number("per_page", &query.per_page, PER_PAGE, MOST_PER_PAGE);
        let page = number("page", &query.page, 1, u64::from(u32::MAX));
        let status = query.status.as_deref().and_then(api_status);
        if query.status.is_some() && status.is_none() {
            wrong(
                &mut fields,
                "status",
                "Status harus ACTIVE, INACTIVE, RESIGNED, atau TERMINATED.",
            );
        }
        // Ignored, it would answer with more than the caller meant to read.
        if query.branch_id.is_some() {
            wrong(&mut fields, "branch_id", "Cabang belum didukung.");
        }
        if !fields.is_empty() {
            return Ok(invalid(fields));
        }

        let (ports, scope) = (ports(), workspace.scope());
        let filters = EmployeeFilters {
            q: query.search,
            status,
            department: None,
            page: u32::try_from(page).ok(),
        };
        let found = browse_employees::page(&ports, scope, &filters, per_page).await?;
        let employed = browse_employees::employed(&ports, scope).await?;
        let total = found.total();
        let mut data = Vec::new();
        for employee in found.items() {
            data.push(view(&ports, employee.clone(), employed.get(&employee.id).copied()).await?);
        }

        Ok(answer(
            200,
            json!({
                "data": data,
                "meta": { "page": page, "per_page": per_page, "total": total },
                "correlation_id": correlation_id(),
            }),
        ))
    }

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Response> {
        workspace.authorize(permission::EMPLOYEES_VIEW).await?;

        Ok(answer(200, one(&ports(), &workspace, id).await?))
    }

    pub async fn store(workspace: Workspace, Params(()): Params<()>, request: Request) -> laravel::Result<Response> {
        workspace.authorize(permission::EMPLOYEES_CREATE).await?;
        let Some(key) = idempotency_key(request.headers()) else {
            return Ok(no_key());
        };
        let content: &[u8] = request.content().map(AsRef::as_ref).unwrap_or_default();
        let fingerprint = idempotency::fingerprint("POST /employees", content);
        let sent: Fields = request.json()?;

        idempotency::once(&workspace.tenant, &workspace.user.sub, &key, fingerprint, async || {
            let (form, asked) = match employee_form(&sent, None).await? {
                Ok(read) => read,
                Err(fields) => return Ok(refusal(fields)),
            };
            let ports = ports();
            let starting = Starting {
                reason: form.reason.clone(),
                effective_date: form.effective_date,
                employment: asked,
            };
            let created =
                create_employee::run(&ports, &workspace.tenant, &workspace.user, form.details(), starting).await?;
            let employee = match created {
                Ok(employee) => employee,
                Err(conflict) => return Err(taken(conflict)),
            };

            Ok(Answer {
                status: 201,
                body: one(&ports, &workspace, employee.id).await?,
            })
        })
        .await
    }

    pub async fn update(workspace: Workspace, Params(id): Params<u64>, request: Request) -> laravel::Result<Response> {
        workspace.authorize(permission::EMPLOYEES_UPDATE).await?;
        let Some(key) = idempotency_key(request.headers()) else {
            return Ok(no_key());
        };
        let content: &[u8] = request.content().map(AsRef::as_ref).unwrap_or_default();
        let fingerprint = idempotency::fingerprint(&format!("PATCH /employees/{id}"), content);
        let sent: Fields = request.json()?;

        idempotency::once(&workspace.tenant, &workspace.user.sub, &key, fingerprint, async || {
            let (ports, scope) = (ports(), workspace.scope());
            let employee = browse_employees::find(&ports, scope, id).await?;
            let current = Current {
                employed: browse_employees::employed(&ports, scope).await?.remove(&id),
                employee,
            };
            let (form, asked) = match employee_form(&sent, Some(&current)).await? {
                Ok(read) => read,
                Err(fields) => return Ok(refusal(fields)),
            };
            let note = Note {
                reason: form.reason.clone().unwrap_or_default(),
                effective_date: form.effective_date.unwrap_or_else(crate::shared::tenancy::today),
                source: HistorySource::Form,
            };
            let (reason, effective_date) = (note.reason.clone(), note.effective_date);
            let saved = update_employee::run(
                &ports,
                &workspace.tenant,
                &workspace.user,
                current.employee,
                form.details(),
                note,
            )
            .await?;
            match saved {
                Ok(()) => {}
                Err(Conflict::MovementOnly(field)) => {
                    let mut fields = Fields::new();
                    wrong(&mut fields, field, movement_only_message(field));
                    return Ok(refusal(fields));
                }
                Err(conflict) => return Err(taken(conflict)),
            }
            if let Some((employment_type, contract_end)) = asked {
                let employee = browse_employees::find(&ports, scope, id).await?;
                let terms = EmploymentTerms {
                    movement: Movement::Correction,
                    employment_type,
                    position: None,
                    department: None,
                    branch_id: None,
                    branch: None,
                    manager_id: None,
                    contract_end,
                    effective_date,
                    reason,
                    affects_salary: false,
                    document_id: None,
                };
                let asked =
                    manage_employment::report(&ports, &workspace.tenant, &workspace.user, &employee, terms).await?;
                // Terms naming no department, branch or manager have nothing to be refused for.
                laravel::abort_unless(asked.is_ok(), 422)?;
            }

            Ok(Answer {
                status: 200,
                body: one(&ports, &workspace, id).await?,
            })
        })
        .await
    }

    pub async fn destroy(workspace: Workspace, Params(id): Params<u64>, request: Request) -> laravel::Result<Response> {
        workspace.authorize(permission::EMPLOYEES_DELETE).await?;
        let Some(key) = idempotency_key(request.headers()) else {
            return Ok(no_key());
        };
        let content: &[u8] = request.content().map(AsRef::as_ref).unwrap_or_default();
        let fingerprint = idempotency::fingerprint(&format!("DELETE /employees/{id}"), content);
        let sent: Fields = request.json()?;

        idempotency::once(&workspace.tenant, &workspace.user.sub, &key, fingerprint, async || {
            let reason = match removal_reason(&sent) {
                Ok(reason) => reason,
                Err(fields) => return Ok(refusal(fields)),
            };
            let ports = ports();
            let employee = browse_employees::find(&ports, workspace.scope(), id).await?;
            if let Err(why) = delete_employee::run(&ports, &workspace.tenant, &workspace.user, employee, reason).await?
            {
                let mut fields = Fields::new();
                wrong(&mut fields, "reason", super::refuse_deletion(why));

                return Ok(refusal(fields));
            }

            Ok(queued())
        })
        .await
    }

    async fn view(
        ports: &impl Ports,
        employee: Employee,
        employed: Option<Employed>,
    ) -> laravel::Result<ApiEmployeeView> {
        let sub = linking::account_of(ports, &employee).await?.map(|account| account.sub);

        Ok(ApiEmployeeView::new(employee, employed, sub))
    }

    /// One employee as the answer to a read or a write of them.
    async fn one(ports: &impl Ports, workspace: &Workspace, id: u64) -> laravel::Result<Value> {
        let employee = browse_employees::find(ports, workspace.scope(), id).await?;
        let employed = browse_employees::employed(ports, workspace.scope()).await?.remove(&id);
        let data = view(ports, employee, employed).await?;

        Ok(json!({ "data": data, "correlation_id": correlation_id() }))
    }

    fn taken(conflict: Conflict) -> laravel::Error {
        let message = match conflict {
            Conflict::Number => NUMBER_TAKEN,
            Conflict::Email => EMAIL_TAKEN,
            Conflict::Nik => NIK_HELD,
            Conflict::MovementOnly(field) => movement_only_message(field),
        };

        laravel::abort_with(409, message)
    }

    pub(super) fn answer(status: u16, body: Value) -> Response {
        Json(body)
            .into_response()
            .with_status(status)
            .with_header("cache-control", "no-store")
    }

    const INVALID: &str = "Periksa isian yang dikirim.";

    pub(super) fn invalid(fields: Fields) -> Response {
        with_fields(422, "validation_failed", INVALID, &Value::Object(fields))
    }

    /// The same refusal as the answer of a write, which leaves its key free.
    pub(super) fn refusal(fields: Fields) -> Answer {
        Answer {
            status: 422,
            body: json!({
                "error": { "code": "validation_failed", "message": INVALID, "fields": fields },
                "correlation_id": correlation_id(),
            }),
        }
    }

    pub(super) fn queued() -> Answer {
        Answer {
            status: 202,
            body: json!({ "data": { "status": "queued" }, "correlation_id": correlation_id() }),
        }
    }

    pub(super) use crate::shared::events::idempotency::no_key;
}

pub mod api_employee_imports {
    //! Importing a file of employees, or only checking it, for other systems.

    use laravel::axum::http::HeaderMap;
    use laravel::prelude::*;
    use serde_json::json;

    use super::api_employees::{no_key, refusal};
    use crate::domains::employees::delivery::http::requests::{ApiImport, Fields, idempotency_key, wrong};
    use crate::domains::employees::import_employees::{self, Outcome, RowError};
    use crate::domains::employees::{ports, review_history};
    use crate::shared::events::correlation_id;
    use crate::shared::events::idempotency::{self, Answer};
    use crate::shared::files::spreadsheet;
    use crate::shared::tenancy::workspace::Workspace;

    /// The most problems one answer lists.
    const SENT_ERRORS: usize = 100;

    pub async fn store(
        workspace: Workspace,
        headers: HeaderMap,
        Valid(form): Valid<ApiImport>,
    ) -> laravel::Result<Response> {
        let Some(key) = idempotency_key(&headers) else {
            return Ok(no_key());
        };
        let dry_run = form.dry_run.unwrap_or_default();
        let bytes = form.file.bytes().await?;
        let name = form.file.client_name().to_owned();
        let fingerprint =
            idempotency::fingerprint(&format!("POST /employees/imports dry_run={dry_run}"), bytes.as_ref());

        idempotency::once(&workspace.tenant, &workspace.user.sub, &key, fingerprint, async || {
            let ports = ports();
            let outcome = match spreadsheet::read_rows(&bytes, &name) {
                Ok(rows) if dry_run => import_employees::check(&ports, &workspace.tenant, rows).await?,
                Ok(rows) => import_employees::run(&ports, &workspace.tenant, &workspace.user, rows).await?,
                Err(error) => Outcome::Rejected(vec![RowError {
                    row: 0,
                    column: "file".to_owned(),
                    message: error.to_string(),
                }]),
            };
            let (written, errors) = match &outcome {
                Outcome::Imported { created, updated } => ((*created as u64, *updated as u64), &[][..]),
                Outcome::Rejected(errors) => ((0, 0), errors.as_slice()),
            };
            // A check is not an import, and is not kept in their history.
            if !dry_run {
                let actor = &workspace.user.sub;
                review_history::keep_import(&ports, &workspace.tenant, actor, &name, written, errors).await?;
            }

            Ok(match &outcome {
                Outcome::Imported { created, updated } => Answer {
                    status: 200,
                    body: json!({
                        "data": { "created": created, "updated": updated, "dry_run": dry_run },
                        "correlation_id": correlation_id(),
                    }),
                },
                Outcome::Rejected(errors) => {
                    let mut fields = Fields::new();
                    wrong(&mut fields, "file", "File ditolak; tidak ada yang disimpan.");
                    let rows: Vec<_> = errors
                        .iter()
                        .take(SENT_ERRORS)
                        .map(|error| json!({ "row": error.row, "column": error.column, "message": error.message }))
                        .collect();
                    fields.insert("rows".to_owned(), json!(rows));

                    refusal(fields)
                }
            })
        })
        .await
    }
}

pub mod api_employee_exports {
    //! A file of employees for another system. The file is never kept, so a call sent again makes it
    //! again, and is recorded again.

    use laravel::prelude::*;
    use serde_json::Value;

    use super::api_employees::{invalid, no_key};
    use super::employee_exports::{content_type, file_name};
    use crate::domains::employees::delivery::http::requests::{Fields, api_status, idempotency_key, text, wrong};
    use crate::domains::employees::export_employees::{self, Format};
    use crate::domains::employees::{EmployeeFilters, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Params(()): Params<()>, request: Request) -> laravel::Result<Response> {
        workspace.authorize(permission::EMPLOYEES_EXPORT).await?;
        if idempotency_key(request.headers()).is_none() {
            return Ok(no_key());
        }
        let sent: Fields = request.json()?;

        let mut fields = Fields::new();
        let format =
            text(&sent, "format", &mut fields).and_then(|format| Format::parse(Some(&format.to_ascii_lowercase())));
        if format.is_none() {
            wrong(&mut fields, "format", "Isi dengan CSV, XLSX, atau PDF.");
        }
        let names: Option<Vec<&str>> = sent.get("fields").map(|names| {
            names
                .as_array()
                .map(|names| names.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default()
        });
        let columns = export_employees::columns(names.map(|names| names.join(",")).as_deref());
        if columns.is_none() {
            wrong(
                &mut fields,
                "fields",
                "Pakai nama kolom export. NIK, NPWP, dan rekening hanya lewat persetujuan di HRMS.",
            );
        }
        let purpose = text(&sent, "purpose", &mut fields).unwrap_or_default();
        if !(10..=200).contains(&purpose.chars().count()) {
            wrong(
                &mut fields,
                "purpose",
                "Tulis keperluan ekspor, 10 sampai 200 karakter.",
            );
        }
        let narrowed = sent
            .get("filters")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let asked_status = text(&narrowed, "status", &mut fields);
        let status = asked_status.and_then(api_status);
        if asked_status.is_some() && status.is_none() {
            wrong(
                &mut fields,
                "status",
                "Status harus ACTIVE, INACTIVE, RESIGNED, atau TERMINATED.",
            );
        }
        let filters = EmployeeFilters {
            q: text(&narrowed, "search", &mut fields).map(str::to_owned),
            status,
            department: text(&narrowed, "department", &mut fields).map(str::to_owned),
            page: None,
        };
        let (Some(format), Some(columns)) = (format, columns) else {
            return Ok(invalid(fields));
        };
        if !fields.is_empty() {
            return Ok(invalid(fields));
        }

        let request = export_employees::Request {
            filters: &filters,
            format,
            columns: &columns,
            purpose,
        };
        let bytes = export_employees::run(&ports(), &workspace.tenant, &workspace.user, request).await?;

        Ok(Response::new(bytes)
            .with_header("content-type", content_type(format))
            .with_header(
                "content-disposition",
                format!("attachment; filename=\"{}\"", file_name(&workspace, "karyawan", format)),
            )
            .with_header("cache-control", "no-store"))
    }
}

pub mod api_employee_app_access {
    //! Inviting one employee to the application, for other systems. The caller's own token stands for
    //! the person who asks the platform.

    use laravel::prelude::*;
    use serde_json::json;

    use super::api_employees::no_key;
    use crate::domains::employees::delivery::http::requests::idempotency_key;
    use crate::domains::employees::{access_state, browse_employees, manage_access, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::events::correlation_id;
    use crate::shared::events::idempotency::{self, Answer};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Params(id): Params<u64>, request: Request) -> laravel::Result<Response> {
        workspace.authorize(permission::EMPLOYEES_INVITE).await?;
        let Some(key) = idempotency_key(request.headers()) else {
            return Ok(no_key());
        };
        let token = request.bearer_token().map(str::to_owned);
        let fingerprint = idempotency::fingerprint(&format!("POST /employees/{id}/app-access"), b"");

        idempotency::once(&workspace.tenant, &workspace.user.sub, &key, fingerprint, async || {
            let (ports, scope) = (ports(), workspace.scope());
            let employee = browse_employees::find(&ports, scope, id).await?;
            let invitation =
                manage_access::invite(&ports, &workspace.tenant, &workspace.user, token, vec![employee]).await?;
            if let Some(problem) = invitation.problem {
                return Err(laravel::abort_with(422, problem));
            }
            if invitation.skipped > 0 {
                return Err(laravel::abort_with(
                    422,
                    "Karyawan ini tidak bisa diundang: periksa email dan statusnya.",
                ));
            }
            let employee = browse_employees::find(&ports, scope, id).await?;
            let rows = manage_access::rows(&ports, scope, vec![id]).await?;
            let state = match access_state(&employee, rows.get(&id)) {
                "active" => "ACTIVE",
                "failed" => "FAILED",
                "revoking" => "REVOKE_QUEUED",
                "revoke_failed" => "REVOKE_FAILED",
                "revoked" => "REVOKED",
                _ => "INVITED",
            };

            Ok(Answer {
                status: 202,
                body: json!({
                    "data": { "employee_id": id, "state": state },
                    "correlation_id": correlation_id(),
                }),
            })
        })
        .await
    }
}

pub mod api_employee_app_access_revocations {
    //! Taking the application away from one employee, for other systems.

    use laravel::prelude::*;

    use super::api_employees::{no_key, queued};
    use crate::domains::employees::delivery::http::requests::idempotency_key;
    use crate::domains::employees::{browse_employees, link_account as linking, manage_access, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::events::idempotency;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Params(id): Params<u64>, request: Request) -> laravel::Result<Response> {
        workspace.authorize(permission::EMPLOYEES_INVITE).await?;
        let Some(key) = idempotency_key(request.headers()) else {
            return Ok(no_key());
        };
        let fingerprint = idempotency::fingerprint(&format!("POST /employees/{id}/app-access/revoke"), b"");

        idempotency::once(&workspace.tenant, &workspace.user.sub, &key, fingerprint, async || {
            let (ports, scope) = (ports(), workspace.scope());
            let employee = browse_employees::find(&ports, scope, id).await?;
            let sub = linking::account_of(&ports, &employee).await?.map(|account| account.sub);
            if sub.is_none() && employee.email.is_none() {
                return Err(laravel::abort_with(422, "Karyawan ini tidak punya email maupun akun."));
            }
            let free = manage_access::not_held_by_others(
                &ports,
                scope,
                employee.id,
                sub.as_deref(),
                employee.email.as_deref(),
            )
            .await?;
            if free == (None, None) {
                return Err(laravel::abort_with(
                    422,
                    "Akses ini dipakai data karyawan lain yang masih bekerja. Cabut dari data itu.",
                ));
            }
            manage_access::revoke(&ports, &workspace.tenant, &workspace.user, &employee, sub).await?;

            Ok(queued())
        })
        .await
    }
}

pub mod document_templates {
    //! The letters HR writes once and fills in per employee.

    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::domains::employees::delivery::http::requests::{SensitiveAction, TemplateForm};
    use crate::domains::employees::delivery::http::responses::TemplateView;
    use crate::domains::employees::manage_templates::{self, TemplateRefusal};
    use crate::domains::employees::{PLACEHOLDERS, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace
            .authorize_company_wide(permission::EMPLOYEES_SENSITIVE)
            .await?;
        let templates = manage_templates::list(&ports(), workspace.scope()).await?;

        Ok(inertia::render(
            "document-templates/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                templates => templates.into_iter().map(TemplateView::from).collect::<Vec<_>>(),
                placeholders => PLACEHOLDERS,
            },
        ))
    }

    pub async fn store(workspace: Workspace, Valid(form): Valid<TemplateForm>) -> laravel::Result<Redirect> {
        keep(&workspace, None, &form).await?;
        inertia::flash("toast", "Templat disimpan.")?;

        Ok(Redirect::to("/document-templates").status(303))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<TemplateForm>,
    ) -> laravel::Result<Redirect> {
        keep(&workspace, Some(id), &form).await?;
        inertia::flash("toast", "Templat disimpan.")?;

        Ok(Redirect::to("/document-templates").status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<SensitiveAction>,
    ) -> laravel::Result<Redirect> {
        laravel::abort_unless(!workspace.restricted, 403)?;
        manage_templates::remove(&ports(), &workspace.tenant, &workspace.user, id).await?;
        inertia::flash("toast", "Templat dihapus.")?;

        Ok(Redirect::to("/document-templates").status(303))
    }

    async fn keep(workspace: &Workspace, id: Option<u64>, form: &TemplateForm) -> laravel::Result<()> {
        let saved = manage_templates::save(&ports(), &workspace.tenant, &workspace.user, id, form.details()).await?;
        match saved {
            Ok(()) => Ok(()),
            Err(TemplateRefusal::NameTaken) => invalid!(name => "Nama ini sudah dipakai templat lain."),
            Err(TemplateRefusal::Unknown(names)) => {
                let names = names.join(", ");
                invalid!(body => format!("Isian ini tidak dikenal: {names}."))
            }
        }
    }
}

pub mod signature_requests {
    //! A letter made for one employee, and throwing a draft away.

    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::domains::employees::delivery::http::requests::{DraftForm, SensitiveAction};
    use crate::domains::employees::manage_signatures::{self, Draft, Drafting};
    use crate::domains::employees::{browse_employees, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<DraftForm>,
    ) -> laravel::Result<Redirect> {
        let ports = ports();
        let employee = browse_employees::find(&ports, workspace.scope(), id).await?;
        let draft = Draft {
            template: form.template,
            start_date: form.start_date,
            end_date: form.end_date,
        };
        match manage_signatures::draft(&ports, &workspace.tenant, &workspace.user, &employee, draft).await? {
            Drafting::Done => {}
            Drafting::NoTemplate => invalid!(template => "Templat itu sudah tidak ada."),
            Drafting::Missing(names) => {
                let names: Vec<&str> = names.iter().map(|name| label(name)).collect();
                let names = names.join(", ");
                invalid!(template => format!("Lengkapi dulu data karyawan untuk templat ini: {names}."))
            }
        }
        inertia::flash("toast", "Draf dokumen dibuat.")?;

        Ok(Redirect::to(format!("/employees/{}", employee.id)).status(303))
    }

    pub async fn destroy(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<SensitiveAction>,
    ) -> laravel::Result<Redirect> {
        if !manage_signatures::discard(&ports(), &workspace.tenant, &workspace.user, id).await? {
            invalid!(state => "Dokumen yang sudah dikirim tidak bisa dibuang.");
        }
        inertia::flash("toast", "Draf dibuang.")?;

        Ok(Redirect::back().status(303))
    }

    fn label(placeholder: &str) -> &str {
        match placeholder {
            "nik" => "NIK",
            "job_title" => "Jabatan",
            "start_date" => "Tanggal mulai",
            "end_date" => "Tanggal berakhir",
            "full_name" => "Nama lengkap",
            "salary" => "Gaji",
            "offer_expires_on" => "Batas jawaban offer",
            other => other,
        }
    }
}

pub mod signature_dispatches {
    //! HR signs a draft, which sends it to the employee.

    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::domains::employees::delivery::http::requests::SensitiveAction;
    use crate::domains::employees::manage_signatures::{self, Sending};
    use crate::domains::employees::ports;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<SensitiveAction>,
    ) -> laravel::Result<Redirect> {
        match manage_signatures::send(&ports(), &workspace.tenant, &workspace.user, id).await? {
            Sending::Done => {}
            Sending::NotADraft => invalid!(state => "Dokumen ini sudah dikirim."),
            Sending::NoAccount => {
                invalid!(state => "Karyawan belum punya akun untuk menandatangani. Tautkan akun lebih dulu.")
            }
        }
        inertia::flash("toast", "Ditandatangani dan dikirim ke karyawan.")?;

        Ok(Redirect::back().status(303))
    }
}

pub mod own_signature_requests {
    //! A letter waiting for the person, as they read it.

    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;
    use laravel::str;

    use crate::domains::employees::delivery::http::responses::SignatureView;
    use crate::domains::employees::manage_signatures::{self, Applied, Report};
    use crate::domains::employees::{Employee, Ports, SignatureReport, SignatureRequest, browse_employees, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Page> {
        workspace.authorize(permission::SELF_VIEW).await?;
        // Opening it is reading it.
        answer(&workspace, id, SignatureReport::Viewed, None).await?;
        let (_, request) = mine(&ports(), &workspace, id).await?;

        Ok(inertia::render(
            "signature-requests/Show",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                request => SignatureView::from(request),
            },
        ))
    }

    /// The person's own record and the letter of theirs, or `404`.
    async fn mine(ports: &impl Ports, workspace: &Workspace, id: u64) -> laravel::Result<(Employee, SignatureRequest)> {
        let employee = browse_employees::of_account(ports, workspace.scope(), workspace.user.id)
            .await?
            .or_abort(404)?;
        let request = manage_signatures::own(ports, workspace.scope(), &employee, id)
            .await?
            .or_abort(404)?;

        Ok((employee, request))
    }

    /// Takes in what the person did on the letter's page. `false` when it changed nothing.
    pub(super) async fn answer(
        workspace: &Workspace,
        id: u64,
        report: SignatureReport,
        reason: Option<String>,
    ) -> laravel::Result<bool> {
        let ports = ports();
        let (_, request) = mine(&ports, workspace, id).await?;
        let report = Report {
            event_id: str::uuid().to_string(),
            report,
            reason,
        };
        let applied =
            manage_signatures::receive(&ports, &workspace.tenant, Some(&workspace.user), &request, report).await?;

        Ok(applied == Applied::Done)
    }
}

pub mod own_signatures {
    //! The person signs a letter.

    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use super::own_signature_requests::answer;
    use crate::domains::employees::SignatureReport;
    use crate::domains::employees::delivery::http::requests::OwnSignature;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(_): Valid<OwnSignature>,
    ) -> laravel::Result<Redirect> {
        if !answer(&workspace, id, SignatureReport::Signed, None).await? {
            invalid!(state => "Dokumen ini sudah tidak menunggu tanda tangan.");
        }
        inertia::flash("toast", "Dokumen ditandatangani.")?;

        Ok(Redirect::to(format!("/profile/signature-requests/{id}")).status(303))
    }
}

pub mod own_signature_refusals {
    //! The person will not sign a letter, and says why.

    use laravel::inertia;
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use super::own_signature_requests::answer;
    use crate::domains::employees::SignatureReport;
    use crate::domains::employees::delivery::http::requests::LetterRefusal;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<LetterRefusal>,
    ) -> laravel::Result<Redirect> {
        if !answer(&workspace, id, SignatureReport::Declined, Some(form.reason)).await? {
            invalid!(state => "Dokumen ini sudah tidak menunggu tanda tangan.");
        }
        inertia::flash("toast", "Penolakan dicatat.")?;

        Ok(Redirect::to(format!("/profile/signature-requests/{id}")).status(303))
    }
}

pub mod signature_webhooks {
    //! What the signature provider reports. Nothing of it is believed unless it is signed with the
    //! secret, is recent, and names a letter this application sent.

    use laravel::prelude::*;
    use serde_json::{Value, json};

    use crate::domains::employees::manage_signatures::{self, Applied, Report};
    use crate::domains::employees::{
        AccountDirectory, ESignWebhook, Ports, SignatureProvider, SignatureReport, SignatureRepository, ports,
    };
    use crate::shared::errors::api_error;
    use crate::shared::events::{hmac_hex, same_signature};
    use crate::shared::tenancy::{self, TenantScope};

    /// Seconds a report may take to arrive, or the provider's clock be off.
    const TOLERANCE: i64 = 300;

    pub async fn store(Params(provider): Params<String>, request: Request) -> laravel::Result<Response> {
        let secret = laravel::config().section::<ESignWebhook>().secret.clone();
        if secret.is_empty() || provider != ports().provider().name() {
            return Ok(unknown());
        }
        let header = |name: &str| request.header(name).unwrap_or_default().to_owned();
        let (event_id, at) = (header("x-event-id"), header("x-provider-timestamp"));
        let content: &[u8] = request.content().map(AsRef::as_ref).unwrap_or_default();
        let mut signed = format!("{at}.{event_id}.").into_bytes();
        signed.extend_from_slice(content);
        let recent = at
            .parse::<i64>()
            .is_ok_and(|at| laravel::now().timestamp().as_second().abs_diff(at) <= TOLERANCE.unsigned_abs());
        if !same_signature(&hmac_hex(&secret, &signed), &header("x-provider-signature")) || !recent {
            return Ok(api_error(401, "unauthenticated", "Tanda tangan webhook tidak berlaku."));
        }

        let body: Value = serde_json::from_slice(content).unwrap_or_default();
        let text = |name: &str| body[name].as_str().unwrap_or_default().to_owned();
        let (Some(report), false) = (SignatureReport::parse(&text("event")), event_id.is_empty()) else {
            return Ok(api_error(422, "validation_failed", "Event tidak dikenal."));
        };
        let reason = body["reason"].as_str().map(|reason| reason.chars().take(500).collect());
        let tenant = ports().accounts().tenant_by_public_id(&text("tenant")).await?;
        let reference = text("reference");

        tenancy::run(&tenant, async || {
            let ports = ports();
            let scope = TenantScope::of(&tenant);
            let Some(letter) = ports.signatures().by_reference(scope, &reference).await? else {
                return Ok(unknown());
            };
            let report = Report {
                event_id,
                report,
                reason,
            };
            let status = match manage_signatures::receive(&ports, &tenant, None, &letter, report).await? {
                Applied::Done => "applied",
                Applied::Duplicate => "duplicate",
                Applied::Ignored => "ignored",
            };

            Ok(Json(json!({ "status": status })).into_response())
        })
        .await
    }

    fn unknown() -> Response {
        api_error(404, "not_found", "Data tidak ditemukan.")
    }
}

pub mod employment_approvals {
    //! Deciding what someone else asked to change about an employee.

    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;
    use laravel::validation::invalid;

    use crate::domains::employees::delivery::http::requests::EmploymentDecision;
    use crate::domains::employees::delivery::http::responses::{ApprovalView, PendingLineView, PersonName};
    use crate::domains::employees::{Ports, manage_employment, ports};
    use crate::domains::organization::{People, Ports as _, manage_reporting};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::branch_access;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::EMPLOYEES_UPDATE).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let (pending, decided) = manage_employment::approvals(&ports, scope).await?;
        let cutoff = manage_reporting::pay_cutoff(ports.organization(), scope).await?;
        let mut waiting = Vec::with_capacity(pending.len());
        for change in pending {
            if !branch_access::sees(change.employee_id) {
                continue;
            }
            let route = manage_reporting::route_for(
                ports.organization(),
                scope,
                change.employee_id,
                change.terms.effective_date,
            )
            .await?;
            let mine = change.recorded_by_sub == workspace.user.sub;
            waiting.push(ApprovalView::of(change, mine, Some(route), cutoff));
        }
        let lines = manage_reporting::pending(ports.organization(), scope).await?;
        let lines: Vec<PendingLineView> = lines
            .into_iter()
            .filter(|line| branch_access::sees(line.employee_id))
            .map(|line| {
                let mine = line.recorded_by_sub == workspace.user.sub;
                PendingLineView::of(line, mine)
            })
            .collect();
        let mut people = ports.organization().people().all(scope).await?;
        people.retain(|person| branch_access::sees(person.id));

        Ok(inertia::render(
            "employment-approvals/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                changes => waiting,
                lines => lines,
                decided => decided
                    .into_iter()
                    .filter(|change| branch_access::sees(change.employee_id))
                    .map(|change| ApprovalView::of(change, false, None, cutoff))
                    .collect::<Vec<_>>(),
                people => people.into_iter().map(PersonName::from).collect::<Vec<_>>(),
            },
        ))
    }

    pub async fn update(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<EmploymentDecision>,
    ) -> laravel::Result<Redirect> {
        let approve = form.decision == "approve";
        let ports = ports();
        let (pending, _) = manage_employment::approvals(&ports, workspace.scope()).await?;
        let out_of_sight = pending
            .iter()
            .any(|change| change.id == id && !branch_access::sees(change.employee_id));
        laravel::abort_unless(!out_of_sight, 404)?;
        let decided = manage_employment::decide(
            &ports,
            &workspace.tenant,
            &workspace.user,
            id,
            approve,
            form.note.as_deref(),
        )
        .await?;
        if let Err(refusal) = decided {
            // The page has one place for why a decision was not taken.
            let (_, message) = super::refuse_change(refusal);
            invalid!(decision => message);
        }
        inertia::flash(
            "toast",
            if approve {
                "Perubahan disetujui."
            } else {
                "Perubahan ditolak."
            },
        )?;

        Ok(Redirect::to("/employment-approvals").status(303))
    }
}

pub mod offboarding {
    //! Confirming what has been settled for someone who left.

    use laravel::prelude::*;

    use crate::domains::employees::{OffboardingItem, browse_employees, manage_offboarding, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Params((id, item)): Params<(u64, String)>) -> laravel::Result<Redirect> {
        workspace.authorize(permission::EMPLOYEES_UPDATE).await?;
        let ports = ports();
        let item = OffboardingItem::manual(&item).or_abort(404)?;
        let employee = browse_employees::find(&ports, workspace.scope(), id).await?;
        manage_offboarding::tick(&ports, &workspace.tenant, &workspace.user, &employee, item)
            .await?
            .then_some(())
            .or_abort(404)?;

        Ok(Redirect::back())
    }

    pub async fn destroy(workspace: Workspace, Params((id, item)): Params<(u64, String)>) -> laravel::Result<Redirect> {
        workspace.authorize(permission::EMPLOYEES_UPDATE).await?;
        let ports = ports();
        let item = OffboardingItem::manual(&item).or_abort(404)?;
        let employee = browse_employees::find(&ports, workspace.scope(), id).await?;
        manage_offboarding::untick(&ports, &workspace.tenant, &workspace.user, &employee, item)
            .await?
            .then_some(())
            .or_abort(404)?;

        Ok(Redirect::back())
    }
}

/// The field a refusal is about, said the way the form and the application show it.
fn refuse_profile(refusal: ProfileRefusal) -> laravel::Result<()> {
    match refusal {
        ProfileRefusal::NothingChanged => {
            invalid!(change => "Tidak ada yang berubah dari data Anda sekarang.")
        }
        ProfileRefusal::ProofRequired => {
            invalid!(proof => "Lampirkan bukti, misalnya KTP, NPWP, atau buku tabungan.")
        }
        ProfileRefusal::AlreadyWaiting => {
            invalid!(change => "Masih ada pengajuan yang menunggu. Batalkan dulu bila ingin mengganti.")
        }
        ProfileRefusal::NotFound => Err(laravel::abort(404)),
        ProfileRefusal::NotPending => invalid!(change => "Pengajuan ini sudah diputuskan atau dibatalkan."),
        ProfileRefusal::OwnRequest => invalid!(change => "Pengajuan Anda sendiri diputuskan orang lain."),
        ProfileRefusal::ReasonRequired => invalid!(note => "Tulis alasan penolakannya."),
        ProfileRefusal::NikTaken => invalid!(change => "NIK itu sudah dipakai karyawan lain."),
        ProfileRefusal::Departed => invalid!(change => "Karyawan ini sudah tidak aktif. Tolak pengajuannya."),
    }
}

/// Sends the person's request and returns it.
async fn ask_change(workspace: &Workspace, form: &ProfileChangeForm) -> laravel::Result<ProfileRequest> {
    let ports = ports();
    let own = browse_employees::of_account(&ports, workspace.scope(), workspace.user.id)
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    let asked = change_profile::submit(
        &ports,
        &workspace.tenant,
        &workspace.user,
        &own,
        form.change(),
        form.paper().await?,
    )
    .await?;
    match asked {
        Ok(request) => Ok(request),
        Err(refusal) => Err(refuse_profile(refusal).expect_err("a refusal is an error")),
    }
}

async fn take_back_change(workspace: &Workspace, id: u64) -> laravel::Result<()> {
    let ports = ports();
    let own = browse_employees::of_account(&ports, workspace.scope(), workspace.user.id)
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    let taken = change_profile::cancel(&ports, &workspace.tenant, &workspace.user, &own, id).await?;
    if let Err(refusal) = taken {
        refuse_profile(refusal)?;
    }

    Ok(())
}

pub mod own_profile_changes {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::employees::delivery::http::requests::ProfileChangeForm;
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(workspace: Workspace, Valid(form): Valid<ProfileChangeForm>) -> laravel::Result<Redirect> {
        super::ask_change(&workspace, &form).await?;
        inertia::flash("toast", "Pengajuan terkirim.")?;

        Ok(Redirect::to("/profile").status(303))
    }

    pub async fn destroy(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Redirect> {
        workspace.authorize(permission::SELF_UPDATE).await?;
        super::take_back_change(&workspace, id).await?;
        inertia::flash("toast", "Pengajuan dibatalkan.")?;

        Ok(Redirect::to("/profile").status(303))
    }
}

pub mod profile_changes {
    use laravel::inertia::{self, Page, props};
    use laravel::prelude::*;

    use crate::domains::employees::delivery::http::responses::{ChangeReviewView, WaitingChangeView};
    use crate::domains::employees::{change_profile, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn index(workspace: Workspace) -> laravel::Result<Page> {
        workspace.authorize(permission::EMPLOYEES_SENSITIVE).await?;
        let waiting = change_profile::waiting(&ports(), workspace.scope()).await?;

        Ok(inertia::render(
            "profile-changes/Index",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                pending => waiting.into_iter().map(WaitingChangeView::from).collect::<Vec<_>>(),
            },
        ))
    }

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Page> {
        workspace.authorize(permission::EMPLOYEES_SENSITIVE).await?;
        let review = change_profile::review(&ports(), &workspace.tenant, &workspace.user, id)
            .await?
            .or_abort(404)?;

        Ok(inertia::render(
            "profile-changes/Show",
            props! {
                tenant => workspace.tenant.sso_tenant_id.clone(),
                change => ChangeReviewView::new(review, &workspace.user.sub, workspace.user.id),
            },
        ))
    }
}

pub mod profile_change_evidence {
    use laravel::http::{Download, header};
    use laravel::prelude::*;

    use crate::domains::employees::{change_profile, ports};
    use crate::shared::auth::access::permission;
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn show(workspace: Workspace, Params(id): Params<u64>) -> laravel::Result<Response> {
        workspace.authorize(permission::EMPLOYEES_SENSITIVE).await?;
        let (evidence, contents) = change_profile::evidence(&ports(), &workspace.tenant, &workspace.user, id)
            .await?
            .or_abort(404)?;
        let mut response = Download::new(evidence.name, contents)
            .content_type(evidence.mime)
            .into_response();
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));

        Ok(response)
    }
}

pub mod profile_change_decisions {
    use laravel::inertia;
    use laravel::prelude::*;

    use crate::domains::employees::delivery::http::requests::ProfileDecisionForm;
    use crate::domains::employees::{change_profile, ports};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        Params(id): Params<u64>,
        Valid(form): Valid<ProfileDecisionForm>,
    ) -> laravel::Result<Redirect> {
        let decided = change_profile::decide(
            &ports(),
            &workspace.tenant,
            &workspace.user,
            id,
            form.approve,
            form.note.as_deref(),
        )
        .await?;
        if let Err(refusal) = decided {
            super::refuse_profile(refusal)?;
        }
        inertia::flash(
            "toast",
            if form.approve {
                "Perubahan disetujui dan sudah berlaku."
            } else {
                "Pengajuan ditolak."
            },
        )?;

        Ok(Redirect::to("/profile-changes").status(303))
    }
}

pub mod api_profile {
    use laravel::http::HeaderMap;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::employees::delivery::http::requests::ProfileForm;
    use crate::domains::employees::delivery::http::responses::{IdentityView, OwnChangeView, ProfileView};
    use crate::domains::employees::{browse_employees, change_profile, manage_identity, ports, update_employee};
    use crate::shared::auth::access::permission;
    use crate::shared::errors::api_data;
    use crate::shared::events::idempotency::{done, guarded};
    use crate::shared::tenancy::workspace::Workspace;

    /// The person's own record, what of their numbers is held, and what they have asked to change.
    pub async fn index(workspace: Workspace) -> laravel::Result<Response> {
        workspace.authorize(permission::SELF_VIEW).await?;
        let (ports, scope) = (ports(), workspace.scope());
        let own = browse_employees::of_account(&ports, scope, workspace.user.id).await?;
        let (identity, changes) = match &own {
            Some(employee) => (
                manage_identity::masked(&ports, scope, employee).await?,
                change_profile::mine(&ports, scope, employee).await?,
            ),
            None => (None, Vec::new()),
        };

        Ok(api_data(json!({
            "linked": own.is_some(),
            "can_update": workspace.can(permission::SELF_UPDATE).await?,
            "employee": own.map(ProfileView::from),
            "identity": identity.map(IdentityView::from),
            "changes": changes.into_iter().map(OwnChangeView::from).collect::<Vec<_>>(),
        })))
    }

    /// Phone and address are the person's to keep.
    pub async fn update(
        workspace: Workspace,
        headers: HeaderMap,
        Valid(form): Valid<ProfileForm>,
    ) -> laravel::Result<Response> {
        let asked = format!("PUT /profile {:?} {:?}", form.phone, form.address);

        guarded(
            &workspace.tenant,
            &workspace.user.sub,
            &headers,
            &asked,
            &[],
            async || {
                let ports = ports();
                let own = browse_employees::of_account(&ports, workspace.scope(), workspace.user.id)
                    .await?
                    .or_abort(404)?;
                update_employee::contact(
                    &ports,
                    &workspace.tenant,
                    &workspace.user,
                    own,
                    form.phone,
                    form.address,
                )
                .await?;

                Ok(done(200, json!({ "saved": true })))
            },
        )
        .await
    }
}

pub mod api_profile_changes {
    use laravel::http::HeaderMap;
    use laravel::prelude::*;
    use serde_json::json;

    use crate::domains::employees::delivery::http::requests::ProfileChangeForm;
    use crate::domains::employees::delivery::http::responses::OwnChangeView;
    use crate::shared::auth::access::permission;
    use crate::shared::events::idempotency::{done, guarded};
    use crate::shared::tenancy::workspace::Workspace;

    pub async fn store(
        workspace: Workspace,
        headers: HeaderMap,
        Valid(form): Valid<ProfileChangeForm>,
    ) -> laravel::Result<Response> {
        let asked = format!("POST /profile-changes {:?}", form.change().values());
        let file = match form.paper().await? {
            Some(paper) => paper.contents,
            None => Vec::new(),
        };

        guarded(
            &workspace.tenant,
            &workspace.user.sub,
            &headers,
            &asked,
            &file,
            async || {
                let request = super::ask_change(&workspace, &form).await?;

                Ok(done(201, OwnChangeView::from(request)))
            },
        )
        .await
    }

    pub async fn destroy(
        workspace: Workspace,
        headers: HeaderMap,
        Params(id): Params<u64>,
    ) -> laravel::Result<Response> {
        workspace.authorize(permission::SELF_UPDATE).await?;
        let asked = format!("DELETE /profile-changes/{id}");

        guarded(
            &workspace.tenant,
            &workspace.user.sub,
            &headers,
            &asked,
            &[],
            async || {
                super::take_back_change(&workspace, id).await?;

                Ok(done(200, json!({ "id": id })))
            },
        )
        .await
    }
}
