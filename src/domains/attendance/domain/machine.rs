//! An attendance machine, and what it says happened.

use laravel::time::Timestamp;
use laravel::time::civil::DateTime;

use super::{Direction, LogMapping, Zone};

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
    /// Set for a machine that sends on its own.
    pub push: Option<Push>,
}

/// How a machine that sends on its own is known, what it is held to, and how far it has been heard.
#[derive(Clone, Debug)]
pub struct Push {
    pub serial: String,
    /// Where it may call from, as typed; anywhere when empty.
    pub networks: String,
    /// Whether whoever taps says arriving or leaving with its keys.
    pub reads_status: bool,
    /// Its own count of how far into its log it has sent.
    pub stamp: Option<String>,
    /// Numbers it sent that were nobody's.
    pub unknown_pins: Vec<String>,
    pub clock_set_at: Option<Timestamp>,
    /// Someone wants its log from the start again.
    pub resend: bool,
}

/// What may be a serial number.
pub fn is_serial(text: &str) -> bool {
    (4..=40).contains(&text.len())
        && text
            .bytes()
            .all(|one| one.is_ascii_alphanumeric() || b"-_".contains(&one))
}

/// The most numbers nobody has that are remembered.
const UNKNOWN_PINS: usize = 20;

pub fn remember_pins(known: &mut Vec<String>, more: impl IntoIterator<Item = String>) {
    for pin in more {
        if !known.contains(&pin) {
            known.push(pin);
        }
    }
    let extra = known.len().saturating_sub(UNKNOWN_PINS);
    known.drain(..extra);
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
    /// None when the machine does not say, so that it is worked out from the times.
    pub direction: Option<Direction>,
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

/// A company's own export layout, kept under a name.
#[derive(Clone, Debug)]
pub struct LogProfile {
    pub id: u64,
    pub name: String,
    pub mapping: LogMapping,
}

/// Every line of a log: what it says, or which one could not be taken and why.
pub type Readings = Vec<Result<Reading, (usize, ReadingFault)>>;

/// How far back a log may still bring punches in.
pub const LOG_DAYS: i64 = 62;
/// The most lines one upload may hold.
pub const MAX_LOG_ROWS: usize = 20_000;

/// Whose number it is. A spreadsheet drops the leading zeros of a number, so failing the exact
/// one, a number of digits is matched by its value when only one person's has it.
pub fn holder<'a>(pins: &'a [MachinePin], pin: &str) -> Option<&'a MachinePin> {
    if let Some(exact) = pins.iter().find(|one| one.pin == pin) {
        return Some(exact);
    }
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let value = |text: &str| digits(text).then(|| text.trim_start_matches('0').to_owned());
    let wanted = value(pin)?;
    let mut alike = pins.iter().filter(|one| value(&one.pin).as_ref() == Some(&wanted));
    let only = alike.next()?;

    alike.next().is_none().then_some(only)
}

pub fn direction_of(word: &str) -> Option<Direction> {
    match word.trim().to_lowercase().as_str() {
        "masuk" | "in" | "i" | "0" => Some(Direction::In),
        "pulang" | "keluar" | "out" | "o" | "1" => Some(Direction::Out),
        _ => None,
    }
}

/// Lines of `PIN;waktu;masuk/pulang`, separated by `;`, `,` or a tab, with the times as the clocks at
/// the machine show them. The last may be left out. A first line that names the columns is passed
/// over.
pub fn parse_log(contents: &str, zone: Zone) -> Readings {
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
    let (pin, when) = (fields.next()?, fields.next()?);
    let when: DateTime = when.parse().ok()?;
    let direction = match fields.next() {
        None | Some("") => None,
        Some(word) => Some(direction_of(word)?),
    };

    (!pin.is_empty()).then_some(())?;

    Some(Reading {
        line,
        pin: pin.to_owned(),
        at: zone.instant(when).ok()?,
        direction,
    })
}
