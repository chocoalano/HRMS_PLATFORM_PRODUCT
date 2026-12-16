//! Exchanging shifts: one person asks, the colleague agrees, and only then whoever decides for the
//! asker moves them on the roster.

use laravel::db;
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use serde_json::json;

use super::manage_roster::worked;
use super::review_requests::{tell_deciders, towards, zone_on};
use crate::domains::attendance::application::ports::{Journal, Outreach, Ports, TimeOff};
use crate::domains::attendance::domain::repositories::{RosterRepository, SiteRepository, SwapRepository};
use crate::domains::attendance::domain::{
    Assignment, AuditAction, AuditEntry, Away, Reviewer, RosterEntry, Shift, Site, Swap, SwapRefusal, SwapSide,
    SwapStatus, may_decide,
};
use crate::domains::organization::{People as _, Person, Ports as _, manage_delegations, manage_reporting};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

/// How far ahead a shift may be offered or asked for.
const AHEAD_DAYS: i64 = 31;

pub type Changed = laravel::Result<Result<(), SwapRefusal>>;

pub struct Offer {
    pub entry: RosterEntry,
    pub name: String,
}

/// A swap with what the two shifts look like now, and what may still be done with it.
pub struct Listed {
    pub swap: Swap,
    pub requester: String,
    pub colleague: String,
    pub requester_entry: Option<RosterEntry>,
    pub colleague_entry: Option<RosterEntry>,
    /// Still open, but one of the shifts has begun or is no longer whose it was.
    pub lapsed: bool,
}

/// One person's own page: what they could put up, what they could ask for, and their swaps.
#[derive(Default)]
pub struct Board {
    pub mine: Vec<Offer>,
    pub theirs: Vec<Offer>,
    pub swaps: Vec<(Listed, bool, bool)>,
    pub shifts: Vec<Shift>,
    /// Whether the account has an employee record with a department to swap within.
    pub can_ask: bool,
}

/// Where the clocks are, read once for the many shifts looked at.
struct Clocks {
    sites: Vec<Site>,
    assigned: Vec<Assignment>,
}

