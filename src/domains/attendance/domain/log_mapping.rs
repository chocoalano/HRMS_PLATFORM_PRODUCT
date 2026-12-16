//! How a company's machine lays out its export, and reading it that way.

use laravel::time::civil::{Date, DateTime, Time};
use serde::{Deserialize, Serialize};

use super::{Direction, Reading, ReadingFault, Readings, Zone, direction_of};

/// As much of a cell as a log is read from.
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Text(String),
    /// One the file itself holds as a date or time.
    Moment(DateTime),
}

impl Cell {
    pub fn text(&self) -> String {
        match self {
            Self::Text(text) => text.trim().to_owned(),
            Self::Moment(moment) => moment.strftime("%Y-%m-%d %H:%M:%S").to_string(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct LogRow {
    /// Counted as a spreadsheet counts them, from 1.
    pub line: usize,
    pub cells: Vec<Cell>,
}

/// Where something is: by its place, counted from 0, or by the name over it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Column {
    At(usize),
    Named(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DateOrder {
    Ymd,
    Dmy,
    Mdy,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeColumns {
    /// The date, or the date and time together when there is no `clock`.
    pub date: Column,
    #[serde(default)]
    pub clock: Option<Column>,
    pub order: DateOrder,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusColumn {
    pub column: Column,
    /// What the machine writes for arriving and leaving. The usual words when empty.
    #[serde(default, rename = "in")]
    pub arriving: Vec<String>,
    #[serde(default, rename = "out")]
    pub leaving: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DirectionMode {
    /// Believe the status column, unless the file never says anyone left.
    #[default]
    Column,
    /// Work out arriving and leaving from the times.
    Auto,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogMapping {
    pub header_row: bool,
    pub pin: Column,
    pub time: TimeColumns,
    /// The machine's clock. The site's when not said.
    #[serde(default)]
    pub zone: Option<Zone>,
    #[serde(default)]
    pub status: Option<StatusColumn>,
    #[serde(default)]
    pub direction: DirectionMode,
}

/// Why a mapping does not fit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MappingFault {
    /// A column named while the file is said to have no names.
    NamedWithoutHeader,
    NoSuchColumn(String),
}

impl LogMapping {
    /// The layout taken when nothing is said: `PIN, time, status`.
    pub fn plain(header_row: bool) -> Self {
        Self {
            header_row,
            pin: Column::At(0),
            time: TimeColumns {
                date: Column::At(1),
                clock: None,
                order: DateOrder::Ymd,
            },
            zone: None,
            status: Some(StatusColumn {
                column: Column::At(2),
                arriving: Vec::new(),
                leaving: Vec::new(),
            }),
            direction: DirectionMode::Column,
        }
    }

    /// Every data row as a reading, or the reason it is not one.
    pub fn read(&self, rows: &[LogRow], site: Zone) -> Result<Readings, MappingFault> {
        let (header, data) = match rows.split_first() {
            Some((first, rest)) if self.header_row => (Some(first), rest),
            _ => (None, rows),
        };
        let find = |column: &Column| match column {
            Column::At(at) => Ok(*at),
            Column::Named(name) => header
                .ok_or(MappingFault::NamedWithoutHeader)?
                .cells
                .iter()
                .position(|cell| cell.text().eq_ignore_ascii_case(name.trim()))
                .ok_or_else(|| MappingFault::NoSuchColumn(name.clone())),
        };
        if data.is_empty() {
            return Ok(Vec::new());
        }
        let pin = find(&self.pin)?;
        let date = find(&self.time.date)?;
        let clock = self.time.clock.as_ref().map(find).transpose()?;
        let status = match &self.status {
            Some(status) if self.direction == DirectionMode::Column => Some((find(&status.column)?, status)),
            _ => None,
        };
        let zone = self.zone.unwrap_or(site);

        Ok(data
            .iter()
            .map(|row| {
                let reading = || {
                    let pin = row.cells.get(pin)?.text();
                    (!pin.is_empty()).then_some(())?;
                    let clock = match clock {
                        Some(at) => Some(row.cells.get(at)?),
                        None => None,
                    };
                    let local = moment(row.cells.get(date)?, clock, self.time.order)?;
                    let direction = match status {
                        Some((at, status)) => {
                            let word = row.cells.get(at).map(Cell::text).unwrap_or_default();
                            status.read(&word)?
                        }
                        None => None,
                    };

                    Some(Reading {
                        line: row.line,
                        pin,
                        at: zone.instant(local).ok()?,
                        direction,
                    })
                };

                reading().ok_or((row.line, ReadingFault::Unreadable))
            })
            .collect())
    }
}

impl StatusColumn {
    /// `None` for a word that means nothing; `Some(None)` for an empty cell.
    fn read(&self, word: &str) -> Option<Option<Direction>> {
        let word = word.trim();
        if word.is_empty() {
            return Some(None);
        }
        let among = |words: &[String]| words.iter().any(|one| one.trim().eq_ignore_ascii_case(word));
        if among(&self.arriving) {
            return Some(Some(Direction::In));
        }
        if among(&self.leaving) {
            return Some(Some(Direction::Out));
        }
        if self.arriving.is_empty() && self.leaving.is_empty() {
            return direction_of(word).map(Some);
        }

        None
    }
}

/// What the clocks at the machine showed, from one cell or from a date and a time.
fn moment(date: &Cell, clock: Option<&Cell>, order: DateOrder) -> Option<DateTime> {
    let (day, together) = match date {
        Cell::Moment(moment) => (moment.date(), Some(moment.time())),
        Cell::Text(text) => {
            let text = text.trim();
            let (day, rest) = text.split_once([' ', 'T']).unwrap_or((text, ""));

            (day_of(day, order)?, time_of(rest))
        }
    };
    let time = match clock {
        Some(Cell::Moment(moment)) => moment.time(),
        Some(Cell::Text(text)) => time_of(text)?,
        None => together?,
    };

    Some(day.to_datetime(time))
}

/// Three numbers parted by `-`, `/` or `.`. A year of two digits is of this century.
fn day_of(text: &str, order: DateOrder) -> Option<Date> {
    let parts: Vec<&str> = text.split(['-', '/', '.']).collect();
    let [first, second, third] = parts[..] else {
        return None;
    };
    let (year, month, day) = match order {
        DateOrder::Ymd => (first, second, third),
        DateOrder::Dmy => (third, second, first),
        DateOrder::Mdy => (third, first, second),
    };
    let year: i16 = match year.len() {
        2 => 2000 + year.parse::<i16>().ok()?,
        4 => year.parse().ok()?,
        _ => return None,
    };

    Date::new(year, month.parse().ok()?, day.parse().ok()?).ok()
}

/// `H:MM` or `H.MM`, with or without seconds, and with or without AM or PM.
fn time_of(text: &str) -> Option<Time> {
    let text = text.trim().to_ascii_uppercase();
    let (text, half) = match (text.strip_suffix("AM"), text.strip_suffix("PM")) {
        (Some(rest), _) => (rest.trim_end(), Some(0)),
        (_, Some(rest)) => (rest.trim_end(), Some(12)),
        _ => (text.as_str(), None),
    };
    let mut parts = text.split([':', '.']);
    let mut hour: i8 = parts.next()?.parse().ok()?;
    let minute: i8 = parts.next()?.parse().ok()?;
    let second: i8 = parts.next().map_or(Some(0), |one| one.parse().ok())?;
    if let Some(half) = half {
        (1..=12).contains(&hour).then_some(())?;
        hour = hour % 12 + half;
    }

    Time::new(hour, minute, second, 0).ok()
}
