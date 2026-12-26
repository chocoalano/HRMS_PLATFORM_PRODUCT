//! Custom reports: saved as versions that are never changed, shared, and put away.

use serde_json::json;

use crate::domains::analytics::application::commands::SaveReport;
use crate::domains::analytics::application::ports::{Holders, Journal, Ports};
use crate::domains::analytics::application::services::derive_audience;
use crate::domains::analytics::domain::audience::Audience;
use crate::domains::analytics::domain::datasets::{allowlist, allowlists};
use crate::domains::analytics::domain::events::REPORT_SAVED;
use crate::domains::analytics::domain::fields::Field;
use crate::domains::analytics::domain::report::{NAME_LENGTH, NewReport, Report, ReportRefusal, Visibility, validate};
use crate::domains::analytics::domain::repositories::ReportRepository;
use crate::domains::analytics::domain::{AuditAction, AuditEntry};
use crate::shared::auth::User;
use crate::shared::auth::access::permission;
use crate::shared::tenancy::{Tenant, TenantScope};

type Outcome = laravel::Result<Result<Report, ReportRefusal>>;

fn subject(public_id: &str) -> String {
    format!("analytics_report:{public_id}")
}

/// Whether the server knows the person to hold `analytics.manage`; what the caller says is not asked.
async fn manages(ports: &impl Ports, tenant: &Tenant, actor: &User) -> laravel::Result<bool> {
    let holders = ports.holders().holding(tenant, permission::ANALYTICS_MANAGE).await?;

    Ok(holders.contains(&actor.sub))
}

/// What the person may open of what was found: their own, and what was shared.
fn seen(found: Option<Report>, actor: &User) -> Result<Report, ReportRefusal> {
    found
        .filter(|report| report.definition.is_seen_by(&actor.sub))
        .ok_or(ReportRefusal::NotFound)
}

/// A report the person may change: seen, theirs, and not put away.
fn own(found: Option<Report>, actor: &User) -> Result<Report, ReportRefusal> {
    let report = seen(found, actor)?;
    if report.definition.owner_sub != actor.sub {
        return Err(ReportRefusal::NotOwner);
    }
    if report.definition.archived_at.is_some() {
        return Err(ReportRefusal::Archived);
    }

    Ok(report)
}

/// The fields one dataset offers to someone composing a report.
#[derive(Clone, Debug)]
pub struct Offer {
    pub key: &'static str,
    pub fields: Vec<Field>,
}

/// What the report builder may offer this person: the datasets their view reaches, each with the
/// fields of its allowlist, and how far the view reaches.
#[derive(Clone, Debug)]
pub struct Offered {
    pub datasets: Vec<Offer>,
    pub audience: Audience,
    /// The branches a grant limits the person to; none when none does.
    pub branches: Vec<u64>,
}

/// The datasets and fields the person may build a report of. Someone whose view cannot be worked
/// out is offered nothing.
pub async fn offers(ports: &impl Ports, tenant: &Tenant, actor: &User) -> laravel::Result<Offered> {
    let Ok(scoped) = derive_audience::run(ports, tenant, actor).await? else {
        return Ok(Offered {
            datasets: Vec::new(),
            audience: Audience::Own,
            branches: Vec::new(),
        });
    };
    let datasets = allowlists()
        .into_iter()
        .filter(|allowed| allowed.spec.open_to(scoped.audience).is_ok())
        .map(|allowed| Offer {
            key: allowed.key(),
            fields: allowed.fields().collect(),
        })
        .collect();

    Ok(Offered {
        datasets,
        audience: scoped.audience,
        branches: scoped.branches,
    })
}

/// The reports the person may open: their own and those shared, the newest first.
pub async fn list(ports: &impl Ports, tenant: &Tenant, actor: &User, archived: bool) -> laravel::Result<Vec<Report>> {
    ports
        .definitions()
        .visible_to(TenantScope::of(tenant), &actor.sub, archived)
        .await
}

/// The report at its latest version.
pub async fn open(ports: &impl Ports, tenant: &Tenant, actor: &User, public_id: &str) -> Outcome {
    let found = ports.definitions().find(TenantScope::of(tenant), public_id).await?;

    Ok(seen(found, actor))
}

/// The report as it was at one of its versions, which is what a run of it points at.
pub async fn open_version(ports: &impl Ports, tenant: &Tenant, actor: &User, public_id: &str, version: u32) -> Outcome {
    let found = ports
        .definitions()
        .find_version(TenantScope::of(tenant), public_id, version)
        .await?;

    Ok(seen(found, actor))
}