impl Clocks {
    async fn read(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Self> {
        Ok(Self {
            sites: ports.sites().sites(scope).await?,
            assigned: ports.sites().assignments(scope).await?,
        })
    }

    /// Whether it is a shift that has not begun.
    fn ahead(&self, entry: &RosterEntry) -> laravel::Result<bool> {
        let Some(hours) = entry.hours else { return Ok(false) };
        let zone = zone_on(&self.sites, &self.assigned, entry.employee_id, entry.work_date);

        Ok(hours.bounds(entry.work_date, zone)?.0 > laravel::now().timestamp())
    }
}

/// The colleague can answer only if they can sign in, and only shifts within one department change
/// hands.
fn colleague_of(me: &Person, other: &Person) -> bool {
    other.id != me.id
        && !other.has_left
        && other.user_id.is_some()
        && me
            .department
            .as_deref()
            .zip(other.department.as_deref())
            .is_some_and(|(mine, theirs)| mine.trim().eq_ignore_ascii_case(theirs.trim()))
}

async fn person(ports: &impl Ports, scope: TenantScope, actor: &User) -> laravel::Result<Option<Person>> {
    let me = manage_delegations::person_of(ports.organization(), scope, actor.id).await?;

    Ok(me.filter(|person| !person.has_left))
}

/// The shift of that side, if it is still that person's and has not begun.
async fn standing(
    ports: &impl Ports,
    scope: TenantScope,
    clocks: &Clocks,
    side: SwapSide,
) -> laravel::Result<Option<RosterEntry>> {
    let entry = ports.rosters().entry(scope, side.entry_id).await?;
    let entry = entry.filter(|entry| entry.employee_id == side.employee_id);
    match entry {
        Some(entry) if clocks.ahead(&entry)? => Ok(Some(entry)),
        _ => Ok(None),
    }
}

async fn lapsed(ports: &impl Ports, scope: TenantScope, clocks: &Clocks, swap: &Swap) -> laravel::Result<bool> {
    Ok(standing(ports, scope, clocks, swap.requester).await?.is_none()
        || standing(ports, scope, clocks, swap.colleague).await?.is_none())
}

/// Why these two cannot change hands, if they cannot.
async fn obstacle(
    ports: &impl Ports,
    scope: TenantScope,
    clocks: &Clocks,
    first: &RosterEntry,
    second: &RosterEntry,
) -> laravel::Result<Option<SwapRefusal>> {
    let (Some(first_hours), Some(second_hours)) = (first.hours, second.hours) else {
        return Ok(Some(SwapRefusal::UnknownEntry));
    };
    if !clocks.ahead(first)? || !clocks.ahead(second)? {
        return Ok(Some(SwapRefusal::Started));
    }
    if first.work_date == second.work_date && first_hours == second_hours {
        return Ok(Some(SwapRefusal::Same));
    }
    let from = first.work_date.min(second.work_date);
    let to = first.work_date.max(second.work_date);
    let punched = worked(ports, scope, from, to).await?;
    let people = [first.employee_id, second.employee_id];
    if people
        .iter()
        .any(|who| punched.contains(&(*who, first.work_date)) || punched.contains(&(*who, second.work_date)))
    {
        return Ok(Some(SwapRefusal::Worked));
    }
    let away = ports.time_off().away(scope, from, to).await?;
    let on_leave = |who: u64, day: Date| away.contains(&(who, day, Away::Day));
    if on_leave(second.employee_id, first.work_date) || on_leave(first.employee_id, second.work_date) {
        return Ok(Some(SwapRefusal::OnLeave));
    }
    let around = ports
        .rosters()
        .entries(scope, from.yesterday()?, to.tomorrow()?)
        .await?;
    let clashes = |taker: u64, day: Date, hours| {
        around
            .iter()
            .filter(|one| one.employee_id == taker && one.id != first.id && one.id != second.id)
            .any(|one| one.hours.is_some_and(|other| other.clashes(one.work_date, hours, day)))
    };
    if clashes(second.employee_id, first.work_date, first_hours)
        || clashes(first.employee_id, second.work_date, second_hours)
    {
        return Ok(Some(SwapRefusal::Overlap));
    }

    Ok(None)
}

/// The two shifts of a swap already asked for, if they can still change hands.
async fn exchangeable(
    ports: &impl Ports,
    scope: TenantScope,
    swap: &Swap,
) -> laravel::Result<Result<(RosterEntry, RosterEntry), SwapRefusal>> {
    let clocks = Clocks::read(ports, scope).await?;
    let first = standing(ports, scope, &clocks, swap.requester).await?;
    let second = standing(ports, scope, &clocks, swap.colleague).await?;
    let (Some(first), Some(second)) = (first, second) else {
        return Ok(Err(SwapRefusal::Started));
    };

    Ok(match obstacle(ports, scope, &clocks, &first, &second).await? {
        Some(refusal) => Err(refusal),
        None => Ok((first, second)),
    })
}

async fn record(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    action: AuditAction,
    swap: &Swap,
) -> laravel::Result<()> {
    let entry = AuditEntry {
        action,
        subject: format!("employee:{}", swap.requester.employee_id),
        meta: json!({
            "swap": swap.id,
            "colleague_id": swap.colleague.employee_id,
            "date": swap.requester.date.to_string(),
            "colleague_date": swap.colleague.date.to_string(),
        }),
    };

    ports.journal().audit(tenant, actor, entry).await
}

fn day(date: Date) -> String {
    date.strftime("%d/%m/%Y").to_string()
}

pub async fn ask(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    entry_id: u64,
    colleague_entry_id: u64,
    reason: &str,
) -> Changed {
    let scope = TenantScope::of(tenant);
    let Some(me) = person(ports, scope, actor).await? else {
        return Ok(Err(SwapRefusal::NotEmployee));
    };

    db::transaction(async |_| {
        ports.sites().lock(scope).await?;
        let mine = ports.rosters().entry(scope, entry_id).await?;
        let Some(mine) = mine.filter(|entry| entry.employee_id == me.id && entry.hours.is_some()) else {
            return Ok(Err(SwapRefusal::UnknownEntry));
        };
        let people = ports.organization().people().all(scope).await?;
        let theirs = ports.rosters().entry(scope, colleague_entry_id).await?;
        let found = theirs.filter(|entry| entry.hours.is_some()).and_then(|entry| {
            let who = people.iter().find(|one| one.id == entry.employee_id)?;

            colleague_of(&me, who).then_some((entry, who))
        });
        let Some((theirs, colleague)) = found else {
            return Ok(Err(SwapRefusal::NotColleague));
        };
        let clocks = Clocks::read(ports, scope).await?;
        if let Some(refusal) = obstacle(ports, scope, &clocks, &mine, &theirs).await? {
            return Ok(Err(refusal));
        }
        for other in ports.swaps().open(scope).await? {
            let touches = other.shares_a_shift_with(mine.id) || other.shares_a_shift_with(theirs.id);
            if touches && !lapsed(ports, scope, &clocks, &other).await? {
                return Ok(Err(SwapRefusal::Busy));
            }
        }
        let side = |entry: &RosterEntry| SwapSide {
            employee_id: entry.employee_id,
            entry_id: entry.id,
            date: entry.work_date,
        };
        let swap = Swap {
            id: 0,
            requester: side(&mine),
            colleague: side(&theirs),
            reason: reason.trim().to_owned(),
            status: SwapStatus::Asked,
            requested_by_sub: actor.sub.clone(),
            note: None,
        };
        let swap = ports.swaps().add(scope, swap).await?;
        if let Some(user_id) = colleague.user_id
            && let Some(sub) = ports.outreach().sub_of(tenant, user_id).await?
        {
            let key = asked_key(swap.id);
            let title = format!(
                "{} mengajak Anda bertukar shift {} dengan {}.",
                me.name,
                day(swap.colleague.date),
                day(swap.requester.date)
            );
            ports
                .outreach()
                .notify(tenant, &sub, &key, &title, "/attendance/swaps")
                .await?;
        }
        record(ports, tenant, Some(actor), AuditAction::SwapAsked, &swap).await?;

        Ok(Ok(()))
    })
    .await
}

/// The colleague's yes or no.
pub async fn answer(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64, agree: bool) -> Changed {
    let scope = TenantScope::of(tenant);
    let Some(me) = person(ports, scope, actor).await? else {
        return Ok(Err(SwapRefusal::NotEmployee));
    };

    db::transaction(async |_| {
        ports.sites().lock(scope).await?;
        let found = ports.swaps().find(scope, id).await?;
        let involved = |swap: &Swap| [swap.requester.employee_id, swap.colleague.employee_id].contains(&me.id);
        let Some(swap) = found.filter(involved) else {
            return Ok(Err(SwapRefusal::NotFound));
        };
        if swap.colleague.employee_id != me.id {
            return Ok(Err(SwapRefusal::NotTheirs));
        }
        if swap.status != SwapStatus::Asked {
            return Ok(Err(SwapRefusal::NotWaiting));
        }
        if agree && let Err(refusal) = exchangeable(ports, scope, &swap).await? {
            return Ok(Err(refusal));
        }
        let (to, action) = if agree {
            (SwapStatus::Agreed, AuditAction::SwapAgreed)
        } else {
            (SwapStatus::Declined, AuditAction::SwapDeclined)
        };
        if !ports
            .swaps()
            .settle(scope, id, SwapStatus::Asked, to, &actor.sub, None)
            .await?
        {
            return Ok(Err(SwapRefusal::NotWaiting));
        }
        ports.outreach().settled(tenant, &asked_key(id)).await?;
        if agree {
            let people = ports.organization().people().all(scope).await?;
            let title = agreed_title(&people, &swap);
            tell_deciders(
                ports,
                tenant,
                swap.requester.employee_id,
                Some(me.id),
                &swap.requested_by_sub,
                &waiting_key(id),
                &title,
            )
            .await?;
        } else {
            let key = format!("attendance:swap:{id}:declined");
            let title = format!("{} tidak bisa bertukar shift {}.", me.name, day(swap.requester.date));
            ports
                .outreach()
                .notify(tenant, &swap.requested_by_sub, &key, &title, "/attendance/swaps")
                .await?;
        }
        record(ports, tenant, Some(actor), action, &swap).await?;

        Ok(Ok(()))
    })
    .await
}

/// The asker takes it back while it is still open.
pub async fn cancel(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> Changed {
    let scope = TenantScope::of(tenant);
    let Some(me) = person(ports, scope, actor).await? else {
        return Ok(Err(SwapRefusal::NotEmployee));
    };

    db::transaction(async |_| {
        ports.sites().lock(scope).await?;
        let found = ports.swaps().find(scope, id).await?;
        let Some(swap) = found.filter(|swap| swap.requester.employee_id == me.id) else {
            return Ok(Err(SwapRefusal::NotFound));
        };
        if !swap.status.open()
            || !ports
                .swaps()
                .settle(scope, id, swap.status, SwapStatus::Cancelled, &actor.sub, None)
                .await?
        {
            return Ok(Err(SwapRefusal::NotWaiting));
        }
        record(ports, tenant, Some(actor), AuditAction::SwapCancelled, &swap).await?;
        ports.outreach().settled(tenant, &asked_key(id)).await?;
        ports.outreach().settled(tenant, &waiting_key(id)).await?;
        let people = ports.organization().people().all(scope).await?;
        let why = format!("oleh {}.", me.name);
        off(ports, tenant, &people, &swap, swap.colleague.employee_id, &why).await?;

        Ok(Ok(()))
    })
    .await
}

/// Those of the two who may no longer work the shift they would take over or give away.
fn departed<'a>(people: &'a [Person], swap: &Swap) -> Vec<&'a Person> {
    let today = tenancy::today();
    let latest = swap.requester.date.max(swap.colleague.date);

