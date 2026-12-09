use laravel::http::Download;
use laravel::prelude::*;
use laravel::time::Dates;
use serde_json::{Map, Value, json};

use crate::actions::access::permission;
use crate::actions::{audit, employee_export, spreadsheet};
use crate::http::workspace::Workspace;
use crate::models::{Employee, EmployeeFilters};

const XLSX_TYPE: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
const CSV_TYPE: &str = "text/csv; charset=utf-8";

/// The file format asked for. It is read as text and judged here, because a query struct would
/// quietly fall back to the default for a format it does not know instead of refusing it.
#[laravel::query]
pub struct ExportOptions {
    format: Option<String>,
}

#[derive(Clone, Copy)]
enum Format {
    Xlsx,
    Csv,
}

impl Format {
    fn parse(requested: Option<&str>) -> Option<Self> {
        match requested {
            None => Some(Self::Xlsx),
            Some("xlsx") => Some(Self::Xlsx),
            Some("csv") => Some(Self::Csv),
            Some(_) => None,
        }
    }

    const fn extension(self) -> &'static str {
        match self {
            Self::Xlsx => "xlsx",
            Self::Csv => "csv",
        }
    }
}

/// Downloads the tenant's employees that the list filters match, as a spreadsheet or CSV file.
pub async fn index(
    workspace: Workspace,
    Query(filters): Query<EmployeeFilters>,
    Query(options): Query<ExportOptions>,
) -> laravel::Result<Download> {
    workspace.authorize(permission::EMPLOYEES_EXPORT).await?;

    let Some(format) = Format::parse(options.format.as_deref()) else {
        // A download link has no form to go back to, so this is a plain 422 and not a redirect.
        return Err(laravel::abort_with(422, "Format ekspor harus xlsx atau csv."));
    };

    let employees = Employee::filtered(workspace.tenant.id, &filters).get().await?;
    let rows = employee_export::rows(&employees);
    let (bytes, content_type) = match format {
        Format::Xlsx => (spreadsheet::xlsx_bytes(&rows)?, XLSX_TYPE),
        Format::Csv => (spreadsheet::csv_bytes(&rows)?, CSV_TYPE),
    };

    // A file nobody can account for is not handed out: if the event cannot be kept, there is no download.
    audit::record(
        &workspace.tenant,
        Some(&workspace.user),
        "employee.exported",
        "employees",
        json!({
            "format": format.extension(),
            "count": employees.len(),
            "filters": applied(&filters),
        }),
    )
    .await?;

    Ok(Download::new(file_name(&workspace, format), bytes).content_type(content_type))
}

/// The filters that narrowed the export. The page number is not one of them.
fn applied(filters: &EmployeeFilters) -> Value {
    let mut applied = Map::new();
    if let Some(term) = filters.q.as_deref().filter(|term| !term.trim().is_empty()) {
        applied.insert("q".to_owned(), json!(term));
    }
    if let Some(status) = filters.status {
        applied.insert("status".to_owned(), json!(status));
    }
    if let Some(department) = filters.department.as_deref() {
        applied.insert("department".to_owned(), json!(department));
    }

    Value::Object(applied)
}

/// `karyawan-<tenant>-<date>.<format>`. The tenant is named by its slug, cleaned to letters, digits
/// and dashes, or by its id when it has no slug fit to use.
fn file_name(workspace: &Workspace, format: Format) -> String {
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
        "karyawan-{tenant}-{}.{}",
        laravel::now().format("%Y%m%d"),
        format.extension()
    )
}
