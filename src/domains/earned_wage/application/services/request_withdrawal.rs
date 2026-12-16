//! Drawing wages already earned: what a person may draw, their agreement to the terms, the withdrawal
//! itself, and what becomes of it when the provider does not say. One withdrawal is handed to the
//! provider once; when no answer comes the provider is asked, not told again.

use std::collections::HashMap;

use laravel::time::ToSpan;
use serde_json::json;

use crate::domains::earned_wage::application::commands::{Drawing, Found};
use crate::domains::earned_wage::application::ports::{Accrual, Bell, Journal, Ports, Provider};
use crate::domains::earned_wage::domain::policies::{
    check_amount, fee_for, largest, limit, months_between, owed_for, rupiah,
};
use crate::domains::earned_wage::domain::provider::{
    ERROR_CONFIRMED, ERROR_NEVER_SENT, ERROR_OFF, ERROR_PENDING, ERROR_SETUP,
};
use crate::domains::earned_wage::domain::repositories::{EarnedWageRepository, NewWithdrawal, Settlement};
use crate::domains::earned_wage::domain::{
    AuditAction, AuditEntry, Checked, Disbursed, Disbursement, EarnedWageRefusal, Limit, Policy, Standing, Withdrawal,
    WithdrawalStatus,
};
use crate::domains::organization::{People as _, Person, Ports as _, manage_delegations};
use crate::shared::auth::User;
use crate::shared::tenancy;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, EarnedWageRefusal>>;

pub const PAID: &str = "hrms.earned_wage.paid.v1";
/// A withdrawal is given this many tries at the provider, the first included.
const MAX_TRIES: u32 = 3;
/// A withdrawal that has waited this long for an answer is taken up by the scheduler.
const SETTLE_AFTER_SECONDS: i64 = 300;
/// What a person's list shows.
const HISTORY: usize = 50;

/// What the page of someone's own earned wage is given.
#[derive(Debug)]
pub struct Position {
    pub policy: Policy,
    pub person: Option<Person>,
    /// Why they cannot draw now, when they cannot.
    pub blocked: Option<EarnedWageRefusal>,
    pub standing: Option<Standing>,
    pub limit: Option<Limit>,
    /// The most they may ask for now, with the fee counted.
    pub available: i64,
    pub made_in_period: usize,
    pub consented: bool,
    pub history: Vec<Withdrawal>,
}

/// A withdrawal made, or the one an earlier try of the same form made.
#[derive(Debug)]
pub struct Withdrawn {
    pub withdrawal: Withdrawal,
    pub replayed: bool,
}

fn eligibility(policy: &Policy, person: &Person, today: laravel::time::civil::Date) -> Result<(), EarnedWageRefusal> {
    if !policy.enabled {
        return Err(EarnedWageRefusal::NotEnabled);
    }
    let served = person.joined_on.map_or(0, |joined| months_between(joined, today));
    if served < i64::from(policy.min_service_months) {
        return Err(EarnedWageRefusal::NotEligible);
    }

    Ok(())
}

pub async fn position(ports: &impl Ports, tenant: &Tenant, actor: &User) -> laravel::Result<Position> {
    let scope = TenantScope::of(tenant);
    let policy = ports.earned_wage().policy(scope).await?;
    let person = manage_delegations::person_of(ports.organization(), scope, actor.id).await?;
    let mut position = Position {
        policy: policy.clone(),
        person: person.clone(),
        blocked: None,
        standing: None,
        limit: None,
        available: 0,
        made_in_period: 0,
        consented: false,
        history: Vec::new(),
    };
    let Some(person) = person else {
        position.blocked = Some(EarnedWageRefusal::NoRecord);
        return Ok(position);
    };
    position.history = ports.earned_wage().of(scope, person.id).await?;
    position.history.truncate(HISTORY);
    position.consented = ports
        .earned_wage()
        .consented(scope, person.id, policy.terms_version)
        .await?;
    let today = tenancy::today();
    if let Err(refusal) = eligibility(&policy, &person, today) {
        position.blocked = Some(refusal);
        return Ok(position);
    }
    let Some(standing) = ports.accrual().standing(scope, person.id, today).await? else {
        position.blocked = Some(EarnedWageRefusal::NoWage);
        return Ok(position);
    };
    let held = ports.earned_wage().held_in(scope, person.id, &standing.period).await?;
    let taken: i64 = held.iter().map(Withdrawal::owed).sum();
    let figured = limit(&policy, &standing, taken);
    position.available = largest(&policy, figured.room);
    position.made_in_period = held.len();
    position.limit = Some(figured);
    position.standing = Some(standing);

    Ok(position)
}

