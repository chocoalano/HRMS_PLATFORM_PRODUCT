//! What each tap of one person on a machine stands for. Nothing here reads or writes.
//!
//! Taps are taken in the order they were made, whatever order they came in. A tap that says whether
//! it is a clock-in or a clock-out is held to the same rules as one from a browser. One that does not
//! is read from the day: the first of a shift is the arrival and every later one a departure.

use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};

use super::day::{IN_BEFORE_START_MINUTES, OUT_AFTER_END_MINUTES, UNSCHEDULED_HOURS};
use super::{
    Correction, Direction, Punch, Punched, Review, RosterEntry, Source, Target, Zone, after_the_days_work, corrected,
    still_open, target_for_in,
};

/// Taps closer together than this are one touch of the machine, made twice.
pub const DEBOUNCE_SECONDS: i64 = 180;

/// Without a roster, how long someone who arrived in the afternoon may work into the next morning.
/// Longer than this, the morning is taken for a new day whose departure was forgotten.
const NIGHT_HOURS: i64 = 13;
/// Nobody starts a new day before this, so a tap earlier than it still closes the day before.
const SMALL_HOURS: i8 = 4;
const NOON: i8 = 12;

#[derive(Clone, Copy, Debug)]
pub struct Tap {
    pub line: usize,
    pub at: Timestamp,
    /// None when the machine does not say.
    pub direction: Option<Direction>,
}

/// What a tap is to be written down as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub direction: Direction,
    pub work_date: Date,
    pub entry_id: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Brought in before.
    Duplicate,
    /// Too soon after another to be a second event.
    Ignored,
    /// Says it is a clock-in while one is open.
    AlreadyIn,
    Take(Placed),
}

/// Judges the taps against what was due and what is already on record. The answers come in the order
/// the taps were made.
pub fn place(
    mut taps: Vec<Tap>,
    entries: &[RosterEntry],
    recorded: &[Punch],
    corrections: &[Correction],
    zone: Zone,
) -> laravel::Result<Vec<(Tap, Verdict)>> {
    taps.sort_by_key(|tap| (tap.at, tap.line));
    let mut verdicts = debounce(&taps, recorded);

    let mut punched = corrected(recorded.iter().map(Punched::from).collect(), corrections);
    let slots = taps
        .iter()
        .map(|tap| slot(tap.at, entries, zone))
        .collect::<laravel::Result<Vec<_>>>()?;

    for at in 0..taps.len() {
        if verdicts[at].is_some() {
            continue;
        }
        let tap = taps[at];
        let verdict = match tap.direction {
            Some(direction) => stated(direction, tap.at, entries, &punched, zone)?,
            None => {
                let alone = slots[at].is_some_and(|entry| {
                    !(at + 1..taps.len()).any(|later| {
                        verdicts[later].is_none() && slots[later].is_some_and(|other| other.id == entry.id)
                    })
                });

                Verdict::Take(match slots[at] {
                    Some(entry) => on_shift(tap.at, entry, alone, &punched, zone)?,
                    None => off_shift(tap.at, &punched, zone)?,
                })
            }
        };
        if let Verdict::Take(placed) = verdict {
            punched.push(Punched {
                direction: placed.direction,
                at: tap.at,
                work_date: placed.work_date,
                entry_id: placed.entry_id,
                review: Review::None,
            });
        }
        verdicts[at] = Some(verdict);
    }

    Ok(taps
        .into_iter()
        .zip(verdicts)
        .filter_map(|(tap, verdict)| verdict.map(|verdict| (tap, verdict)))
        .collect())
}

