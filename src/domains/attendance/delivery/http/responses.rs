//! What attendance's pages are given.

use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::Serialize;

use crate::domains::attendance::holder;
use crate::domains::attendance::kiosk_punch::Tapped;
use crate::domains::attendance::machine_punches::Taken;
use crate::domains::attendance::report_attendance::{BranchRecap, Coverage, Line, Mine, Recap};
use crate::domains::attendance::swap_shifts::{Listed, Offer};
use crate::domains::attendance::{
    AccessPoint, Assignment, Away, Correction, CorrectionStatus, Direction, FaceEvidence, FacePolicy, FaceStatus,
    Holiday, Hours, Kiosk, LogMapping, LogProfile, Machine, MachinePin, NetworkRule, Punch, ReadingFault, Review,
    RosterEntry, Session, SessionStatus, Shift, Site, Source, StoredFace, SwapStatus, Zone, clock_of,
};
use crate::domains::organization::{Branch, Person};

#[derive(Serialize)]
pub struct SiteView {
    pub id: u64,
    pub name: String,
    pub branch_id: Option<u64>,
    pub latitude: f64,
    pub longitude: f64,
    pub radius_m: u32,
    pub zone: Zone,
    pub allowed_networks: String,
    pub wifi: Vec<AccessPoint>,
    pub network_rule: NetworkRule,
}

impl From<Site> for SiteView {
    fn from(site: Site) -> Self {
        Self {
            id: site.id,
            name: site.details.name,
            branch_id: site.details.branch_id,
            latitude: site.details.point.latitude,
            longitude: site.details.point.longitude,
            radius_m: site.details.radius_m,
            zone: site.details.zone,
            allowed_networks: site.details.network.addresses,
            wifi: site.details.network.wifi,
            network_rule: site.details.network.rule,
        }
    }
}

#[derive(Serialize)]
pub struct AssignmentView {
    pub id: u64,
    pub employee_id: u64,
    pub employee: String,
    pub number: String,
    pub site_id: u64,
    pub flexible: bool,
    pub starts_on: String,
    pub ends_on: Option<String>,
}

impl AssignmentView {
    /// Those of people still here, by their number.
    pub fn list(assignments: Vec<Assignment>, people: &[Person]) -> Vec<Self> {
        let mut views: Vec<Self> = assignments
            .into_iter()
            .filter_map(|one| {
                let person = people
                    .iter()
                    .find(|person| person.id == one.employee_id && !person.has_left)?;

                Some(Self {
                    id: one.id,
                    employee_id: one.employee_id,
                    employee: person.name.clone(),
                    number: person.number.clone(),
                    site_id: one.site_id,
                    flexible: one.flexible,
                    starts_on: one.starts_on.to_string(),
                    ends_on: one.ends_on.map(|day| day.to_string()),
                })
            })
            .collect();
        views.sort_by(|a, b| (&a.number, a.site_id).cmp(&(&b.number, b.site_id)));

        views
    }
}

/// Someone to choose, named and nothing more.
#[derive(Serialize)]
pub struct PersonChoice {
    pub id: u64,
    pub number: String,
    pub name: String,
}

impl PersonChoice {
    pub fn here(people: &[Person]) -> Vec<Self> {
        people
            .iter()
            .filter(|person| !person.has_left)
            .map(|person| Self {
                id: person.id,
                number: person.number.clone(),
                name: person.name.clone(),
            })
            .collect()
    }
}

#[derive(Serialize)]
pub struct BranchChoice {
    pub id: u64,
    pub label: String,
}

impl From<Branch> for BranchChoice {
    fn from(branch: Branch) -> Self {
        Self {
            id: branch.id,
            label: format!("{} · {}", branch.company, branch.name),
        }
    }
}

#[derive(Serialize)]
pub struct ShiftView {
    pub id: u64,
    pub code: String,
    pub name: String,
    pub starts: String,
    pub ends: String,
    pub break_minutes: u16,
    pub tolerance_minutes: u16,
    pub overnight: bool,
}

impl From<Shift> for ShiftView {
    fn from(shift: Shift) -> Self {
        let hours = shift.details.hours;

        Self {
            id: shift.id,
            code: shift.details.code,
            name: shift.details.name,
            starts: clock_of(hours.start_minute),
            ends: clock_of(hours.end_minute),
            break_minutes: hours.break_minutes,
            tolerance_minutes: hours.tolerance_minutes,
            overnight: hours.overnight(),
        }
    }
}

