//! What a day amounts to. Nothing here is stored: it is read from what was due and what was
//! punched, so that a correction or a review changes the day without rewriting anything.

use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};
use serde::Serialize;

use super::{Direction, Punch, Review, RosterEntry, Zone};

/// How early someone may clock in for a shift.
pub const IN_BEFORE_START_MINUTES: i64 = 120;
/// How long after a shift someone may still clock out.
pub const OUT_AFTER_END_MINUTES: i64 = 6 * 60;
/// The same for a clock-in without a shift, counted from it.
pub const UNSCHEDULED_HOURS: i64 = 18;

/// As much of a punch as a day is read from.
#[derive(Clone, Copy, Debug)]
pub struct Punched {
    pub direction: Direction,
    pub at: Timestamp,
    pub work_date: Date,
    pub entry_id: Option<u64>,
    pub review: Review,
}

impl From<&Punch> for Punched {
    fn from(punch: &Punch) -> Self {
        Self {
            direction: punch.direction,
            at: punch.received_at,
            work_date: punch.work_date,
            entry_id: punch.roster_entry_id,
            review: punch.review,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    Off,
    Upcoming,
    Working,
    Present,
    MissingOut,
    Absent,
    InReview,
    /// Due, but nobody was expected: approved leave, or a public or collective holiday.
    OnLeave,
    Holiday,
}

/// How much of a day approved leave covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Away {
    Day,
    FirstHalf,
    SecondHalf,
}

/// One stretch of work on one day, due or done.
#[derive(Clone, Debug)]
pub struct Session {
    pub work_date: Date,
    /// None when the punches had no shift to count for.
    pub entry: Option<RosterEntry>,
    pub clock_in: Option<Timestamp>,
    pub clock_out: Option<Timestamp>,
    pub status: SessionStatus,
    /// Minutes from the start, once past the tolerance.
    pub late_minutes: u32,
    /// Minutes left before the end.
    pub early_minutes: u32,
    /// The half of this day on leave, when only one is.
    pub half_leave: Option<Away>,
}

/// The last moment a clock-in can still be closed.
pub fn closes_at(opened: &Punched, entries: &[RosterEntry], zone: Zone) -> laravel::Result<Timestamp> {
    let shift = entries
        .iter()
        .filter(|entry| Some(entry.id) == opened.entry_id)
        .find_map(|entry| Some((entry.work_date, entry.hours?)));

    Ok(match shift {
        Some((day, hours)) => hours
            .bounds(day, zone)?
            .1
            .checked_add(OUT_AFTER_END_MINUTES.minutes())?,
        None => opened.at.checked_add(UNSCHEDULED_HOURS.hours())?,
    })
}

/// The clock-in that a clock-out would close now.
pub fn still_open(
    punches: &[Punched],
    entries: &[RosterEntry],
    now: Timestamp,
    zone: Zone,
) -> laravel::Result<Option<Punched>> {
    let mut last: Option<&Punched> = None;
    for punch in punches.iter().filter(|punch| punch.review != Review::Rejected) {
        if last.is_none_or(|one| one.at <= punch.at) {
            last = Some(punch);
        }
    }
    let Some(opened) = last.filter(|punch| punch.direction == Direction::In) else {
        return Ok(None);
    };

    Ok((now <= closes_at(opened, entries, zone)?).then_some(*opened))
}

/// Whether this arrival without a shift came after the day had already been worked, in and out.
/// Nobody is taken to still be at such work the next day, so only a tap of that same day may close
/// it by itself; after that it waits for someone to look at it.
pub fn after_the_days_work(opened: &Punched, punches: &[Punched]) -> bool {
    let before = || {
        punches
            .iter()
            .filter(|one| one.work_date == opened.work_date && one.at < opened.at && one.review != Review::Rejected)
    };

    opened.entry_id.is_none()
        && before()
            .filter(|one| one.direction == Direction::In)
            .any(|came| before().any(|left| left.direction == Direction::Out && left.at > came.at))
}

/// What a clock-in now counts for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Shift {
        entry_id: u64,
        work_date: Date,
    },
    Unscheduled {
        work_date: Date,
    },
    /// A shift of today that does not take clock-ins yet.
    TooEarly {
        opens: Timestamp,
    },
}

