use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::{ValidatesRequest, invalid};

use crate::actions::access::permission;
use crate::actions::employee_import::{self, MAX_ROWS, Outcome, RowError};
use crate::actions::spreadsheet::{self, COLUMNS};
use crate::http::handlers::employees::allowed;
use crate::http::workspace::Workspace;

/// The largest file the import takes, the `max_kilobytes` of `ImportFile::file` in bytes.
const MAX_BYTES: u64 = 5 * 1024 * 1024;
/// How many problems the page gets. It lists the first 100 and offers all it gets as a file to
/// download; any beyond these are only counted.
const SENT_ERRORS: usize = 10_000;

/// The file to import. The tenant the page was opened for comes with it, and `allowed` reads it.
#[laravel::input]
pub struct ImportFile {
    #[validate(
        required.message("Pilih file yang akan diimpor."),
        extensions("xlsx", "csv").message("File harus berformat .xlsx atau .csv."),
        max_kilobytes(5120).message("Ukuran file paling besar 5 MB."),
        invalid = "Pilih file yang akan diimpor.",
        label = "File"
    )]
    file: UploadedFile,
}

impl ValidatesRequest for ImportFile {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        allowed(request, permission::EMPLOYEES_IMPORT).await
    }
}

pub async fn create(workspace: Workspace) -> laravel::Result<Page> {
    workspace.authorize(permission::EMPLOYEES_IMPORT).await?;

    Ok(page(&workspace, &[]))
}

pub async fn store(workspace: Workspace, Valid(form): Valid<ImportFile>) -> laravel::Result<Response> {
    let bytes = form.file.bytes().await?;
    let rows = match spreadsheet::read_rows(&bytes, form.file.client_name()) {
        Ok(rows) => rows,
        Err(error) => invalid!(file => error.to_string()),
    };

    match employee_import::run(&workspace.tenant, &workspace.user, rows).await? {
        Outcome::Imported { created, updated } => {
            inertia::flash(
                "toast",
                format!("{created} karyawan ditambahkan, {updated} diperbarui."),
            )?;

            Ok(Redirect::to("/employees").status(303).into_response())
        }
        Outcome::Rejected(errors) => Ok((StatusCode::UNPROCESSABLE_ENTITY, page(&workspace, &errors)).into_response()),
    }
}

/// The import page. The file's problems are `row_errors`: `errors` is Inertia's own, where a
/// refused upload's message for `file` arrives after the redirect back.
fn page(workspace: &Workspace, row_errors: &[RowError]) -> Page {
    inertia::render(
        "employee-imports/Create",
        props! {
            tenant => workspace.tenant.sso_tenant_id.clone(),
            columns => COLUMNS,
            max_rows => MAX_ROWS,
            max_bytes => MAX_BYTES,
            row_errors => row_errors.iter().take(SENT_ERRORS).collect::<Vec<_>>(),
            total_errors => row_errors.len(),
        },
    )
}