#[derive(Serialize)]
pub struct EntryView {
    pub id: u64,
    pub employee_id: u64,
    pub date: String,
    pub day_off: bool,
    pub label: String,
}

impl EntryView {
    /// The shift's name comes from the template, the hours from what the day was made with.
    pub fn of(entry: &RosterEntry, shifts: &[Shift]) -> Self {
        let label = match entry.hours {
            None => "Libur".to_owned(),
            Some(hours) => shift_label(entry.shift_id, hours, shifts),
        };

        Self {
            id: entry.id,
            employee_id: entry.employee_id,
            date: entry.work_date.to_string(),
            day_off: entry.hours.is_none(),
            label,
        }
    }
}

/// `None` for a day off.
pub fn entry_label(entry: &RosterEntry, shifts: &[Shift]) -> Option<String> {
    entry.hours.map(|hours| shift_label(entry.shift_id, hours, shifts))
}

/// A shift of one day, to choose between when there is more than one.
#[derive(Serialize)]
pub struct ShiftChoice {
    pub id: u64,
    pub date: String,
    pub label: String,
}

impl ShiftChoice {
    pub fn of(entry: &RosterEntry, shifts: &[Shift]) -> Self {
        Self {
            id: entry.id,
            date: entry.work_date.to_string(),
            label: entry_label(entry, shifts).unwrap_or_default(),
        }
    }
}

/// The shift's name comes from the template, the hours from what the day was made with.
fn shift_label(shift_id: Option<u64>, hours: Hours, shifts: &[Shift]) -> String {
    let name = shifts
        .iter()
        .find(|shift| Some(shift.id) == shift_id)
        .map_or("Shift", |shift| shift.details.name.as_str());

    format!("{name} {}–{}", clock_of(hours.start_minute), clock_of(hours.end_minute))
}

/// A day as its person reads it, with times as the clocks at their site show them.
#[derive(Serialize)]
pub struct SessionView {
    pub date: String,
    /// The shift it counts for, or nothing.
    pub shift: Option<String>,
    pub day_off: bool,
    pub clock_in: Option<String>,
    pub clock_out: Option<String>,
    pub status: SessionStatus,
    pub late_minutes: u32,
    pub early_minutes: u32,
    pub half_leave: Option<Away>,
}

impl SessionView {
    pub fn of(session: &Session, shifts: &[Shift], zone: Zone) -> Self {
        let entry = session.entry.as_ref();
        let time = |at: Option<Timestamp>| at.map(|at| zone.local(at).strftime("%H:%M").to_string());

        Self {
            date: session.work_date.to_string(),
            shift: entry.and_then(|entry| Some(shift_label(entry.shift_id, entry.hours?, shifts))),
            day_off: session.status == SessionStatus::Off,
            clock_in: time(session.clock_in),
            clock_out: time(session.clock_out),
            status: session.status,
            late_minutes: session.late_minutes,
            early_minutes: session.early_minutes,
            half_leave: session.half_leave,
        }
    }
}

#[derive(Serialize)]
pub struct PlaceView {
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
    pub radius_m: u32,
    pub flexible: bool,
}

impl From<(Site, bool)> for PlaceView {
    fn from((site, flexible): (Site, bool)) -> Self {
        Self {
            name: site.details.name,
            latitude: site.details.point.latitude,
            longitude: site.details.point.longitude,
            radius_m: site.details.radius_m,
            flexible,
        }
    }
}

/// Someone's own attendance: where and when they are due, what happened, and what they asked to be
/// put right.
#[derive(Serialize)]
pub struct MyAttendanceView {
    pub linked: bool,
    pub date: String,
    /// Which of the two the next punch is.
    pub next: Direction,
    pub places: Vec<PlaceView>,
    pub today: Vec<SessionView>,
    pub history: Vec<SessionView>,
    pub upcoming: Vec<SessionView>,
    /// The days with a shift that a correction may name.
    pub shifts: Vec<ShiftChoice>,
    pub corrections: Vec<CorrectionView>,
}