    people
        .iter()
        .filter(|person| {
            [swap.requester.employee_id, swap.colleague.employee_id].contains(&person.id)
                && person.stopped_on(today).is_some_and(|from| latest >= from)
        })
        .collect()
}

/// Tells one side of a swap that it is off.
async fn off(
    ports: &impl Ports,
    tenant: &Tenant,
    people: &[Person],
    swap: &Swap,
    who: u64,
    why: &str,
) -> laravel::Result<()> {
    let account = people.iter().find(|one| one.id == who).and_then(|one| one.user_id);
    if let Some(user_id) = account
        && let Some(sub) = ports.outreach().sub_of(tenant, user_id).await?
    {
        let key = format!("attendance:swap:{}:off", swap.id);
        let title = format!(
            "Pertukaran shift {} dan {} dibatalkan {why}",
            day(swap.requester.date),
            day(swap.colleague.date)
        );
        ports
            .outreach()
            .notify(tenant, &sub, &key, &title, "/attendance/swaps")
            .await?;
    }

    Ok(())
}

/// Closes open swaps that someone who has left, or may not sign in, is part of. Returns how many.
pub async fn close_departed(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<usize> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        ports.sites().lock(scope).await?;
        let people = ports.organization().people().all(scope).await?;
        let mut closed = 0;
        for swap in ports.swaps().open(scope).await? {
            let gone = departed(&people, &swap);
            if gone.is_empty()
                || !ports
                    .swaps()
                    .settle(scope, swap.id, swap.status, SwapStatus::Cancelled, "system", None)
                    .await?
            {
                continue;
            }
            record(ports, tenant, None, AuditAction::SwapCancelled, &swap).await?;
            ports.outreach().settled(tenant, &asked_key(swap.id)).await?;
            ports.outreach().settled(tenant, &waiting_key(swap.id)).await?;
            let names: Vec<&str> = gone.iter().map(|one| one.name.as_str()).collect();
            let why = format!("karena {} tidak lagi bertugas.", names.join(" dan "));
            for who in [swap.requester.employee_id, swap.colleague.employee_id] {
                if gone.iter().all(|one| one.id != who) {
                    off(ports, tenant, &people, &swap, who, &why).await?;
                }
            }
            closed += 1;
        }

        Ok(closed)
    })
    .await
}

