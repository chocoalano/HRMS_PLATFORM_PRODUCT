//! An interview as an iCalendar file (RFC 5545), which any calendar program opens. Times are written
//! in UTC, so that each program shows them in its own reader's zone.

use laravel::time::Timestamp;

pub struct Invite {
    pub uid: String,
    /// Goes up when the event moves, so that a calendar replaces the one it has.
    pub sequence: u32,
    pub made_at: Timestamp,
    pub starts_at: Timestamp,
    pub ends_at: Timestamp,
    pub summary: String,
    pub location: String,
    pub description: String,
}

/// The most octets a line may hold before it is folded.
const LINE: usize = 75;

fn utc(at: Timestamp) -> String {
    at.strftime("%Y%m%dT%H%M%SZ").to_string()
}

/// A typed value, which cannot end its property or start another.
fn text(raw: &str) -> String {
    let mut escaped = String::new();
    for c in raw.replace("\r\n", "\n").chars() {
        match c {
            '\\' => escaped.push_str("\\\\"),
            ';' => escaped.push_str("\\;"),
            ',' => escaped.push_str("\\,"),
            '\n' | '\r' => escaped.push_str("\\n"),
            c if c.is_control() => {}
            c => escaped.push(c),
        }
    }

    escaped
}

/// Breaks a long line, between characters, into lines of at most 75 octets; a continuation starts
/// with a space.
fn folded(line: &str, into: &mut String) {
    let mut used = 0;
    for c in line.chars() {
        if used + c.len_utf8() > LINE {
            into.push_str("\r\n ");
            used = 1;
        }
        into.push(c);
        used += c.len_utf8();
    }
    into.push_str("\r\n");
}

pub fn calendar_file(invite: &Invite) -> String {
    let lines = [
        "BEGIN:VCALENDAR".to_owned(),
        "VERSION:2.0".to_owned(),
        "PRODID:-//HRMS//Rekrutmen//ID".to_owned(),
        "CALSCALE:GREGORIAN".to_owned(),
        "METHOD:PUBLISH".to_owned(),
        "BEGIN:VEVENT".to_owned(),
        format!("UID:{}", text(&invite.uid)),
        format!("SEQUENCE:{}", invite.sequence),
        format!("DTSTAMP:{}", utc(invite.made_at)),
        format!("DTSTART:{}", utc(invite.starts_at)),
        format!("DTEND:{}", utc(invite.ends_at)),
        format!("SUMMARY:{}", text(&invite.summary)),
        format!("LOCATION:{}", text(&invite.location)),
        format!("DESCRIPTION:{}", text(&invite.description)),
        "END:VEVENT".to_owned(),
        "END:VCALENDAR".to_owned(),
    ];
    let mut file = String::new();
    for line in &lines {
        folded(line, &mut file);
    }

    file
}
