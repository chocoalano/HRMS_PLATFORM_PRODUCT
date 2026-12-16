//! The table of rates: read, extended with a row or a table from a day, and filled with the ones
//! the application starts with. A row is never written over.

use serde_json::json;

use crate::domains::statutory::application::commands::{NewRate, NewTable};
use crate::domains::statutory::application::ports::{Journal, Ports};
use crate::domains::statutory::domain::repositories::StatutoryRepository;
use crate::domains::statutory::domain::{
    AuditAction, AuditEntry, Rate, RateKind, Settings, StatutoryRefusal, defaults,
};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, StatutoryRefusal>>;

#[derive(Debug)]
pub struct Overview {
    pub settings: Settings,
    pub rows: Vec<Rate>,
}

pub async fn overview(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Overview> {
    Ok(Overview {
        settings: ports.statutes().settings(scope).await?,
        rows: ports.statutes().rates(scope).await?,
    })
}

/// A percentage as basis points: `4` is 400 and `0,25` is 25. At most two decimals.
fn percent(text: &str) -> Option<i64> {
    let text = text.trim().replace(',', ".");
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    if whole.is_empty() || fraction.len() > 2 || !whole.chars().chain(fraction.chars()).all(|c| c.is_ascii_digit()) {
        return None;
    }
    let fraction = format!("{fraction:0<2}");

    whole
        .parse::<i64>()
        .ok()?
        .checked_mul(100)?
        .checked_add(fraction.parse().ok()?)
}

fn amount(text: &str) -> Option<i64> {
    let digits: String = text.trim().chars().filter(|c| *c != '.' && *c != ' ').collect();
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }

    digits.parse().ok()
}

fn value_of(kind: RateKind, text: &str) -> Option<i64> {
    let value = if kind.is_percent() {
        percent(text)?
    } else {
        amount(text)?
    };

    (value >= 0 && (!kind.is_percent() || value <= 10_000)).then_some(value)
}

fn cleaned(text: &str) -> String {
    text.trim().chars().take(300).collect()
}

/// The rows a table's text says, with the start of each filled in from the one before.
pub fn parse_table(kind: RateKind, text: &str) -> Result<Vec<Rate>, StatutoryRefusal> {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
    let mut rows = Vec::new();
    let mut lower = 0_i64;
    for (index, line) in lines.iter().enumerate() {
        let number = index + 1;
        let (limit, rate) = line.split_once(';').ok_or(StatutoryRefusal::BadTable(number))?;
        let upper = match limit.trim() {
            "" | "-" => None,
            text => Some(amount(text).ok_or(StatutoryRefusal::BadTable(number))?),
        };
        let value = percent(rate)
            .filter(|value| *value <= 10_000)
            .ok_or(StatutoryRefusal::BadTable(number))?;
        if upper.is_none() != (index + 1 == lines.len()) || upper.is_some_and(|upper| upper < lower) {
            return Err(StatutoryRefusal::BrokenTable);
        }
        rows.push(Rate {
            id: 0,
            kind,
            code: String::new(),
            effective_from: laravel::time::civil::date(2000, 1, 1),
            lower,
            upper,
            value,
            source: String::new(),
            verified: false,
            note: String::new(),
        });
        lower = match (kind, upper) {
            (RateKind::Ter, Some(upper)) => upper + 1,
            (_, Some(upper)) => upper,
            (_, None) => lower,
        };
    }
    if rows.is_empty() {
        return Err(StatutoryRefusal::BrokenTable);
    }

    Ok(rows)
}

fn journal(action: AuditAction, subject: String, meta: serde_json::Value) -> AuditEntry {
    AuditEntry { action, subject, meta }
}