/// The person agrees to the terms in force. A version that is not the one in force is refused, so
/// that nobody agrees to words that have since changed.
pub async fn agree(ports: &impl Ports, tenant: &Tenant, actor: &User, version: u32) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let Some(person) = manage_delegations::person_of(ports.organization(), scope, actor.id).await? else {
        return Ok(Err(EarnedWageRefusal::NoRecord));
    };

    laravel::db::transaction(async |_| {
        let policy = ports.earned_wage().policy(scope).await?;
        if !policy.enabled {
            return Ok(Err(EarnedWageRefusal::NotEnabled));
        }
        if version != policy.terms_version {
            return Ok(Err(EarnedWageRefusal::StaleTerms));
        }
        let now = laravel::now().timestamp();
        if ports
            .earned_wage()
            .consent(scope, person.id, version, &actor.sub, now)
            .await?
        {
            let entry = AuditEntry {
                action: AuditAction::ConsentGiven,
                subject: format!("employee:{}", person.id),
                meta: json!({ "terms_version": version }),
            };
            ports.journal().audit(tenant, Some(actor), entry).await?;
        }

        Ok(Ok(()))
    })
    .await
}

/// Makes a withdrawal and hands it to the provider. Whoever asks twice at once takes turns, so that
/// the second sees what the first took; the form's key makes the same form a single withdrawal.
pub async fn withdraw(ports: &impl Ports, tenant: &Tenant, actor: &User, drawing: Drawing) -> Done<Withdrawn> {
    let scope = TenantScope::of(tenant);
    let client_key = drawing.client_key.trim().to_owned();
    if client_key.is_empty() || client_key.chars().count() > 64 {
        return Ok(Err(EarnedWageRefusal::BadKey));
    }
    let Some(person) = manage_delegations::person_of(ports.organization(), scope, actor.id).await? else {
        return Ok(Err(EarnedWageRefusal::NoRecord));
    };
    let today = tenancy::today();
    let policy = ports.earned_wage().policy(scope).await?;
    if let Err(refusal) = eligibility(&policy, &person, today) {
        return Ok(Err(refusal));
    }
    let Some(standing) = ports.accrual().standing(scope, person.id, today).await? else {
        return Ok(Err(EarnedWageRefusal::NoWage));
    };

    let made = laravel::db::transaction(async |_| {
        ports.earned_wage().lock(scope, person.id).await?;
        if let Some(existing) = ports.earned_wage().by_client_key(scope, person.id, &client_key).await? {
            return Ok(Ok(Withdrawn {
                withdrawal: existing,
                replayed: true,
            }));
        }
        // Read again under the lock: the terms may have changed while the page was open.
        let policy = ports.earned_wage().policy(scope).await?;
        if let Err(refusal) = eligibility(&policy, &person, today) {
            return Ok(Err(refusal));
        }
        if !ports
            .earned_wage()
            .consented(scope, person.id, policy.terms_version)
            .await?
        {
            return Ok(Err(EarnedWageRefusal::NeedsConsent));
        }
        let held = ports.earned_wage().held_in(scope, person.id, &standing.period).await?;
        let taken: i64 = held.iter().map(Withdrawal::owed).sum();
        let figured = limit(&policy, &standing, taken);
        if let Err(refusal) = check_amount(&policy, &figured, drawing.amount, held.len()) {
            return Ok(Err(refusal));
        }
        let made = ports
            .earned_wage()
            .add(
                scope,
                &NewWithdrawal {
                    employee_id: person.id,
                    period: standing.period.clone(),
                    requested_on: today,
                    amount: drawing.amount,
                    fee: fee_for(&policy, drawing.amount),
                    fee_bearer: policy.fee_bearer,
                    reference: laravel::str::uuid().to_string(),
                    client_key: client_key.clone(),
                    provider: policy.provider,
                    terms_version: policy.terms_version,
                    requested_by_sub: actor.sub.clone(),
                },
            )
            .await?;
        let entry = AuditEntry {
            action: AuditAction::Requested,
            subject: format!("earned_wage:{}", made.id),
            meta: json!({
                "employee_id": person.id,
                "period": made.period,
                "amount": made.amount,
                "fee": made.fee,
                "reference": made.reference,
                "terms_version": made.terms_version,
                "room_before": figured.room,
                "owed": owed_for(&policy, made.amount),
            }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(Withdrawn {
            withdrawal: made,
            replayed: false,
        }))
    })
    .await?;
    let made = match made {
        Ok(made) => made,
        Err(refusal) => return Ok(Err(refusal)),
    };
    // A repeat of a form whose first try is still waiting (or was lost) is sent now; one that was
    // taken already is left alone by the claim on the first try.
    let withdrawal = send(ports, tenant, made.withdrawal.id).await?;

    Ok(Ok(Withdrawn {
        withdrawal,
        replayed: made.replayed,
    }))
}

/// Hands a withdrawal to the provider, once. Whoever takes the first try sends it; any other call
/// finds it taken and answers with what it is.
pub async fn send(ports: &impl Ports, tenant: &Tenant, id: u64) -> laravel::Result<Withdrawal> {
    let scope = TenantScope::of(tenant);
    let Some(withdrawal) = ports.earned_wage().claim_first_try(scope, id).await? else {
        return found(ports, scope, id).await;
    };
    let Some(target) = ports.earned_wage().target(scope).await? else {
        return settle(ports, tenant, None, &withdrawal, Disbursed::Failed(ERROR_OFF).into()).await;
    };
    let people = names(ports, scope).await?;
    let Some((number, name)) = people.get(&withdrawal.employee_id) else {
        return settle(ports, tenant, None, &withdrawal, Disbursed::Failed(ERROR_SETUP).into()).await;
    };
    let answer = ports
        .provider()
        .create(
            &target,
            &Disbursement {
                reference: withdrawal.reference.clone(),
                amount: withdrawal.amount,
                employee_number: number.clone(),
                employee_name: name.clone(),
            },
        )
        .await;

    settle(ports, tenant, None, &withdrawal, answer.into()).await
}

/// What a call to the provider came to, as a withdrawal's next state.
struct Answered {
    status: WithdrawalStatus,
    provider_reference: Option<String>,
    error: Option<&'static str>,
}

impl From<Disbursed> for Answered {
    fn from(answer: Disbursed) -> Self {
        match answer {
            Disbursed::Paid { provider_reference } => Self {
                status: WithdrawalStatus::Paid,
                provider_reference,
                error: None,
            },
            Disbursed::Failed(error) => Self {
                status: WithdrawalStatus::Failed,
                provider_reference: None,
                error: Some(error),
            },
            Disbursed::Unknown(error) => Self {
                status: WithdrawalStatus::Unknown,
                provider_reference: None,
                error: Some(error),
            },
        }
    }
}

async fn names(ports: &impl Ports, scope: TenantScope) -> laravel::Result<HashMap<u64, (String, String)>> {
    Ok(ports
        .organization()
        .people()
        .all(scope)
        .await?
        .into_iter()
        .map(|person| (person.id, (person.number, person.name)))
        .collect())
}

async fn found(ports: &impl Ports, scope: TenantScope, id: u64) -> laravel::Result<Withdrawal> {
    ports
        .earned_wage()
        .find(scope, id)
        .await?
        .ok_or_else(|| laravel::abort_with(404, "withdrawal not found"))
}

/// Writes how a withdrawal came out. Only a withdrawal still waiting for its answer is changed, so
/// that two settlements cannot disagree: whoever is second finds it settled and says what it is.
async fn settle(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    withdrawal: &Withdrawal,
    answered: Answered,
) -> laravel::Result<Withdrawal> {
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        let changed = ports
            .earned_wage()
            .settle(
                scope,
                withdrawal.id,
                &Settlement {
                    status: answered.status,
                    provider_reference: answered.provider_reference.clone(),
                    error: answered.error,
                    at: laravel::now().timestamp(),
                },
            )
            .await?;
        // A withdrawal that was not known and still is does not say so again.
        if changed && answered.status != withdrawal.status {
            let action = match answered.status {
                WithdrawalStatus::Paid => AuditAction::Paid,
                WithdrawalStatus::Failed => AuditAction::Failed,
                WithdrawalStatus::Requested | WithdrawalStatus::Unknown => AuditAction::Unknown,
            };
            let entry = AuditEntry {
                action,
                subject: format!("earned_wage:{}", withdrawal.id),
                meta: json!({
                    "employee_id": withdrawal.employee_id,
                    "reference": withdrawal.reference,
                    "amount": withdrawal.amount,
                    "error": answered.error,
                }),
            };
            ports.journal().audit(tenant, actor, entry).await?;
            if answered.status == WithdrawalStatus::Paid {
                let payload = json!({
                    "withdrawal_id": withdrawal.id,
                    "employee_id": withdrawal.employee_id,
                    "period": withdrawal.period,
                    "amount": withdrawal.amount,
                    "fee": withdrawal.fee,
                    "reference": withdrawal.reference,
                });
                ports
                    .journal()
                    .publish(tenant, actor, PAID, &format!("earned_wage:{}", withdrawal.id), payload)
                    .await?;
            }
            tell(ports, tenant, actor, withdrawal, answered.status).await?;
        }

        found(ports, scope, withdrawal.id).await
    })
    .await
}