impl From<Mine> for MyAttendanceView {
    fn from(mine: Mine) -> Self {
        let views = |wanted: &dyn Fn(Date) -> bool| {
            mine.sessions
                .iter()
                .filter(|session| wanted(session.work_date))
                .map(|session| SessionView::of(session, &mine.shifts, mine.zone))
                .collect::<Vec<_>>()
        };
        let today = views(&|day| day == mine.today);
        let mut history = views(&|day| day <= mine.today);
        history.reverse();
        let upcoming = views(&|day| day > mine.today);
        let shifts = mine
            .correctable
            .iter()
            .map(|entry| ShiftChoice::of(entry, &mine.shifts))
            .collect();
        let name = mine
            .person
            .as_ref()
            .map_or_else(String::new, |person| person.name.clone());

        Self {
            linked: mine.person.is_some(),
            date: mine.today.to_string(),
            next: mine.next,
            places: mine.places.into_iter().map(PlaceView::from).collect(),
            today,
            history,
            upcoming,
            shifts,
            corrections: mine
                .corrections
                .into_iter()
                .map(|one| CorrectionView::of(one, name.clone(), None, mine.zone))
                .collect(),
        }
    }
}

/// What a shift change may be made of, and the changes someone has a part in.
#[derive(Serialize)]
pub struct SwapBoardView {
    pub can_ask: bool,
    pub mine: Vec<ShiftOfferView>,
    pub theirs: Vec<ShiftOfferView>,
    pub swaps: Vec<SwapView>,
}

/// What of attendance waits for one person's answer.
#[derive(Serialize)]
pub struct WaitingRequestsView {
    pub corrections: Vec<CorrectionView>,
    pub shift_swaps: Vec<SwapView>,
    pub punches: Vec<FlaggedPunchView>,
}

/// A moment as the clocks in the zone show it, with its day.
fn stamp(at: Timestamp, zone: Zone) -> String {
    zone.local(at).strftime("%Y-%m-%d %H:%M").to_string()
}

#[derive(Serialize)]
pub struct CorrectionView {
    pub id: u64,
    pub employee: String,
    pub date: String,
    pub shift: Option<String>,
    pub clock_in: Option<String>,
    pub clock_out: Option<String>,
    pub reason: String,
    pub evidence: Option<String>,
    pub status: CorrectionStatus,
    pub note: Option<String>,
}

impl CorrectionView {
    pub fn of(correction: Correction, employee: String, shift: Option<String>, zone: Zone) -> Self {
        let time = |at: Option<Timestamp>| at.map(|at| zone.local(at).strftime("%H:%M").to_string());

        Self {
            id: correction.id,
            employee,
            date: correction.work_date.to_string(),
            shift,
            clock_in: time(correction.clock_in),
            clock_out: time(correction.clock_out),
            reason: correction.reason,
            evidence: correction.evidence_name,
            status: correction.status,
            note: correction.note,
        }
    }
}

#[derive(Serialize)]
pub struct FlaggedPunchView {
    pub id: u64,
    pub employee: String,
    pub direction: Direction,
    pub at: String,
    pub site: String,
    pub distance_m: u32,
    pub outside: bool,
    pub unscheduled: bool,
    pub low_accuracy: bool,
    pub mocked: bool,
    /// Made at a kiosk, and what came of the face there.
    pub at_kiosk: bool,
    pub face: Option<FaceView>,
    /// Sent from none of the networks listed for the site.
    pub off_network: bool,
    pub ip: Option<String>,
    pub wifi: Option<String>,
    pub reason: Option<String>,
    pub selfie: bool,
    /// When one kept offline reached the server.
    pub offline_sent: Option<String>,
}

impl FlaggedPunchView {
    pub fn of(punch: Punch, employee: String, site: Option<&Site>) -> Self {
        let zone = site.map_or(Zone::fallback(), |site| site.details.zone);

        Self {
            id: punch.id,
            employee,
            direction: punch.direction,
            at: stamp(punch.received_at, zone),
            site: site.map_or_else(String::new, |site| site.details.name.clone()),
            distance_m: punch.distance_m,
            outside: punch.outside,
            unscheduled: punch.unscheduled,
            low_accuracy: punch.low_accuracy,
            mocked: punch.mocked,
            at_kiosk: punch.source == Source::Kiosk,
            face: punch.face.filter(|face| face.status.needs_review()).map(FaceView::from),
            off_network: punch.on_network == Some(false),
            ip: punch.connection.ip.map(|ip| ip.to_string()),
            wifi: match (punch.connection.ssid, punch.connection.bssid) {
                (Some(ssid), Some(bssid)) => Some(format!("{ssid} ({bssid})")),
                (ssid, bssid) => ssid.or(bssid),
            },
            reason: punch.reason,
            selfie: punch.selfie_path.is_some(),
            offline_sent: (punch.source == Source::Offline).then(|| stamp(punch.arrived_at, zone)),
        }
    }
}