fn agreed_title(people: &[Person], swap: &Swap) -> String {
    let name = |id: u64| {
        people
            .iter()
            .find(|one| one.id == id)
            .map_or("Seorang karyawan", |one| one.name.as_str())
    };

    format!(
        "{} dan {} ingin bertukar shift {} dan {}.",
        name(swap.requester.employee_id),
        name(swap.colleague.employee_id),
        day(swap.requester.date),
        day(swap.colleague.date)
    )
}

/// Where the invitation of the colleague is kept.
fn asked_key(id: u64) -> String {
    format!("attendance:swap:{id}:asked")
}

/// Where the notice of an agreed swap that waits for a decision is kept.
fn waiting_key(id: u64) -> String {
    format!("attendance:swap:{id}:agreed")
}

/// Asks whoever may decide only since it was agreed, and brings up again what has waited past
/// the queue's limit, while the shifts can still change hands.
pub async fn chase(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let clocks = Clocks::read(ports, scope).await?;
    let people = ports.organization().people().all(scope).await?;
    for swap in ports.swaps().open(scope).await? {
        if swap.status != SwapStatus::Agreed || lapsed(ports, scope, &clocks, &swap).await? {
            continue;
        }
        let key = waiting_key(swap.id);
        let title = agreed_title(&people, &swap);
        let (asker, colleague) = (swap.requester.employee_id, Some(swap.colleague.employee_id));
        let asked_by = &swap.requested_by_sub;
        tell_deciders(ports, tenant, asker, colleague, asked_by, &key, &title).await?;
        if let Some(again) = ports.outreach().due(tenant, "swap", &key).await? {
            let title = again.title(&title);
            tell_deciders(ports, tenant, asker, colleague, asked_by, &again.key, &title).await?;
        }
    }

    Ok(())
}