/// The earliest shift whose window is open and that nobody has clocked in for.
pub fn target_for_in(
    entries: &[RosterEntry],
    punches: &[Punched],
    now: Timestamp,
    zone: Zone,
) -> laravel::Result<Target> {
    let today = zone.date(now);
    let mut open: Option<(Timestamp, Target)> = None;
    let mut next: Option<Timestamp> = None;
    for entry in entries {
        let Some(hours) = entry.hours else { continue };
        let worked = punches.iter().any(|punch| {
            punch.direction == Direction::In && punch.entry_id == Some(entry.id) && punch.review != Review::Rejected
        });
        if worked {
            continue;
        }
        let (start, end) = hours.bounds(entry.work_date, zone)?;
        let opens = start.checked_sub(IN_BEFORE_START_MINUTES.minutes())?;
        if opens <= now && now <= end {
            if open.is_none_or(|(earlier, _)| start < earlier) {
                let target = Target::Shift {
                    entry_id: entry.id,
                    work_date: entry.work_date,
                };
                open = Some((start, target));
            }
        } else if now < opens && entry.work_date == today && next.is_none_or(|earlier| opens < earlier) {
            next = Some(opens);
        }
    }

    Ok(match (open, next) {
        (Some((_, target)), _) => target,
        (None, Some(opens)) => Target::TooEarly { opens },
        (None, None) => Target::Unscheduled { work_date: today },
    })
}

/// One person's days: a session for every rostered entry, and one for every stretch punched
/// without a shift. By day, then by when it starts.
pub fn evaluate(
    entries: &[RosterEntry],
    punches: &[Punched],
    now: Timestamp,
    zone: Zone,
) -> laravel::Result<Vec<Session>> {
    let mut counted: Vec<&Punched> = punches
        .iter()
        .filter(|punch| punch.review != Review::Rejected)
        .collect();
    counted.sort_by_key(|punch| punch.at);

    let mut sessions: Vec<(Option<Timestamp>, Session)> = Vec::new();
    for entry in entries {
        let Some(hours) = entry.hours else {
            sessions.push((None, session(entry.work_date, Some(entry.clone()), SessionStatus::Off)));
            continue;
        };
        let (start, end) = hours.bounds(entry.work_date, zone)?;
        let of_entry = || counted.iter().filter(|punch| punch.entry_id == Some(entry.id));
        let came = of_entry().find(|punch| punch.direction == Direction::In);
        // With no departure on record, a later arrival is one: a machine's logs can reach us out of
        // order, and the first of them was taken for the start.
        let left = of_entry()
            .rfind(|punch| punch.direction == Direction::Out)
            .or_else(|| of_entry().rfind(|punch| came.is_some_and(|came| punch.at > came.at)));
        let status = if of_entry().any(|punch| punch.review == Review::Pending) {
            SessionStatus::InReview
        } else {
            match (came, left) {
                (Some(_), Some(_)) => SessionStatus::Present,
                (Some(opened), None) if now <= closes_at(opened, entries, zone)? => SessionStatus::Working,
                (Some(_), None) => SessionStatus::MissingOut,
                (None, _) if now < end => SessionStatus::Upcoming,
                (None, _) => SessionStatus::Absent,
            }
        };
        let tolerated = start.checked_add(i64::from(hours.tolerance_minutes).minutes())?;
        let mut one = session(entry.work_date, Some(entry.clone()), status);
        one.clock_in = came.map(|punch| punch.at);
        one.clock_out = left.map(|punch| punch.at);
        // Seconds into a minute do not make it one.
        one.late_minutes = one
            .clock_in
            .filter(|at| minutes_between(tolerated, *at) > 0)
            .map_or(0, |at| minutes_between(start, at));
        one.early_minutes = one.clock_out.map_or(0, |at| minutes_between(at, end));
        sessions.push((Some(start), one));
    }

    let mut open: Option<(&Punched, Session)> = None;
    // The last session without a shift that has been left, which a later departure lengthens.
    let mut ended: Option<usize> = None;
    for &punch in counted.iter().filter(|punch| punch.entry_id.is_none()) {
        let closes = open.as_ref().is_some_and(|(opened, _)| {
            punch.direction == Direction::Out
                || (punch.work_date == opened.work_date
                    && punch.at > opened.at
                    && punch.at.as_second() - opened.at.as_second() < UNSCHEDULED_HOURS * 3600)
        });
        if closes && let Some((opened, mut one)) = open.take() {
            one.clock_out = Some(punch.at);
            one.status = left(punch.review == Review::Pending || opened.review == Review::Pending);
            ended = Some(sessions.len());
            sessions.push((one.clock_in, one));
            continue;
        }
        match punch.direction {
            Direction::In => {
                if let Some((_, one)) = open.take() {
                    sessions.push((one.clock_in, one));
                }
                let mut one = session(punch.work_date, None, SessionStatus::Working);
                one.clock_in = Some(punch.at);
                open = Some((punch, one));
                ended = None;
            }
            Direction::Out => {
                let waiting = punch.review == Review::Pending;
                match ended.map(|at| &mut sessions[at].1) {
                    Some(one) if one.work_date == punch.work_date => {
                        one.clock_out = Some(punch.at);
                        one.status = left(waiting || one.status == SessionStatus::InReview);
                    }
                    _ => {
                        let mut one = session(punch.work_date, None, left(waiting));
                        one.clock_out = Some(punch.at);
                        ended = Some(sessions.len());
                        sessions.push((one.clock_out, one));
                    }
                }
            }
        }
    }
    if let Some((opened, mut one)) = open {
        one.status = if opened.review == Review::Pending {
            SessionStatus::InReview
        } else if now <= closes_at(opened, entries, zone)? {
            SessionStatus::Working
        } else {
            SessionStatus::MissingOut
        };
        sessions.push((one.clock_in, one));
    }
    sessions.sort_by_key(|(start, one)| (one.work_date, *start));

    Ok(sessions.into_iter().map(|(_, one)| one).collect())
}