/// What a punch says of the face it was made with.
#[derive(Serialize)]
pub struct FaceView {
    pub status: FaceStatus,
    pub words: &'static str,
    pub similarity: Option<f64>,
}

impl From<FaceEvidence> for FaceView {
    fn from(face: FaceEvidence) -> Self {
        Self {
            status: face.status,
            words: face.status.words(),
            similarity: face.similarity.map(|score| (score * 100.0).round() / 100.0),
        }
    }
}

#[derive(Serialize)]
pub struct KioskView {
    pub id: u64,
    pub name: String,
    pub site_id: u64,
    pub face_policy: FacePolicy,
    pub last_seen: Option<String>,
}

impl KioskView {
    /// Those still in use. The token is never kept, so there is none to show.
    pub fn list(kiosks: Vec<Kiosk>) -> Vec<Self> {
        kiosks
            .into_iter()
            .filter(|kiosk| !kiosk.archived)
            .map(|kiosk| Self {
                id: kiosk.id,
                name: kiosk.name,
                site_id: kiosk.site_id,
                face_policy: kiosk.face_policy,
                last_seen: kiosk.last_seen_at.map(|at| stamp(at, Zone::fallback())),
            })
            .collect()
    }
}

/// Whose face is kept, and since when. What was kept stays behind.
#[derive(Serialize)]
pub struct EnrolledFaceView {
    pub employee_id: u64,
    pub employee: String,
    pub number: String,
    pub provider: String,
    pub enrolled_at: String,
}

impl EnrolledFaceView {
    pub fn list(faces: Vec<StoredFace>, people: &[Person]) -> Vec<Self> {
        faces
            .into_iter()
            .filter_map(|face| {
                let person = people
                    .iter()
                    .find(|person| person.id == face.employee_id && !person.has_left)?;

                Some(Self {
                    employee_id: face.employee_id,
                    employee: person.name.clone(),
                    number: person.number.clone(),
                    provider: face.provider,
                    enrolled_at: stamp(face.enrolled_at, Zone::fallback()),
                })
            })
            .collect()
    }
}

/// What a kiosk is told after a tap.
#[derive(Serialize)]
pub struct KioskPunchView {
    pub id: u64,
    pub direction: Direction,
    pub received_at: String,
    pub work_date: String,
    pub review: Review,
    pub employee: KioskPerson,
    pub face: Option<FaceView>,
}

#[derive(Serialize)]
pub struct KioskPerson {
    pub name: String,
    pub number: String,
}

impl From<Tapped> for KioskPunchView {
    fn from(tapped: Tapped) -> Self {
        let Tapped { punch, person } = tapped;

        Self {
            id: punch.id,
            direction: punch.direction,
            received_at: punch.received_at.to_string(),
            work_date: punch.work_date.to_string(),
            review: punch.review,
            employee: KioskPerson {
                name: person.name,
                number: person.number,
            },
            face: punch.face.map(FaceView::from),
        }
    }
}

/// One person's session in a report.
#[derive(Serialize)]
pub struct ReportRow {
    pub employee_id: u64,
    pub name: String,
    pub department: Option<String>,
    /// How many days ago.
    pub age_days: i32,
    pub overdue: bool,
    #[serde(flatten)]
    pub session: SessionView,
}

impl ReportRow {
    pub fn of(line: &Line, shifts: &[Shift], now: Timestamp, today: Date) -> laravel::Result<Self> {
        Ok(Self {
            employee_id: line.person.id,
            name: line.person.name.clone(),
            department: line.person.department.clone(),
            age_days: line.session.work_date.until(today)?.get_days(),
            overdue: line.session.overdue(now, line.zone)?,
            session: SessionView::of(&line.session, shifts, line.zone),
        })
    }
}