/// Never one of the two who exchange, whatever they may approve otherwise.
async fn decides(ports: &impl Ports, scope: TenantScope, reviewer: &Reviewer, swap: &Swap) -> laravel::Result<bool> {
    let today = tenancy::today();
    let asker = swap.requester.employee_id;
    let route = manage_reporting::route_for(ports.organization(), scope, asker, today).await?;

    Ok(reviewer.employee_id != Some(swap.colleague.employee_id)
        && may_decide(&towards(reviewer, asker), asker, Some(&swap.requested_by_sub), &route))
}

pub async fn decide(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    reviewer: &Reviewer,
    id: u64,
    approved: bool,
    note: Option<&str>,
) -> Changed {
    let scope = TenantScope::of(tenant);
    let note = note.map(str::trim).filter(|note| !note.is_empty());

    db::transaction(async |_| {
        ports.sites().lock(scope).await?;
        let Some(swap) = ports.swaps().find(scope, id).await? else {
            return Ok(Err(SwapRefusal::NotFound));
        };
        if !decides(ports, scope, reviewer, &swap).await? {
            return Ok(Err(SwapRefusal::NotTheirs));
        }
        if swap.status != SwapStatus::Agreed {
            return Ok(Err(SwapRefusal::NotWaiting));
        }
        if !approved && note.is_none() {
            return Ok(Err(SwapRefusal::ReasonRequired));
        }
        let people = ports.organization().people().all(scope).await?;
        if approved && !departed(&people, &swap).is_empty() {
            return Ok(Err(SwapRefusal::Departed));
        }
        let shifts = if approved {
            match exchangeable(ports, scope, &swap).await? {
                Ok(shifts) => Some(shifts),
                Err(refusal) => return Ok(Err(refusal)),
            }
        } else {
            None
        };
        let (to, action) = if approved {
            (SwapStatus::Approved, AuditAction::SwapApproved)
        } else {
            (SwapStatus::Rejected, AuditAction::SwapRejected)
        };
        if !ports
            .swaps()
            .settle(scope, id, SwapStatus::Agreed, to, &actor.sub, note)
            .await?
        {
            return Ok(Err(SwapRefusal::NotWaiting));
        }
        if let Some((first, second)) = shifts {
            ports.rosters().reassign(scope, first.id, second.employee_id).await?;
            ports.rosters().reassign(scope, second.id, first.employee_id).await?;
        }
        record(ports, tenant, Some(actor), action, &swap).await?;
        ports.outreach().settled(tenant, &waiting_key(id)).await?;

        let outcome = match (approved, note) {
            (true, _) => "disetujui.".to_owned(),
            (false, note) => format!("ditolak: {}", note.unwrap_or_default()),
        };
        let title = format!(
            "Tukar shift {} dan {} {outcome}",
            day(swap.requester.date),
            day(swap.colleague.date)
        );
        for who in [swap.requester.employee_id, swap.colleague.employee_id] {
            let account = people.iter().find(|one| one.id == who).and_then(|one| one.user_id);
            if let Some(user_id) = account
                && let Some(sub) = ports.outreach().sub_of(tenant, user_id).await?
            {
                let key = format!("attendance:swap:{id}:done");
                ports
                    .outreach()
                    .notify(tenant, &sub, &key, &title, "/attendance/swaps")
                    .await?;
            }
        }

        Ok(Ok(()))
    })
    .await
}