/// Marks the taps that add nothing: those on record already, and those too close to one that is kept.
/// One that says its direction is only crowded out by another of the same direction. One that does not
/// is also crowded out by a punch made moments before it on a phone or a kiosk.
fn debounce(taps: &[Tap], recorded: &[Punch]) -> Vec<Option<Verdict>> {
    let mut kept: Vec<(Timestamp, Option<Direction>)> = recorded
        .iter()
        .filter(|punch| punch.source == Source::Machine)
        .map(|punch| (punch.received_at, Some(punch.direction)))
        .collect();
    let elsewhere: Vec<Timestamp> = recorded
        .iter()
        .filter(|punch| punch.source != Source::Machine && punch.review != Review::Rejected)
        .map(|punch| punch.received_at)
        .collect();

    taps.iter()
        .map(|tap| {
            if kept.iter().any(|(at, _)| at.as_second() == tap.at.as_second()) {
                return Some(Verdict::Duplicate);
            }
            let crowded = kept.iter().any(|(at, direction)| {
                at.as_second().abs_diff(tap.at.as_second()) <= DEBOUNCE_SECONDS.unsigned_abs()
                    && (tap.direction.is_none() || *direction == tap.direction)
            });
            let echoed = tap.direction.is_none()
                && elsewhere
                    .iter()
                    .any(|at| (0..=DEBOUNCE_SECONDS).contains(&(tap.at.as_second() - at.as_second())));
            if crowded || echoed {
                return Some(Verdict::Ignored);
            }
            kept.push((tap.at, tap.direction));

            None
        })
        .collect()
}

/// The shift whose window holds the moment; between two, the one that starts or ends nearest to it.
fn slot(at: Timestamp, entries: &[RosterEntry], zone: Zone) -> laravel::Result<Option<&RosterEntry>> {
    let mut best: Option<(u64, Timestamp, &RosterEntry)> = None;
    for entry in entries {
        let Some(hours) = entry.hours else { continue };
        let (start, end) = hours.bounds(entry.work_date, zone)?;
        let opens = start.checked_sub(IN_BEFORE_START_MINUTES.minutes())?;
        let closes = end.checked_add(OUT_AFTER_END_MINUTES.minutes())?;
        if at < opens || at > closes {
            continue;
        }
        let away = [start, end]
            .map(|edge| edge.as_second().abs_diff(at.as_second()))
            .into_iter()
            .min()
            .unwrap_or_default();
        if best.is_none_or(|(nearest, begins, _)| (away, start) < (nearest, begins)) {
            best = Some((away, start, entry));
        }
    }

    Ok(best.map(|(_, _, entry)| entry))
}

/// A tap that says what it is, held to the rules of the clock.
fn stated(
    direction: Direction,
    at: Timestamp,
    entries: &[RosterEntry],
    punched: &[Punched],
    zone: Zone,
) -> laravel::Result<Verdict> {
    let until: Vec<Punched> = punched.iter().filter(|one| one.at <= at).copied().collect();
    let open = still_open(&until, entries, at, zone)?;
    let day = zone.date(at);
    let (entry_id, work_date) = match (direction, open) {
        (Direction::In, Some(_)) => return Ok(Verdict::AlreadyIn),
        (Direction::Out, Some(opened)) => (opened.entry_id, opened.work_date),
        // Leaving with no arrival is kept for someone to look at rather than lost.
        (Direction::Out, None) => {
            let entry = entries
                .iter()
                .find(|entry| entry.work_date == day && entry.hours.is_some());

            (entry.map(|entry| entry.id), day)
        }
        (Direction::In, None) => match target_for_in(entries, punched, at, zone)? {
            Target::Shift { entry_id, work_date } => (Some(entry_id), work_date),
            Target::Unscheduled { work_date } => (None, work_date),
            Target::TooEarly { .. } => (None, day),
        },
    };

    Ok(Verdict::Take(Placed {
        direction,
        work_date,
        entry_id,
    }))
}

/// The first tap of a shift is the arrival and the rest are departures, so the last one wins. A tap
/// that stands alone past the middle of the shift is a departure whose arrival was not recorded.
fn on_shift(
    at: Timestamp,
    entry: &RosterEntry,
    alone: bool,
    punched: &[Punched],
    zone: Zone,
) -> laravel::Result<Placed> {
    let of_entry = || {
        punched
            .iter()
            .filter(|one| one.entry_id == Some(entry.id) && one.review != Review::Rejected)
    };
    let came = of_entry()
        .filter(|one| one.direction == Direction::In)
        .map(|one| one.at)
        .min();
    let left = of_entry()
        .filter(|one| one.direction == Direction::Out)
        .map(|one| one.at)
        .max();
    let departure = match (came, left, entry.hours) {
        (Some(came), _, _) => at > came,
        (None, Some(left), _) => at > left,
        (None, None, Some(hours)) => alone && at > hours.middle(entry.work_date, zone)?,
        (None, None, None) => false,
    };

    Ok(Placed {
        direction: if departure { Direction::Out } else { Direction::In },
        work_date: entry.work_date,
        entry_id: Some(entry.id),
    })
}