pub async fn add_rate(ports: &impl Ports, tenant: &Tenant, actor: &User, command: NewRate) -> Done<()> {
    let scope = TenantScope::of(tenant);
    let code = command.code.trim().to_owned();
    if command.kind.is_table() || !command.kind.code_allowed(&code) {
        return Ok(Err(StatutoryRefusal::BadRate));
    }
    let Some(value) = value_of(command.kind, &command.value) else {
        return Ok(Err(StatutoryRefusal::BadRate));
    };
    let source = cleaned(&command.source);
    if source.is_empty() {
        return Ok(Err(StatutoryRefusal::NeedsSource));
    }

    laravel::db::transaction(async |_| {
        if ports
            .statutes()
            .rate_exists(scope, command.kind, &code, command.effective_from)
            .await?
        {
            return Ok(Err(StatutoryRefusal::RateExists));
        }
        let row = Rate {
            id: 0,
            kind: command.kind,
            code: code.clone(),
            effective_from: command.effective_from,
            lower: 0,
            upper: None,
            value,
            source,
            verified: command.verified,
            note: cleaned(&command.note),
        };
        ports.statutes().add_rates(scope, &[row], &actor.sub).await?;
        let entry = journal(
            AuditAction::RatesAdded,
            format!("statutory:{}:{code}", command.kind.as_str()),
            json!({ "kind": command.kind.as_str(), "code": code, "effective_from": command.effective_from.to_string(), "rows": 1, "verified": command.verified }),
        );
        ports.journal().audit(tenant, actor, entry).await?;

        Ok(Ok(()))
    })
    .await
}

pub async fn add_table(ports: &impl Ports, tenant: &Tenant, actor: &User, command: NewTable) -> Done<usize> {
    let scope = TenantScope::of(tenant);
    let code = command.code.trim().to_owned();
    if !command.kind.is_table() || !command.kind.code_allowed(&code) {
        return Ok(Err(StatutoryRefusal::BadRate));
    }
    let source = cleaned(&command.source);
    if source.is_empty() {
        return Ok(Err(StatutoryRefusal::NeedsSource));
    }
    let rows = match parse_table(command.kind, &command.text) {
        Ok(rows) => rows,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let rows: Vec<Rate> = rows
        .into_iter()
        .map(|row| Rate {
            code: code.clone(),
            effective_from: command.effective_from,
            source: source.clone(),
            verified: command.verified,
            note: cleaned(&command.note),
            ..row
        })
        .collect();

    laravel::db::transaction(async |_| {
        if ports
            .statutes()
            .rate_exists(scope, command.kind, &code, command.effective_from)
            .await?
        {
            return Ok(Err(StatutoryRefusal::RateExists));
        }
        ports.statutes().add_rates(scope, &rows, &actor.sub).await?;
        let entry = journal(
            AuditAction::RatesAdded,
            format!("statutory:{}:{code}", command.kind.as_str()),
            json!({ "kind": command.kind.as_str(), "code": code, "effective_from": command.effective_from.to_string(), "rows": rows.len(), "verified": command.verified }),
        );
        ports.journal().audit(tenant, actor, entry).await?;

        Ok(Ok(rows.len()))
    })
    .await
}

/// Adds what the application starts with, except what the tenant has rows for already. Returns
/// how many rows it added.
pub async fn load_defaults(ports: &impl Ports, tenant: &Tenant, actor: &User) -> Done<usize> {
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        let held = ports.statutes().rates(scope).await?;
        let fresh: Vec<Rate> = defaults()
            .into_iter()
            .filter(|row| {
                !held.iter().any(|have| {
                    (have.kind, &have.code, have.effective_from) == (row.kind, &row.code, row.effective_from)
                })
            })
            .collect();
        if fresh.is_empty() {
            return Ok(Ok(0));
        }
        ports.statutes().add_rates(scope, &fresh, &actor.sub).await?;
        let entry = journal(
            AuditAction::DefaultsLoaded,
            "statutory:defaults".to_owned(),
            json!({ "rows": fresh.len() }),
        );
        ports.journal().audit(tenant, actor, entry).await?;

        Ok(Ok(fresh.len()))
    })
    .await
}