#[derive(Serialize)]
pub struct RecapView {
    pub name: String,
    pub number: String,
    pub department: Option<String>,
    pub days_present: u32,
    pub late_days: u32,
    pub late_minutes: u32,
    pub early_minutes: u32,
    pub exceptions: u32,
}

impl From<Recap> for RecapView {
    fn from(one: Recap) -> Self {
        Self {
            name: one.person.name,
            number: one.person.number,
            department: one.person.department,
            days_present: one.days_present,
            late_days: one.late_days,
            late_minutes: one.late_minutes,
            early_minutes: one.early_minutes,
            exceptions: one.exceptions,
        }
    }
}

/// A punch as another system is told of it.
#[derive(Serialize)]
pub struct ApiPunchView {
    pub id: u64,
    pub direction: Direction,
    pub received_at: String,
    pub work_date: String,
    pub distance_m: u32,
    pub outside: bool,
    pub unscheduled: bool,
    pub low_accuracy: bool,
    /// Null when nothing was asked of the network.
    pub on_network: Option<bool>,
    /// `pending` until someone has looked at it, when there is something to look at.
    pub review: Review,
}

impl From<Punch> for ApiPunchView {
    fn from(punch: Punch) -> Self {
        Self {
            id: punch.id,
            direction: punch.direction,
            received_at: punch.received_at.to_string(),
            work_date: punch.work_date.to_string(),
            distance_m: punch.distance_m,
            outside: punch.outside,
            unscheduled: punch.unscheduled,
            low_accuracy: punch.low_accuracy,
            on_network: punch.on_network,
            review: punch.review,
        }
    }
}

/// A correction as another system is told of it.
#[derive(Serialize)]
pub struct ApiCorrectionView {
    pub id: u64,
    pub work_date: String,
    pub status: CorrectionStatus,
}

impl From<Correction> for ApiCorrectionView {
    fn from(correction: Correction) -> Self {
        Self {
            id: correction.id,
            work_date: correction.work_date.to_string(),
            status: correction.status,
        }
    }
}

#[derive(Serialize)]
pub struct HolidayView {
    pub id: u64,
    pub day: String,
    pub name: String,
}

impl From<Holiday> for HolidayView {
    fn from(holiday: Holiday) -> Self {
        Self {
            id: holiday.id,
            day: holiday.day.to_string(),
            name: holiday.name,
        }
    }
}

/// A shift someone could put up or ask for.
#[derive(Serialize)]
pub struct ShiftOfferView {
    pub id: u64,
    pub name: String,
    pub date: String,
    pub label: String,
}

impl ShiftOfferView {
    pub fn of(offer: Offer, shifts: &[Shift]) -> Self {
        Self {
            id: offer.entry.id,
            name: offer.name,
            date: offer.entry.work_date.to_string(),
            label: entry_label(&offer.entry, shifts).unwrap_or_default(),
        }
    }
}

#[derive(Serialize)]
pub struct SwapView {
    pub id: u64,
    pub status: SwapStatus,
    pub requester: String,
    pub colleague: String,
    pub requester_date: String,
    pub requester_shift: Option<String>,
    pub colleague_date: String,
    pub colleague_shift: Option<String>,
    pub reason: String,
    pub note: Option<String>,
    pub lapsed: bool,
    pub can_answer: bool,
    pub can_cancel: bool,
}

impl SwapView {
    pub fn of(listed: Listed, shifts: &[Shift], can_answer: bool, can_cancel: bool) -> Self {
        let label = |entry: &Option<RosterEntry>| entry.as_ref().and_then(|entry| entry_label(entry, shifts));

        Self {
            id: listed.swap.id,
            status: listed.swap.status,
            requester_date: listed.swap.requester.date.to_string(),
            requester_shift: label(&listed.requester_entry),
            colleague_date: listed.swap.colleague.date.to_string(),
            colleague_shift: label(&listed.colleague_entry),
            requester: listed.requester,
            colleague: listed.colleague,
            reason: listed.swap.reason,
            note: listed.swap.note,
            lapsed: listed.lapsed,
            can_answer,
            can_cancel,
        }
    }
}

