//! An exported machine log, as a company's machine lays it out.

use laravel::db;

use super::machine_punches::{self, Taken, open_site, record};
use crate::domains::attendance::application::ports::Ports;
use crate::domains::attendance::domain::repositories::MachineRepository;
use crate::domains::attendance::domain::{
    AuditAction, Cell, Direction, LogMapping, LogRefusal, LogRow, MAX_LOG_ROWS, Readings, Zone, parse_log,
};
use crate::shared::auth::User;
use crate::shared::files::spreadsheet::{self, FileKind, TableCell};
use crate::shared::tenancy::{Tenant, TenantScope};

/// Rows of a file shown to someone laying out its columns, the names included.
const PREVIEW_ROWS: usize = 11;

/// How to read the file.
pub enum Layout {
    /// `PIN, time, status`, as it always was.
    Plain,
    Profile(u64),
    /// Said with this upload, and kept when given a name.
    Mapped {
        mapping: LogMapping,
        save_as: Option<String>,
    },
}

/// The first rows as text, to lay out its columns by.
pub fn preview(bytes: &[u8]) -> Result<Vec<Vec<String>>, LogRefusal> {
    Ok(table(bytes, PREVIEW_ROWS)?
        .into_iter()
        .map(|row| row.cells.iter().map(Cell::text).collect())
        .collect())
}

pub async fn import(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    site_id: u64,
    bytes: &[u8],
    layout: Layout,
) -> laravel::Result<Result<Taken, LogRefusal>> {
    let scope = TenantScope::of(tenant);
    let Some(site) = open_site(ports, scope, site_id).await? else {
        return Ok(Err(LogRefusal::UnknownSite));
    };
    let (mapping, save_as) = match layout {
        Layout::Plain => (None, None),
        Layout::Mapped { mapping, save_as } => (Some(mapping), save_as),
        Layout::Profile(id) => {
            let profiles = ports.machines().profiles(scope).await?;
            let Some(profile) = profiles.into_iter().find(|profile| profile.id == id) else {
                return Ok(Err(LogRefusal::UnknownProfile));
            };
            (Some(profile.mapping), None)
        }
    };
    let lines = match read(bytes, mapping.as_ref(), site.details.zone) {
        Ok(lines) => lines,
        Err(refusal) => return Ok(Err(refusal)),
    };

    let save_as = save_as.filter(|name| !name.trim().is_empty());
    if let (Some(name), Some(mapping)) = (save_as, mapping.as_ref()) {
        db::transaction(async |_| {
            let profile = ports.machines().save_profile(scope, name.trim(), mapping).await?;
            let subject = format!("log_profile:{}", profile.id);
            let meta = serde_json::json!({ "name": profile.name });
            record(ports, tenant, Some(actor), AuditAction::LogProfileSaved, subject, meta).await
        })
        .await?;
    }

    let Ok(taken) = machine_punches::take(ports, tenant, Some(actor), site_id, lines).await? else {
        return Ok(Err(LogRefusal::UnknownSite));
    };
    let subject = format!("site:{site_id}");
    let meta = serde_json::json!({
        "accepted": taken.accepted,
        "duplicate": taken.duplicate,
        "ignored": taken.ignored,
        "rejected": taken.rejected.len(),
    });
    record(ports, tenant, Some(actor), AuditAction::LogImported, subject, meta).await?;

    Ok(Ok(taken))
}

pub async fn remove_profile(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> laravel::Result<bool> {
    let scope = TenantScope::of(tenant);
    db::transaction(async |_| {
        if !ports.machines().remove_profile(scope, id).await? {
            return Ok(false);
        }
        let subject = format!("log_profile:{id}");
        let meta = serde_json::json!({});
        record(
            ports,
            tenant,
            Some(actor),
            AuditAction::LogProfileRemoved,
            subject,
            meta,
        )
        .await?;

        Ok(true)
    })
    .await
}

fn table(bytes: &[u8], limit: usize) -> Result<Vec<LogRow>, LogRefusal> {
    let rows = spreadsheet::read_table(bytes, limit).map_err(|error| LogRefusal::Unreadable(error.to_string()))?;

    Ok(rows
        .into_iter()
        .map(|row| LogRow {
            line: row.number,
            cells: row
                .cells
                .into_iter()
                .map(|cell| match cell {
                    TableCell::Text(text) => Cell::Text(text),
                    TableCell::Moment(moment) => Cell::Moment(moment),
                })
                .collect(),
        })
        .collect())
}

/// Every line of the file, with its direction left open when it has to be worked out.
fn read(bytes: &[u8], mapping: Option<&LogMapping>, zone: Zone) -> Result<Readings, LogRefusal> {
    let mut lines = match mapping {
        None if spreadsheet::file_kind(bytes) == FileKind::Text => parse_log(&String::from_utf8_lossy(bytes), zone),
        _ => {
            // One row for the names and one past the limit, to tell a file that is too long.
            let rows = table(bytes, MAX_LOG_ROWS + 2)?;
            let mapping = mapping.cloned().unwrap_or_else(|| {
                let named = rows
                    .first()
                    .and_then(|row| row.cells.first())
                    .is_some_and(|cell| cell.text().to_lowercase().starts_with("pin"));

                LogMapping::plain(named)
            });
            mapping.read(&rows, zone).map_err(LogRefusal::Mapping)?
        }
    };
    if lines.len() > MAX_LOG_ROWS {
        return Err(LogRefusal::TooManyRows);
    }
    // A file that never says anyone left cannot be telling the two apart.
    let leaves = lines
        .iter()
        .flatten()
        .any(|reading| reading.direction == Some(Direction::Out));
    if !leaves {
        for reading in lines.iter_mut().flatten() {
            reading.direction = None;
        }
    }

    Ok(lines)
}
