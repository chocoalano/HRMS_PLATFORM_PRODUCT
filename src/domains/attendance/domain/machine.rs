//! An attendance machine, and what it says happened.

use laravel::time::Timestamp;
use laravel::time::civil::DateTime;

use super::{Direction, Zone};

#[derive(Clone)]
pub struct Machine {
    /// 0 until it is kept.
    pub id: u64,
    pub name: String,
    pub site_id: u64,
    /// What an adapter signs with.
    pub secret: String,
    pub last_seen_at: Option<Timestamp>,
    pub archived: bool,
}

/// The number a machine knows someone by.
#[derive(Clone, Debug)]
pub struct MachinePin {
    pub employee_id: u64,
    pub pin: String,
}

/// One line of what a machine recorded.
#[derive(Clone, Debug)]
pub struct Reading {
    /// Which line of the file, or which item of the request, to report it by.
    pub line: usize,
    pub pin: String,
    pub at: Timestamp,
    pub direction: Direction,
}

/// Why a line was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadingFault {
    Unreadable,
    UnknownPin,
    Future,
    TooOld,
    AlreadyIn,
}

/// How far back a log may still bring punches in.
pub const LOG_DAYS: i64 = 62;

pub fn direction_of(word: &str) -> Option<Direction> {
    match word.trim().to_lowercase().as_str() {
        "masuk" | "in" | "i" | "0" => Some(Direction::In),
        "pulang" | "keluar" | "out" | "o" | "1" => Some(Direction::Out),
        _ => None,
    }
}

/// Lines of `PIN;waktu;masuk/pulang`, separated by `;`, `,` or a tab, with the times as the clocks at
/// the machine show them. A first line that names the columns is passed over.
pub fn parse_log(contents: &str, zone: Zone) -> Vec<Result<Reading, (usize, ReadingFault)>> {
    contents
        .trim_start_matches('\u{feff}')
        .lines()
        .enumerate()
        .filter(|(at, line)| {
            let named = *at == 0 && line.to_lowercase().starts_with("pin");

            !line.trim().is_empty() && !named
        })
        .map(|(at, line)| reading(at + 1, line, zone).ok_or((at + 1, ReadingFault::Unreadable)))
        .collect()
}

fn reading(line: usize, text: &str, zone: Zone) -> Option<Reading> {
    let mut fields = text.split([';', ',', '\t']).map(str::trim);
    let (pin, when, word) = (fields.next()?, fields.next()?, fields.next()?);
    let when: DateTime = when.parse().ok()?;

    (!pin.is_empty()).then_some(())?;

    Some(Reading {
        line,
        pin: pin.to_owned(),
        at: zone.instant(when).ok()?,
        direction: direction_of(word)?,
    })
}
