//! The push protocol of ZKTeco machines, which Solution and many others sell under their own names.
//! The machine sends its log as tab separated lines of the time its own clock showed.

use std::fmt::Write as _;

use laravel::time::civil::DateTime;

use crate::domains::attendance::domain::{
    Direction, MachineCommand, MachineProtocolAdapter, Reading, ReadingFault, Upload, Zone,
};

/// No line of a log is longer than this.
const LINE: usize = 200;
/// The longest number a machine is given.
const PIN: usize = 20;

pub struct ZkPush;

impl MachineProtocolAdapter for ZkPush {
    fn greeting(&self, serial: &str, stamp: Option<&str>, zone: Zone) -> String {
        let stamp = stamp.unwrap_or("None");
        let hours = match zone {
            Zone::Wib => 7,
            Zone::Wita => 8,
            Zone::Wit => 9,
        };
        // Only the log is asked for: no names, fingerprints, faces or pictures. Both spellings of the
        // stamp are in use.
        let lines = [
            format!("GET OPTION FROM: {serial}"),
            format!("Stamp={stamp}"),
            format!("ATTLOGStamp={stamp}"),
            "OpStamp=9999".to_owned(),
            "OPERLOGStamp=9999".to_owned(),
            "ErrorDelay=60".to_owned(),
            "Delay=30".to_owned(),
            "TransTimes=00:00;12:00".to_owned(),
            "TransInterval=1".to_owned(),
            "TransFlag=TransData AttLog".to_owned(),
            format!("TimeZone={hours}"),
            "Realtime=1".to_owned(),
            "Encrypt=None".to_owned(),
        ];

        lines.map(|line| line + "\n").concat()
    }

    fn punches(&self, table: &str, body: &[u8], zone: Zone, reads_status: bool) -> Option<Upload> {
        if !table.eq_ignore_ascii_case("ATTLOG") {
            return None;
        }
        let text = String::from_utf8_lossy(body);
        let mut upload = Upload {
            lines: 0,
            readings: Vec::new(),
        };
        // Every line: what is answered `OK` is not sent again. The size of a request is the bound.
        for line in text.lines().filter(|line| !line.trim().is_empty()) {
            upload.lines += 1;
            let number = upload.lines;
            match read(number, line, zone, reads_status) {
                Ok(Some(reading)) => upload.readings.push(Ok(reading)),
                // A break is neither arriving nor leaving.
                Ok(None) => {}
                Err(fault) => upload.readings.push(Err((number, fault))),
            }
        }

        Some(upload)
    }

    fn command(&self, command: MachineCommand) -> String {
        match command {
            MachineCommand::Resend => "C:1:CHECK\n".to_owned(),
            MachineCommand::SetClock(now) => {
                let mut line = "C:2:SET OPTIONS DateTime=".to_owned();
                let _ = writeln!(line, "{}", counted(now));

                line
            }
        }
    }

    fn accepted(&self, lines: Option<usize>) -> String {
        lines.map_or_else(|| "OK".to_owned(), |lines| format!("OK: {lines}"))
    }
}

/// `PIN<tab>YYYY-MM-DD HH:MM:SS<tab>status<tab>...`. None for a line that is no punch.
fn read(line: usize, text: &str, zone: Zone, reads_status: bool) -> Result<Option<Reading>, ReadingFault> {
    let unreadable = ReadingFault::Unreadable;
    if text.len() > LINE {
        return Err(unreadable);
    }
    let mut fields = text.split('\t').map(str::trim);
    let pin = fields.next().unwrap_or_default();
    if pin.is_empty() || pin.len() > PIN || !pin.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        return Err(unreadable);
    }
    let when: DateTime = fields.next().and_then(|when| when.parse().ok()).ok_or(unreadable)?;
    let direction = match fields.next().filter(|_| reads_status) {
        // Arriving, and arriving for overtime.
        Some("0" | "4") => Some(Direction::In),
        Some("1" | "5") => Some(Direction::Out),
        Some("2" | "3") => return Ok(None),
        _ => None,
    };

    Ok(Some(Reading {
        line,
        pin: pin.to_owned(),
        at: zone.instant(when).map_err(|_| unreadable)?,
        direction,
    }))
}

/// The machine counts its time in seconds of a calendar whose months all have 31 days.
fn counted(at: DateTime) -> i64 {
    let days = i64::from(at.year() % 100) * 12 * 31 + i64::from(at.month() - 1) * 31 + i64::from(at.day()) - 1;

    days * 24 * 60 * 60 + (i64::from(at.hour()) * 60 + i64::from(at.minute())) * 60 + i64::from(at.second())
}
