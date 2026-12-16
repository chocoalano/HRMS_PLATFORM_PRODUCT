//! What the connector is told in its TOML file.

use std::path::{Path, PathBuf};

use jiff::tz::{Offset, TimeZone};
use serde::Deserialize;

use crate::Result;

/// The variable that may hold the key instead of the file.
pub const SECRET_VARIABLE: &str = "HRMS_MACHINE_SECRET";

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Where HRMS is, such as `https://hrms.example.com`.
    pub server: String,
    /// The company's id, shown with the machine's key.
    pub tenant: String,
    pub machine_id: u64,
    #[serde(default)]
    pub secret: String,
    /// The offset of the clocks the taps were made by.
    #[serde(default = "wib")]
    pub utc_offset: String,
    /// The file taps are kept in until sent.
    #[serde(default = "buffer")]
    pub buffer: PathBuf,
    #[serde(default = "minute")]
    pub interval_seconds: u64,
    pub source: SourceConfig,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum SourceConfig {
    /// A folder the machine's software exports CSV, TXT or DAT files into.
    Folder {
        path: PathBuf,
        /// Columns, counted from 0.
        #[serde(default)]
        pin_column: usize,
        #[serde(default = "second")]
        time_column: usize,
        /// Left out, direction is worked out by the server from the times.
        direction_column: Option<usize>,
        /// A `strptime` pattern, for times not written year first.
        time_format: Option<String>,
    },
    /// The database of the machine's software: SQLite, MySQL or PostgreSQL.
    Database {
        url: String,
        /// Returns the columns `pin`, `at` and optionally `direction`, all as text, for rows newer
        /// than its one parameter.
        query: String,
        /// How far before the newest row seen to look again, for rows that arrive late.
        #[serde(default = "two")]
        lookback_days: u32,
    },
}

fn wib() -> String {
    "+07:00".to_owned()
}

fn buffer() -> PathBuf {
    PathBuf::from("connector.db")
}

fn minute() -> u64 {
    60
}

fn second() -> usize {
    1
}

fn two() -> u32 {
    2
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let mut config = Self::parse(&text)?;
        if let Ok(secret) = std::env::var(SECRET_VARIABLE) {
            config.secret = secret;
        }
        if config.secret.is_empty() {
            return Err(format!("isi `secret` di konfigurasi atau variabel {SECRET_VARIABLE}").into());
        }

        Ok(config)
    }

    pub fn parse(text: &str) -> Result<Self> {
        let config: Self = toml::from_str(text)?;
        config.zone()?;

        Ok(config)
    }

    pub fn zone(&self) -> Result<TimeZone> {
        let wrong = || format!("utc_offset \"{}\" bukan seperti +07:00", self.utc_offset);
        let (sign, rest) = match self.utc_offset.split_at_checked(1) {
            Some(("+", rest)) => (1, rest),
            Some(("-", rest)) => (-1, rest),
            _ => return Err(wrong().into()),
        };
        let (hours, minutes) = rest.split_once(':').ok_or_else(wrong)?;
        let hours: i32 = hours.parse().map_err(|_| wrong())?;
        let minutes: i32 = minutes.parse().map_err(|_| wrong())?;
        let offset = Offset::from_seconds(sign * (hours * 3600 + minutes * 60)).map_err(|_| wrong())?;

        Ok(offset.to_time_zone())
    }
}