#[derive(Serialize)]
pub struct MachineView {
    pub id: u64,
    pub name: String,
    pub site_id: u64,
    pub last_seen: Option<String>,
    /// Set for a machine that sends on its own.
    pub serial_number: Option<String>,
    pub allowed_networks: String,
    pub reads_status: bool,
    /// Numbers it sent that are still nobody's.
    pub unknown_pins: Vec<String>,
}

impl MachineView {
    /// Those still in use. The secret stays behind.
    pub fn list(machines: Vec<Machine>, pins: &[MachinePin]) -> Vec<Self> {
        machines
            .into_iter()
            .filter(|machine| !machine.archived)
            .map(|machine| {
                let push = machine.push;
                let unknown = push
                    .as_ref()
                    .map(|push| push.unknown_pins.as_slice())
                    .unwrap_or_default();

                Self {
                    id: machine.id,
                    name: machine.name,
                    site_id: machine.site_id,
                    last_seen: machine.last_seen_at.map(|at| stamp(at, Zone::fallback())),
                    unknown_pins: unknown
                        .iter()
                        .filter(|pin| holder(pins, pin).is_none())
                        .cloned()
                        .collect(),
                    allowed_networks: push.as_ref().map(|push| push.networks.clone()).unwrap_or_default(),
                    reads_status: push.as_ref().is_some_and(|push| push.reads_status),
                    serial_number: push.map(|push| push.serial),
                }
            })
            .collect()
    }
}

#[derive(Serialize)]
pub struct PinView {
    pub employee_id: u64,
    pub employee: String,
    pub pin: String,
}

impl PinView {
    pub fn list(pins: Vec<MachinePin>, people: &[Person]) -> Vec<Self> {
        pins.into_iter()
            .filter_map(|one| {
                let person = people.iter().find(|person| person.id == one.employee_id)?;

                Some(Self {
                    employee_id: one.employee_id,
                    employee: person.name.clone(),
                    pin: one.pin,
                })
            })
            .collect()
    }
}

#[derive(Serialize)]
pub struct LogProfileView {
    pub id: u64,
    pub name: String,
    pub mapping: LogMapping,
}

impl From<LogProfile> for LogProfileView {
    fn from(profile: LogProfile) -> Self {
        Self {
            id: profile.id,
            name: profile.name,
            mapping: profile.mapping,
        }
    }
}

#[derive(Serialize)]
pub struct RejectedLine {
    pub line: usize,
    pub reason: &'static str,
}

/// What became of the lines brought in from a machine.
#[derive(Serialize)]
pub struct TakenView {
    pub accepted: u32,
    pub duplicate: u32,
    pub ignored: u32,
    pub rejected: Vec<RejectedLine>,
}

impl From<Taken> for TakenView {
    fn from(taken: Taken) -> Self {
        Self {
            accepted: taken.accepted,
            duplicate: taken.duplicate,
            ignored: taken.ignored,
            rejected: taken
                .rejected
                .into_iter()
                .map(|(line, fault)| RejectedLine {
                    line,
                    reason: match fault {
                        ReadingFault::Unreadable => "Baris tidak terbaca",
                        ReadingFault::UnknownPin => "PIN belum dikenal",
                        ReadingFault::Future => "Waktunya belum terjadi",
                        ReadingFault::TooOld => "Lebih lama dari 62 hari",
                        ReadingFault::AlreadyIn => "Sudah absen masuk",
                    },
                })
                .collect(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CoverageView {
    pub date: String,
    pub people: u32,
    pub scheduled: u32,
    pub off: u32,
    pub unscheduled: u32,
}

impl From<Coverage> for CoverageView {
    fn from(one: Coverage) -> Self {
        Self {
            date: one.date.to_string(),
            people: one.people,
            scheduled: one.scheduled,
            off: one.off,
            unscheduled: one.unscheduled,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct BranchView {
    pub branch: String,
    pub people: u32,
    pub due: u32,
    pub present: u32,
    pub late: u32,
    pub late_minutes: u32,
    pub absent: u32,
    pub rate: u32,
}

impl From<BranchRecap> for BranchView {
    fn from(one: BranchRecap) -> Self {
        Self {
            branch: one.branch,
            people: one.people,
            due: one.due,
            present: one.present,
            late: one.late,
            late_minutes: one.late_minutes,
            absent: one.absent,
            rate: one.rate,
        }
    }
}
