//! A request to set a day's times right. Once approved it is what the day is read from.

use laravel::prelude::Enum;
use laravel::time::civil::{Date, DateTime, Time};
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};

use super::{Direction, Punched, Review, RosterEntry, Zone};

/// How far back a day may still be put right.
pub const CORRECTION_DAYS: i64 = 31;

/// Beyond this from arriving, an earlier clock time is a mistake rather than the next morning.
const LONGEST_HOURS: i64 = 18;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CorrectionStatus {
    Pending,
    Approved,
    Rejected,
    Withdrawn,
}

#[derive(Clone, Debug)]
pub struct Correction {
    /// 0 until it is kept.
    pub id: u64,
    pub employee_id: u64,
    pub work_date: Date,
    pub roster_entry_id: Option<u64>,
    pub clock_in: Option<Timestamp>,
    pub clock_out: Option<Timestamp>,
    pub reason: String,
    pub evidence_path: Option<String>,
    pub evidence_name: Option<String>,
    pub status: CorrectionStatus,
    pub requested_by_sub: String,
    pub decided_at: Option<Timestamp>,
    pub note: Option<String>,
}

/// The punches as they count once the approved corrections are applied, earliest decided first.
/// A punch still waiting to be looked at stays, so that the day keeps saying so.
pub fn corrected(mut punches: Vec<Punched>, corrections: &[Correction]) -> Vec<Punched> {
    let mut approved: Vec<&Correction> = corrections
        .iter()
        .filter(|one| one.status == CorrectionStatus::Approved)
        .collect();
    approved.sort_by_key(|one| (one.decided_at, one.id));
    for one in approved {
        for (direction, at) in [(Direction::In, one.clock_in), (Direction::Out, one.clock_out)] {
            let Some(at) = at else { continue };
            punches.retain(|punch| {
                punch.work_date != one.work_date
                    || punch.entry_id != one.roster_entry_id
                    || punch.direction != direction
                    || punch.review == Review::Pending
            });
            punches.push(Punched {
                direction,
                at,
                work_date: one.work_date,
                entry_id: one.roster_entry_id,
                review: Review::Approved,
            });
        }
    }

    punches
}

/// The moments two clock times of one work date stand for. A shift that runs past midnight puts
/// its morning hours on the next day, as does leaving at or before the time of arriving, which is
/// the one asked for or else the one already `recorded`.
pub fn correction_times(
    work_date: Date,
    entry: Option<&RosterEntry>,
    clock_in: Option<u16>,
    clock_out: Option<u16>,
    zone: Zone,
    recorded: Option<Timestamp>,
) -> laravel::Result<(Option<Timestamp>, Option<Timestamp>)> {
    let hours = entry.and_then(|entry| entry.hours);
    let next = work_date.checked_add(1.day())?;
    let at = |day: Date, minute: u16| -> laravel::Result<Timestamp> {
        let time = Time::new((minute / 60).try_into()?, (minute % 60).try_into()?, 0, 0)?;
        let local: DateTime = day.to_datetime(time);

        zone.instant(local)
    };
    let came = clock_in
        .map(|minute| {
            // Past midnight on a night shift: too early to be its evening start.
            let late = hours.is_some_and(|hours| hours.overnight() && minute + 120 < hours.start_minute);

            at(if late { next } else { work_date }, minute)
        })
        .transpose()?;
    let left = clock_out
        .map(|minute| {
            let same = at(work_date, minute)?;
            let Some(arrived) = came.or(recorded) else {
                let early = hours.is_some_and(|hours| minute < hours.start_minute);

                return if early { at(next, minute) } else { Ok(same) };
            };
            if same > arrived {
                return Ok(same);
            }
            let rolled = at(next, minute)?;

            Ok(if rolled <= arrived.checked_add(LONGEST_HOURS.hours())? {
                rolled
            } else {
                same
            })
        })
        .transpose()?;

    Ok((came, left))
}