async fn listed(
    ports: &impl Ports,
    scope: TenantScope,
    clocks: &Clocks,
    people: &[Person],
    swap: Swap,
) -> laravel::Result<Listed> {
    let name = |id: u64| {
        people
            .iter()
            .find(|one| one.id == id)
            .map_or_else(String::new, |one| one.name.clone())
    };

    Ok(Listed {
        requester: name(swap.requester.employee_id),
        colleague: name(swap.colleague.employee_id),
        requester_entry: ports.rosters().entry(scope, swap.requester.entry_id).await?,
        colleague_entry: ports.rosters().entry(scope, swap.colleague.entry_id).await?,
        lapsed: swap.status.open() && lapsed(ports, scope, clocks, &swap).await?,
        swap,
    })
}

/// The agreed swaps this person may decide, and the names of their shifts.
pub async fn queue(
    ports: &impl Ports,
    scope: TenantScope,
    reviewer: &Reviewer,
) -> laravel::Result<(Vec<Listed>, Vec<Shift>)> {
    let clocks = Clocks::read(ports, scope).await?;
    let people = ports.organization().people().all(scope).await?;
    let mut waiting = Vec::new();
    for swap in ports.swaps().open(scope).await? {
        if swap.status == SwapStatus::Agreed && decides(ports, scope, reviewer, &swap).await? {
            let one = listed(ports, scope, &clocks, &people, swap).await?;
            if !one.lapsed {
                waiting.push(one);
            }
        }
    }

    Ok((waiting, ports.rosters().shifts(scope).await?))
}

pub async fn board(ports: &impl Ports, scope: TenantScope, actor: &User) -> laravel::Result<Board> {
    let Some(me) = person(ports, scope, actor).await? else {
        return Ok(Board::default());
    };
    let clocks = Clocks::read(ports, scope).await?;
    let people = ports.organization().people().all(scope).await?;
    let today = tenancy::today();
    let mut board = Board {
        shifts: ports.rosters().shifts(scope).await?,
        can_ask: me.department.is_some(),
        ..Board::default()
    };
    // Yesterday, since a place further east is already a day ahead.
    let entries = ports
        .rosters()
        .entries(scope, today.yesterday()?, today.checked_add(AHEAD_DAYS.days())?)
        .await?;
    for entry in entries {
        if !clocks.ahead(&entry)? {
            continue;
        }
        let Some(who) = people.iter().find(|one| one.id == entry.employee_id) else {
            continue;
        };
        let offer = |entry| Offer {
            entry,
            name: who.name.clone(),
        };
        if who.id == me.id {
            board.mine.push(offer(entry));
        } else if colleague_of(&me, who) {
            board.theirs.push(offer(entry));
        }
    }
    for swap in ports.swaps().of(scope, me.id).await? {
        let one = listed(ports, scope, &clocks, &people, swap).await?;
        let can_answer = one.swap.colleague.employee_id == me.id && one.swap.status == SwapStatus::Asked && !one.lapsed;
        let can_cancel = one.swap.requester.employee_id == me.id && one.swap.status.open();
        board.swaps.push((one, can_answer, can_cancel));
    }

    Ok(board)
}