impl Session {
    /// Something on this day is left for someone to look at.
    pub fn is_exception(&self) -> bool {
        matches!(
            self.status,
            SessionStatus::Absent | SessionStatus::MissingOut | SessionStatus::InReview
        )
    }

    /// They came, and nothing about it is still in question.
    pub fn was_present(&self) -> bool {
        self.clock_in.is_some()
            && matches!(
                self.status,
                SessionStatus::Present | SessionStatus::Working | SessionStatus::MissingOut
            )
    }

    /// Due by now, past the tolerance, and not in.
    pub fn overdue(&self, now: Timestamp, zone: Zone) -> laravel::Result<bool> {
        if matches!(self.status, SessionStatus::OnLeave | SessionStatus::Holiday) {
            return Ok(false);
        }
        let Some((day, hours)) = self
            .entry
            .as_ref()
            .and_then(|entry| Some((entry.work_date, entry.hours?)))
        else {
            return Ok(false);
        };
        let due = if self.half_leave == Some(Away::FirstHalf) {
            hours.middle(day, zone)?
        } else {
            hours.bounds(day, zone)?.0
        };
        let tolerated = due.checked_add(i64::from(hours.tolerance_minutes).minutes())?;

        Ok(self.status == SessionStatus::Upcoming && self.clock_in.is_none() && now > tolerated)
    }
}

/// What a session that has been left amounts to.
fn left(waiting: bool) -> SessionStatus {
    if waiting {
        SessionStatus::InReview
    } else {
        SessionStatus::Present
    }
}

fn session(work_date: Date, entry: Option<RosterEntry>, status: SessionStatus) -> Session {
    Session {
        work_date,
        entry,
        clock_in: None,
        clock_out: None,
        status,
        late_minutes: 0,
        early_minutes: 0,
        half_leave: None,
    }
}

/// Whole minutes from one moment to a later one; none when it is not later.
fn minutes_between(from: Timestamp, to: Timestamp) -> u32 {
    u32::try_from((to.as_second() - from.as_second()) / 60).unwrap_or_default()
}

/// Says why nobody was expected, where a day would otherwise read as due or missed. Someone who came
/// anyway keeps what they did. With half a day off, what is due starts or ends at the middle of the
/// shift.
pub fn excuse(
    sessions: &mut [Session],
    on_leave: &[(Date, Away)],
    holidays: &[Date],
    zone: Zone,
) -> laravel::Result<()> {
    for session in sessions {
        let has = |part| on_leave.contains(&(session.work_date, part));
        let (first, second) = (has(Away::FirstHalf), has(Away::SecondHalf));
        let whole = has(Away::Day) || (first && second);
        let missed =
            session.clock_in.is_none() && matches!(session.status, SessionStatus::Upcoming | SessionStatus::Absent);
        if missed && whole {
            session.status = SessionStatus::OnLeave;
        } else if missed && holidays.contains(&session.work_date) {
            session.status = SessionStatus::Holiday;
        } else if !whole && (first || second) {
            let part = if first { Away::FirstHalf } else { Away::SecondHalf };
            halve(session, part, zone)?;
        }
    }

    Ok(())
}

fn halve(session: &mut Session, off: Away, zone: Zone) -> laravel::Result<()> {
    session.half_leave = Some(off);
    let Some((day, hours)) = session
        .entry
        .as_ref()
        .and_then(|entry| Some((entry.work_date, entry.hours?)))
    else {
        return Ok(());
    };
    let middle = hours.middle(day, zone)?;
    if off == Away::FirstHalf {
        let tolerated = middle.checked_add(i64::from(hours.tolerance_minutes).minutes())?;
        session.late_minutes = session
            .clock_in
            .filter(|at| minutes_between(tolerated, *at) > 0)
            .map_or(0, |at| minutes_between(middle, at));
    } else {
        session.early_minutes = session.clock_out.map_or(0, |at| minutes_between(at, middle));
    }

    Ok(())
}
