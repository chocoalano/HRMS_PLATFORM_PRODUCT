//! The calendar a tenant lives by: the one place that says which day it is, and what hour, for a
//! company.
//!
//! The application keeps and compares moments in UTC. A *business date* is another matter: the day
//! a claim was made, the month a period belongs to, the day a leave starts. It is the day on the
//! company's own clock, so between 00:00 and 07:00 in Jakarta it is not the day UTC reads. Every
//! business date comes from [`today`] or [`date_of`], never from the date of `laravel::now()` (which is UTC's), so that
//! one setting moves them all.
//!
//! [`tenancy::run`](super::run) reads the tenant's zone once and holds it for the work it runs, so
//! these are plain functions. Outside a tenant there is no setting to read, and the product's own
//! zone ([`DEFAULT_ZONE`]) is the answer. A tenant that never chose one is read the same way.

use laravel::model::{create, model, update};
use laravel::time::civil::{Date, DateTime};
use laravel::time::{Timestamp, tz};
use serde::Serialize;

use super::TenantScope;

/// The zone of a tenant that never chose: this is an Indonesian product.
pub const DEFAULT_ZONE: &str = "Asia/Jakarta";

/// The areas of the IANA database that name a place. `Etc/`, `GMT+7` and the abbreviations that
/// the database also carries are not places, and are refused.
const AREAS: [&str; 9] = [
    "Africa",
    "America",
    "Antarctica",
    "Asia",
    "Atlantic",
    "Australia",
    "Europe",
    "Indian",
    "Pacific",
];

/// What a tenant chose, one row each.
#[model]
pub struct TenantSetting {
    pub id: u64,
    pub tenant_id: u64,
    pub time_zone: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A place's time zone, by its IANA name.
#[derive(Clone, Debug)]
pub struct TenantZone {
    name: String,
    zone: tz::TimeZone,
}

/// One zone to choose from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Choice {
    pub name: String,
    pub label: String,
}

impl TenantZone {
    /// The zone of that IANA name, or `None` when it is not the name of a place (case counts).
    pub fn named(name: &str) -> Option<Self> {
        let place = name.split_once('/').is_some_and(|(area, rest)| {
            AREAS.contains(&area) && !rest.is_empty() && rest.bytes().all(|byte| byte != b' ')
        });
        if !place || !tz::db().available().any(|known| known.as_str() == name) {
            return None;
        }

        Some(Self {
            name: name.to_owned(),
            zone: tz::TimeZone::get(name).ok()?,
        })
    }

    pub fn standard() -> Self {
        Self::named(DEFAULT_ZONE).expect("the bundled zone database knows Asia/Jakarta")
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The calendar day on the clocks there at this moment.
    pub fn date_at(&self, at: Timestamp) -> Date {
        self.datetime_at(at).date()
    }

    /// What the clocks and calendar there say at this moment.
    pub fn datetime_at(&self, at: Timestamp) -> DateTime {
        self.zone.to_datetime(at)
    }

    /// The moment the clocks there show this.
    pub fn instant(&self, local: DateTime) -> laravel::Result<Timestamp> {
        Ok(self.zone.to_timestamp(local)?)
    }

    /// Seconds ahead of UTC at this moment.
    pub fn offset_seconds(&self, at: Timestamp) -> i32 {
        self.zone.to_offset(at).seconds()
    }

    /// "UTC+7", "UTC+5:30": how far ahead of UTC the clocks are at this moment.
    pub fn offset_label(&self, at: Timestamp) -> String {
        let offset = self.offset_seconds(at);
        let (sign, minutes) = (if offset < 0 { '-' } else { '+' }, offset.unsigned_abs() / 60);

        match minutes % 60 {
            0 => format!("UTC{sign}{}", minutes / 60),
            rest => format!("UTC{sign}{}:{rest:02}", minutes / 60),
        }
    }

    /// How a clock time there is marked: "WIB" for the zones Indonesia keeps, and "UTC+8" for the rest.
    pub fn short(&self, at: Timestamp) -> String {
        indonesian_name(&self.name).map_or_else(|| self.offset_label(at), str::to_owned)
    }

    /// How people name it: "WIB - Asia/Jakarta (UTC+7)", or "Asia/Singapore (UTC+8)" for a zone with
    /// no Indonesian name. A zone that moves with the season shows the offset at `at`.
    pub fn label(&self, at: Timestamp) -> String {
        let shown = self.offset_label(at);

        match indonesian_name(&self.name) {
            Some(short) => format!("{short} - {} ({shown})", self.name),
            None => format!("{} ({shown})", self.name),
        }
    }
}

/// WIB, WITA or WIT, for the zones Indonesia keeps.
fn indonesian_name(zone: &str) -> Option<&'static str> {
    match zone {
        "Asia/Jakarta" | "Asia/Pontianak" => Some("WIB"),
        "Asia/Makassar" => Some("WITA"),
        "Asia/Jayapura" => Some("WIT"),
        _ => None,
    }
}