/// What was said about a withdrawal that finance has to look at, and that nobody does now.
fn attention_keys(id: u64) -> [String; 2] {
    [format!("earned_wage:{id}:unknown"), format!("earned_wage:{id}:failed")]
}

/// Says in the bell what a withdrawal has come to: finance when it failed or is not known, the
/// person who drew when it was paid or refused. Said once for each thing, so asking again after the
/// same answer says nothing more. Only the sum and who drew are said, never what the provider
/// answered.
async fn tell(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    withdrawal: &Withdrawal,
    now: WithdrawalStatus,
) -> laravel::Result<()> {
    let id = withdrawal.id;
    let amount = rupiah(withdrawal.amount);
    let bell = ports.bell();
    let who = || async {
        Ok::<_, laravel::Error>(
            names(ports, TenantScope::of(tenant))
                .await?
                .get(&withdrawal.employee_id)
                .map_or_else(|| "karyawan".to_owned(), |(_, name)| name.clone()),
        )
    };
    let except = [
        withdrawal.requested_by_sub.as_str(),
        actor.map_or("", |one| one.sub.as_str()),
    ];
    match now {
        WithdrawalStatus::Paid => {
            for key in attention_keys(id) {
                bell.settled(tenant, &key).await?;
            }
            let title = format!("Penarikan upah Anda sebesar {amount} sudah dibayarkan.");
            bell.tell_employee(
                tenant,
                &withdrawal.requested_by_sub,
                &format!("earned_wage:{id}:paid:self"),
                &title,
                id,
            )
            .await?;
        }
        WithdrawalStatus::Failed => {
            bell.settled(tenant, &format!("earned_wage:{id}:unknown")).await?;
            let title = format!(
                "Penarikan upah {} sebesar {amount} tidak dibayarkan dan perlu ditindaklanjuti.",
                who().await?
            );
            bell.tell_finance(tenant, &except, &format!("earned_wage:{id}:failed"), &title)
                .await?;
            let title = format!("Penarikan upah Anda sebesar {amount} tidak dibayarkan dan tidak dipotong dari gaji.");
            bell.tell_employee(
                tenant,
                &withdrawal.requested_by_sub,
                &format!("earned_wage:{id}:failed:self"),
                &title,
                id,
            )
            .await?;
        }
        WithdrawalStatus::Unknown => {
            let title = format!(
                "Hasil penarikan upah {} sebesar {amount} belum diketahui. Periksa di antrean.",
                who().await?
            );
            bell.tell_finance(tenant, &except, &format!("earned_wage:{id}:unknown"), &title)
                .await?;
        }
        WithdrawalStatus::Requested => {}
    }

    Ok(())
}

