use laravel::http::Download;

use crate::actions::access::permission;
use crate::actions::spreadsheet::{self, COLUMNS};
use crate::http::workspace::Workspace;

/// Downloads an empty CSV file with the columns the import reads, for filling in.
pub async fn index(workspace: Workspace) -> laravel::Result<Download> {
    workspace.authorize(permission::EMPLOYEES_IMPORT).await?;

    let header = vec![COLUMNS.map(str::to_owned).to_vec()];
    let bytes = spreadsheet::csv_bytes(&header)?;

    Ok(Download::new("template-karyawan.csv", bytes).content_type("text/csv; charset=utf-8"))
}