/// Every zone a tenant may choose, Indonesia's first and the rest in alphabetical order.
pub fn choices(at: Timestamp) -> Vec<Choice> {
    let indonesia = ["Asia/Jakarta", "Asia/Makassar", "Asia/Jayapura"];
    let mut names: Vec<String> = tz::db()
        .available()
        .map(|name| name.as_str().to_owned())
        .filter(|name| TenantZone::named(name).is_some() && !indonesia.contains(&name.as_str()))
        .collect();
    names.sort();

    indonesia
        .iter()
        .map(|name| (*name).to_owned())
        .chain(names)
        .filter_map(|name| {
            let zone = TenantZone::named(&name)?;

            Some(Choice {
                label: zone.label(at),
                name,
            })
        })
        .collect()
}

tokio::task_local! {
    static ZONE: TenantZone;
}

/// The zone of the tenant the current work is for.
pub fn zone() -> TenantZone {
    ZONE.try_with(Clone::clone).unwrap_or_else(|_| TenantZone::standard())
}

/// The day it is for the company, on the application's clock.
#[track_caller]
pub fn today() -> Date {
    date_of(laravel::now().timestamp())
}

/// The company's calendar day at a moment: the day something stored in UTC was done.
pub fn date_of(at: Timestamp) -> Date {
    zone().date_at(at)
}

/// What the company's clocks say at a moment.
pub fn local(at: Timestamp) -> DateTime {
    zone().datetime_at(at)
}

/// A moment as the company reads it in a document, with its zone: "17-12-2026 06:30 WIB".
pub fn stamp(at: Timestamp) -> String {
    let zone = zone();

    format!("{} {}", zone.datetime_at(at).strftime("%d-%m-%Y %H:%M"), zone.short(at))
}

/// Runs `work` for a tenant whose zone is already known, as [`run`](super::run) does after reading
/// it. A test that wants a zone without a database also uses it.
pub async fn within<T>(zone: TenantZone, work: impl Future<Output = T>) -> T {
    ZONE.scope(zone, work).await
}

/// What the tenant chose, in its own database; [`run`](super::run) reads it once for the work it
/// runs. An unreadable or unknown name is the product's zone, so a bad row never stops a tenant.
pub async fn current(scope: TenantScope) -> laravel::Result<TenantZone> {
    let row = TenantSetting::query()
        .filter(TenantSetting::tenant_id.eq(scope.id()))
        .first()
        .await?;

    Ok(row
        .and_then(|row| TenantZone::named(&row.time_zone))
        .unwrap_or_else(TenantZone::standard))
}

/// Keeps the tenant's choice. Days already stored are not touched: only the days read from now on
/// follow it.
pub async fn save(scope: TenantScope, zone: &TenantZone) -> laravel::Result<()> {
    let name = zone.name().to_owned();
    let written = update!(TenantSetting::query().filter(TenantSetting::tenant_id.eq(scope.id())) {
        time_zone: name.clone(),
    })
    .await?;
    if written == 0 {
        create!(TenantSetting {
            tenant_id: scope.id(),
            time_zone: name,
        })
        .await?;
    }

    Ok(())
}