/// Asks the provider how a withdrawal stands, and settles it by the answer. A reference the
/// provider has never heard of is sent again under the same reference, which is safe because the
/// provider answers one reference once, and only a few times.
async fn check(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: Option<&User>,
    withdrawal: &Withdrawal,
) -> laravel::Result<Withdrawal> {
    let scope = TenantScope::of(tenant);
    let Some(target) = ports.earned_wage().target(scope).await? else {
        return Ok(withdrawal.clone());
    };
    let answered = match ports.provider().status(&target, &withdrawal.reference).await {
        Checked::Paid { provider_reference } => Disbursed::Paid { provider_reference },
        Checked::Failed(error) => Disbursed::Failed(error),
        Checked::Pending => Disbursed::Unknown(ERROR_PENDING),
        Checked::Unknown(error) => Disbursed::Unknown(error),
        Checked::NotFound => {
            if withdrawal.attempts < MAX_TRIES
                && ports
                    .earned_wage()
                    .claim_retry(scope, withdrawal.id, withdrawal.attempts)
                    .await?
            {
                let people = names(ports, scope).await?;
                let Some((number, name)) = people.get(&withdrawal.employee_id) else {
                    return settle(ports, tenant, actor, withdrawal, Disbursed::Failed(ERROR_SETUP).into()).await;
                };
                ports
                    .provider()
                    .create(
                        &target,
                        &Disbursement {
                            reference: withdrawal.reference.clone(),
                            amount: withdrawal.amount,
                            employee_number: number.clone(),
                            employee_name: name.clone(),
                        },
                    )
                    .await
            } else {
                Disbursed::Failed(ERROR_NEVER_SENT)
            }
        }
    };

    settle(ports, tenant, actor, withdrawal, answered.into()).await
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Reconciled {
    pub paid: u64,
    pub failed: u64,
    pub unknown: u64,
}

/// Takes up what has waited too long for an answer, in one tenant: a first try that was never made
/// is made, and what was sent without an answer is asked after.
pub async fn reconcile(ports: &impl Ports, tenant: &Tenant) -> laravel::Result<Reconciled> {
    let scope = TenantScope::of(tenant);
    let before = laravel::now().timestamp() - SETTLE_AFTER_SECONDS.seconds();
    let mut done = Reconciled::default();
    for withdrawal in ports.earned_wage().unsettled(scope, before).await? {
        let now = if withdrawal.status == WithdrawalStatus::Requested && withdrawal.attempts == 0 {
            send(ports, tenant, withdrawal.id).await?
        } else {
            check(ports, tenant, None, &withdrawal).await?
        };
        match now.status {
            WithdrawalStatus::Paid => done.paid += 1,
            WithdrawalStatus::Failed => done.failed += 1,
            WithdrawalStatus::Requested | WithdrawalStatus::Unknown => done.unknown += 1,
        }
    }

    Ok(done)
}

/// Finance asks the provider now how a payment that was not known stands.
pub async fn refresh(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> Done<Withdrawal> {
    let scope = TenantScope::of(tenant);
    let Some(withdrawal) = ports.earned_wage().find(scope, id).await? else {
        return Ok(Err(EarnedWageRefusal::UnknownWithdrawal));
    };
    if withdrawal.status != WithdrawalStatus::Unknown
        && !(withdrawal.status == WithdrawalStatus::Requested && withdrawal.attempts > 0)
    {
        return Ok(Err(EarnedWageRefusal::WrongState));
    }
    let now = check(ports, tenant, Some(actor), &withdrawal).await?;
    let entry = AuditEntry {
        action: AuditAction::StatusChecked,
        subject: format!("earned_wage:{id}"),
        meta: json!({ "from": withdrawal.status.as_str(), "to": now.status.as_str() }),
    };
    laravel::db::transaction(async |_| ports.journal().audit(tenant, Some(actor), entry).await).await?;

    Ok(Ok(now))
}

/// Finance has found out outside the application whether a payment that was not known went through,
/// and says so with a reason. The withdrawal is then paid, or failed, as if the provider had said.
pub async fn confirm(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: u64,
    found_out: Found,
    note: &str,
) -> Done<Withdrawal> {
    let scope = TenantScope::of(tenant);
    let note = note.trim();
    if note.is_empty() {
        return Ok(Err(EarnedWageRefusal::NeedsReason));
    }
    let Some(withdrawal) = ports.earned_wage().find(scope, id).await? else {
        return Ok(Err(EarnedWageRefusal::UnknownWithdrawal));
    };
    if withdrawal.status != WithdrawalStatus::Unknown {
        return Ok(Err(EarnedWageRefusal::WrongState));
    }
    let answered = match found_out {
        Found::Paid => Disbursed::Paid {
            provider_reference: None,
        },
        Found::NotPaid => Disbursed::Failed(ERROR_CONFIRMED),
    };
    let now = settle(ports, tenant, Some(actor), &withdrawal, answered.into()).await?;
    laravel::db::transaction(async |_| {
        ports
            .earned_wage()
            .close(scope, id, note, laravel::now().timestamp(), &actor.sub)
            .await?;
        let entry = AuditEntry {
            action: AuditAction::Confirmed,
            subject: format!("earned_wage:{id}"),
            meta: json!({ "found": format!("{found_out:?}").to_lowercase(), "to": now.status.as_str() }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
        for key in attention_keys(id) {
            ports.bell().settled(tenant, &key).await?;
        }

        Ok(())
    })
    .await?;

    Ok(Ok(found(ports, scope, id).await?))
}

/// Finance has looked at a withdrawal that failed, and says what became of it. Nothing was paid, so
/// there is nothing to take back; this only closes the entry in the queue.
pub async fn close(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64, note: &str) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let note = note.trim();
    if note.is_empty() {
        return Ok(Err(EarnedWageRefusal::NeedsReason));
    }

    laravel::db::transaction(async |_| {
        let Some(withdrawal) = ports.earned_wage().find(scope, id).await? else {
            return Ok(Err(EarnedWageRefusal::UnknownWithdrawal));
        };
        if withdrawal.status != WithdrawalStatus::Failed
            || !ports
                .earned_wage()
                .close(scope, id, note, laravel::now().timestamp(), &actor.sub)
                .await?
        {
            return Ok(Err(EarnedWageRefusal::WrongState));
        }
        let entry = AuditEntry {
            action: AuditAction::Closed,
            subject: format!("earned_wage:{id}"),
            meta: json!({ "employee_id": withdrawal.employee_id }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;
        for key in attention_keys(id) {
            ports.bell().settled(tenant, &key).await?;
        }

        Ok(Ok(()))
    })
    .await
}

/// Everyone's withdrawals, the newest first, with who they are.
pub async fn book(
    ports: &impl Ports,
    scope: TenantScope,
) -> laravel::Result<(Vec<Withdrawal>, HashMap<u64, (String, String)>)> {
    Ok((ports.earned_wage().all(scope).await?, names(ports, scope).await?))
}

/// One withdrawal, for the person who made it or for someone who keeps the books. Anyone else is
/// told nothing: it is as if there were none.
pub async fn show(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: u64,
    manages: bool,
) -> laravel::Result<Option<(Withdrawal, HashMap<u64, (String, String)>)>> {
    let scope = TenantScope::of(tenant);
    let Some(withdrawal) = ports.earned_wage().find(scope, id).await? else {
        return Ok(None);
    };
    if !manages {
        let mine = manage_delegations::person_of(ports.organization(), scope, actor.id).await?;
        if mine.is_none_or(|person| person.id != withdrawal.employee_id) {
            return Ok(None);
        }
    }

    Ok(Some((withdrawal, names(ports, scope).await?)))
}