/// Without a shift the day is the calendar's, except for work that runs past midnight.
fn off_shift(at: Timestamp, punched: &[Punched], zone: Zone) -> laravel::Result<Placed> {
    let day = zone.date(at);
    let came = punched
        .iter()
        .filter(|one| {
            one.entry_id.is_none()
                && one.work_date == day
                && one.direction == Direction::In
                && one.review != Review::Rejected
        })
        .map(|one| one.at)
        .min();
    if came.is_none_or(|came| at < came)
        && let Some(opened) = still_at_work(at, punched, zone)?
    {
        return Ok(Placed {
            direction: Direction::Out,
            work_date: opened.work_date,
            entry_id: opened.entry_id,
        });
    }

    Ok(Placed {
        direction: if came.is_some_and(|came| at > came) {
            Direction::Out
        } else {
            Direction::In
        },
        work_date: day,
        entry_id: None,
    })
}

/// Yesterday's arrival that this tap, after midnight, is the departure for.
fn still_at_work(at: Timestamp, punched: &[Punched], zone: Zone) -> laravel::Result<Option<Punched>> {
    let yesterday = zone.date(at).yesterday()?;
    let counted = || {
        punched
            .iter()
            .filter(|one| one.review != Review::Rejected && one.at < at)
    };
    let Some(opened) = counted()
        .filter(|one| one.direction == Direction::In && one.work_date == yesterday)
        .max_by_key(|one| one.at)
    else {
        return Ok(None);
    };
    let closed = counted().any(|one| one.at > opened.at);
    let hour = zone.local(at).hour();
    let worked = at.as_second() - opened.at.as_second();
    let within = |hours: i64| worked <= hours * 3600;
    let night = hour < SMALL_HOURS && within(UNSCHEDULED_HOURS)
        || hour < NOON && zone.local(opened.at).hour() >= NOON && within(NIGHT_HOURS);

    Ok((!closed && night && !after_the_days_work(opened, punched)).then_some(*opened))
}

/// What needs looking at once the taps are placed: whether each new one waits for review, and which
/// that were waiting on their own no longer do, now that the other half is there.
///
/// An arrival on a shift never waits: a missing departure shows as such. A departure with no arrival
/// waits, and so does anything without a shift until there is both an arrival and a departure.
pub fn reviews(recorded: &[Punch], placed: &[(Timestamp, Placed)]) -> (Vec<Review>, Vec<u64>) {
    let paired = |work_date: Date, entry_id: Option<u64>| {
        let all: Vec<(Direction, Timestamp)> = recorded
            .iter()
            .filter(|one| {
                one.work_date == work_date && one.roster_entry_id == entry_id && one.review != Review::Rejected
            })
            .map(|one| (one.direction, one.received_at))
            .chain(
                placed
                    .iter()
                    .filter(|(_, one)| one.work_date == work_date && one.entry_id == entry_id)
                    .map(|(at, one)| (one.direction, *at)),
            )
            .collect();

        all.iter()
            .any(|(direction, came)| *direction == Direction::In && all.iter().any(|(_, at)| at > came))
    };

    let new = placed
        .iter()
        .map(|(_, one)| {
            let arrival_on_shift = one.entry_id.is_some() && one.direction == Direction::In;
            if arrival_on_shift || paired(one.work_date, one.entry_id) {
                Review::None
            } else {
                Review::Pending
            }
        })
        .collect();
    let released = recorded
        .iter()
        .filter(|one| one.source == Source::Machine && one.review == Review::Pending)
        .filter(|one| {
            placed
                .iter()
                .any(|(_, new)| new.work_date == one.work_date && new.entry_id == one.roster_entry_id)
        })
        .filter(|one| paired(one.work_date, one.roster_entry_id))
        .map(|one| one.id)
        .collect();

    (new, released)
}
