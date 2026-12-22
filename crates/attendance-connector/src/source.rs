//! Where the taps come from: exported files, or the database of the machine's own software.

use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use jiff::{ToSpan, Zoned};
use sqlx::any::AnyRow;
use sqlx::{AnyConnection, AssertSqlSafe, Connection, Row};

use crate::buffer::Buffer;
use crate::config::{Config, SourceConfig};
use crate::{Result, Tap};

/// A file changed more recently than this may still be being written.
const SETTLED: Duration = Duration::from_secs(5);
/// The first look at a database goes back as far as the server takes.
const FIRST_LOOK_DAYS: i64 = 62;
const LOCAL: &str = "%Y-%m-%d %H:%M:%S";
const PATTERNS: [&str; 4] = [LOCAL, "%Y-%m-%d %H:%M", "%Y/%m/%d %H:%M:%S", "%Y/%m/%d %H:%M"];

/// Reads what is new at the source into the buffer, and says how many taps that was.
pub async fn collect(config: &Config, buffer: &Buffer) -> Result<u64> {
    let zone = config.zone()?;
    match &config.source {
        SourceConfig::Folder {
            path,
            pin_column,
            time_column,
            direction_column,
            time_format,
        } => {
            let columns = Columns {
                pin: *pin_column,
                time: *time_column,
                direction: *direction_column,
                format: time_format.as_deref(),
            };

            folder(path, &columns, &zone, buffer).await
        }
        SourceConfig::Database {
            url,
            query,
            lookback_days,
        } => database(url, query, *lookback_days, &zone, buffer).await,
    }
}

pub struct Columns<'a> {
    pub pin: usize,
    pub time: usize,
    pub direction: Option<usize>,
    pub format: Option<&'a str>,
}

async fn folder(path: &Path, columns: &Columns<'_>, zone: &TimeZone, buffer: &Buffer) -> Result<u64> {
    let mut files: Vec<_> = std::fs::read_dir(path)
        .map_err(|error| format!("{}: {error}", path.display()))?
        .filter_map(std::result::Result::ok)
        .map(|entry| entry.path())
        .filter(|file| {
            let kind = file.extension().and_then(|kind| kind.to_str()).unwrap_or_default();

            file.is_file() && ["csv", "txt", "dat"].iter().any(|one| kind.eq_ignore_ascii_case(one))
        })
        .collect();
    files.sort();

    let mut added = 0;
    for file in files {
        let about = std::fs::metadata(&file)?;
        let changed = about.modified()?;
        if SystemTime::now().duration_since(changed).unwrap_or_default() < SETTLED {
            continue;
        }
        let version = format!("{}:{}", about.len(), changed.duration_since(UNIX_EPOCH)?.as_nanos());
        let name = format!("file:{}", file.display());
        if buffer.note(&name).await?.as_deref() == Some(version.as_str()) {
            continue;
        }
        let text = String::from_utf8_lossy(&std::fs::read(&file)?).into_owned();
        let (taps, skipped) = read_lines(&text, columns, zone);
        if skipped > 0 {
            tracing::warn!(file = %file.display(), skipped, "lines that are not taps were passed over");
        }
        added += buffer.add(&taps).await?;
        // Nothing but passed-over lines is what a wrong column or time format gives, so the file
        // is looked at again once that is put right.
        if !taps.is_empty() || skipped == 0 {
            buffer.set_note(&name, &version).await?;
        }
    }

    Ok(added)
}

/// The taps among the lines of an exported file, and how many lines were not one.
pub fn read_lines(text: &str, columns: &Columns<'_>, zone: &TimeZone) -> (Vec<Tap>, usize) {
    let mut taps = Vec::new();
    let mut skipped = 0;
    for line in text.trim_start_matches('\u{feff}').lines() {
        if line.trim().is_empty() {
            continue;
        }
        let delimiter = (*b"\t;,")
            .into_iter()
            .find(|one| line.as_bytes().contains(one))
            .unwrap_or(b',');
        let mut reader = csv::ReaderBuilder::new()
            .delimiter(delimiter)
            .has_headers(false)
            .flexible(true)
            .from_reader(line.as_bytes());
        let fields = reader.records().next().and_then(std::result::Result::ok);
        let tap = fields.and_then(|fields| {
            let pin = fields.get(columns.pin)?.trim();
            let at = moment(fields.get(columns.time)?.trim(), columns.format, zone)?;
            let direction = columns
                .direction
                .and_then(|column| fields.get(column))
                .map_or_else(String::new, direction_of);

            (!pin.is_empty()).then(|| Tap {
                pin: pin.to_owned(),
                at,
                direction,
            })
        });
        match tap {
            Some(tap) => taps.push(tap),
            None => skipped += 1,
        }
    }

    (taps, skipped)
}