/// Saves a report: a new private one, or the next version of one of the person's own. Saving what is
/// saved already writes nothing; a new name alone is kept without a new version.
pub async fn save(ports: &impl Ports, tenant: &Tenant, actor: &User, command: SaveReport) -> Outcome {
    let scope = TenantScope::of(tenant);
    let name = command.name.trim().to_owned();
    if name.is_empty() {
        return Ok(Err(ReportRefusal::NameBlank));
    }
    if name.chars().count() > NAME_LENGTH {
        return Ok(Err(ReportRefusal::NameTooLong));
    }
    let Some(list) = allowlist(&command.spec.dataset) else {
        return Ok(Err(ReportRefusal::UnknownDataset));
    };
    let checked = match validate(&command.spec, &list) {
        Ok(checked) => checked,
        Err(refusal) => return Ok(Err(refusal)),
    };

    laravel::db::transaction(async |_| {
        ports.definitions().lock(scope).await?;

        let (report, new_version) = match &command.id {
            None => {
                let new = NewReport {
                    name: name.clone(),
                    owner_sub: actor.sub.clone(),
                    spec: command.spec.clone(),
                };
                (ports.definitions().create(scope, new).await?, true)
            }
            Some(id) => {
                let found = ports.definitions().find(scope, id).await?;
                let held = match own(found, actor) {
                    Ok(held) => held,
                    Err(refusal) => return Ok(Err(refusal)),
                };
                if held.definition.visibility == Visibility::Shared && !manages(ports, tenant, actor).await? {
                    return Ok(Err(ReportRefusal::NeedsManage));
                }
                let new_version = held.version.spec != command.spec;
                if !new_version && held.definition.name == name {
                    return Ok(Ok(held));
                }

                if held.definition.name != name {
                    ports.definitions().rename(scope, held.definition.id, &name).await?;
                }
                let report = if new_version {
                    ports
                        .definitions()
                        .add_version(scope, held.definition.id, &command.spec, &actor.sub)
                        .await?
                } else {
                    Report {
                        definition: crate::domains::analytics::domain::report::Definition {
                            name: name.clone(),
                            ..held.definition
                        },
                        version: held.version,
                    }
                };
                (report, new_version)
            }
        };

        let public_id = &report.definition.public_id;
        let entry = AuditEntry {
            action: AuditAction::ReportSaved,
            subject: subject(public_id),
            meta: json!({
                "report": public_id,
                "name": report.definition.name,
                "version": report.version.version,
                "fields": checked.field_count,
            }),
        };
        ports.journal().audit(tenant, actor, entry).await?;
        if new_version {
            ports
                .journal()
                .publish(
                    tenant,
                    actor,
                    REPORT_SAVED,
                    &subject(public_id),
                    json!({
                        "report_id": public_id,
                        "version": report.version.version,
                        "dataset": report.version.spec.dataset,
                        "class": checked.class,
                        "visibility": report.definition.visibility.as_str(),
                    }),
                )
                .await?;
        }

        Ok(Ok(report))
    })
    .await
}

/// Shares a report with everyone who may view analytics, or takes it back. Only those who manage
/// analytics share; anyone may take back their own.
pub async fn share(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    public_id: &str,
    visibility: Visibility,
) -> Outcome {
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        ports.definitions().lock(scope).await?;
        let found = ports.definitions().find(scope, public_id).await?;
        let held = match own(found, actor) {
            Ok(held) => held,
            Err(refusal) => return Ok(Err(refusal)),
        };
        if held.definition.visibility == visibility {
            return Ok(Ok(held));
        }
        if visibility == Visibility::Shared && !manages(ports, tenant, actor).await? {
            return Ok(Err(ReportRefusal::NeedsManage));
        }

        ports
            .definitions()
            .set_visibility(scope, held.definition.id, visibility)
            .await?;
        let entry = AuditEntry {
            action: AuditAction::ReportShared,
            subject: subject(public_id),
            meta: json!({
                "report": public_id,
                "from": held.definition.visibility.as_str(),
                "to": visibility.as_str(),
            }),
        };
        ports.journal().audit(tenant, actor, entry).await?;

        Ok(Ok(Report {
            definition: crate::domains::analytics::domain::report::Definition {
                visibility,
                ..held.definition
            },
            version: held.version,
        }))
    })
    .await
}

/// Puts a report away: the owner's, or a shared one by someone who manages analytics. Its versions
/// stay, and so do the runs that point at them.
pub async fn archive(ports: &impl Ports, tenant: &Tenant, actor: &User, public_id: &str) -> Outcome {
    let scope = TenantScope::of(tenant);

    laravel::db::transaction(async |_| {
        ports.definitions().lock(scope).await?;
        let found = ports.definitions().find(scope, public_id).await?;
        let held = match seen(found, actor) {
            Ok(held) => held,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let may = held.definition.owner_sub == actor.sub
            || (held.definition.visibility == Visibility::Shared && manages(ports, tenant, actor).await?);
        if !may {
            return Ok(Err(ReportRefusal::NotOwner));
        }
        if held.definition.archived_at.is_some() {
            return Ok(Ok(held));
        }

        ports.definitions().archive(scope, held.definition.id).await?;
        let entry = AuditEntry {
            action: AuditAction::ReportArchived,
            subject: subject(public_id),
            meta: json!({ "report": public_id, "version": held.version.version }),
        };
        ports.journal().audit(tenant, actor, entry).await?;

        // Read again, for the time it was put away.
        let report = ports.definitions().find(scope, public_id).await?;

        Ok(report.ok_or(ReportRefusal::NotFound))
    })
    .await
}