/// Only the words the server knows are passed on; anything else is left for it to work out.
fn direction_of(word: &str) -> String {
    match word.trim().to_lowercase().as_str() {
        "masuk" | "in" | "i" | "0" => "in".to_owned(),
        "pulang" | "keluar" | "out" | "o" | "1" => "out".to_owned(),
        _ => String::new(),
    }
}

/// A time of the machine's clock, with its offset written out.
fn moment(text: &str, format: Option<&str>, zone: &TimeZone) -> Option<String> {
    let read = |text: &str| match format {
        Some(format) => DateTime::strptime(format, text).ok(),
        None => PATTERNS
            .iter()
            .find_map(|format| DateTime::strptime(format, text).ok())
            .or_else(|| text.parse().ok()),
    };
    // A database may add fractions of a second. They follow the last dot: a format may have its own.
    let local = read(text).or_else(|| read(text.rsplit_once('.')?.0))?;
    let there: Zoned = local.to_zoned(zone.clone()).ok()?;

    Some(there.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string())
}

async fn database(url: &str, query: &str, lookback_days: u32, zone: &TimeZone, buffer: &Buffer) -> Result<u64> {
    const CURSOR: &str = "cursor";
    sqlx::any::install_default_drivers();
    let now = jiff::Timestamp::now().to_zoned(zone.clone()).datetime();
    let newest = buffer
        .note(CURSOR)
        .await?
        .and_then(|at| DateTime::strptime(LOCAL, at).ok());
    let since = match newest {
        Some(newest) => newest.checked_sub(i64::from(lookback_days).days())?,
        None => now.checked_sub(FIRST_LOOK_DAYS.days())?,
    };

    let mut connection = AnyConnection::connect(url).await?;
    // The query is the administrator's own, from the configuration file.
    let rows = sqlx::query(AssertSqlSafe(query.to_owned()))
        .bind(since.strftime(LOCAL).to_string())
        .fetch_all(&mut connection)
        .await?;
    connection.close().await?;

    let mut taps = Vec::new();
    let mut latest = newest;
    let mut skipped = 0_usize;
    for row in rows {
        let read = || {
            let pin = text(&row, "pin")?;
            let at = moment(text(&row, "at")?.trim(), None, zone)?;
            let direction = text(&row, "direction").map_or_else(String::new, |word| direction_of(&word));

            (!pin.trim().is_empty()).then(|| Tap {
                pin: pin.trim().to_owned(),
                at,
                direction,
            })
        };
        let Some(tap) = read() else {
            skipped += 1;
            continue;
        };
        let local = DateTime::strptime("%Y-%m-%dT%H:%M:%S%:z", &tap.at).ok();
        latest = latest.max(local);
        taps.push(tap);
    }
    if skipped > 0 {
        tracing::warn!(skipped, "rows without a readable pin and time were passed over");
    }
    let added = buffer.add(&taps).await?;
    // Never past now, so that one row dated far ahead cannot hide all that follow.
    if let Some(latest) = latest {
        buffer
            .set_note(CURSOR, &latest.min(now).strftime(LOCAL).to_string())
            .await?;
    }

    Ok(added)
}

/// A column as text, whether the database says it is text, a number or bytes.
fn text(row: &AnyRow, column: &str) -> Option<String> {
    row.try_get::<String, _>(column)
        .ok()
        .or_else(|| row.try_get::<i64, _>(column).ok().map(|number| number.to_string()))
        .or_else(|| {
            let bytes = row.try_get::<Vec<u8>, _>(column).ok()?;

            String::from_utf8(bytes).ok()
        })
}
