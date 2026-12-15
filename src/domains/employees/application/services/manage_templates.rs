//! The letters HR writes once and fills in per employee.

use laravel::db;
use serde_json::json;

use crate::domains::employees::application::ports::{Journal, Ports};
use crate::domains::employees::domain::repositories::SignatureRepository;
use crate::domains::employees::domain::{
    AuditAction, AuditEntry, PLACEHOLDERS, Template, TemplateDetails, placeholders,
};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

/// Why a template is not kept.
pub enum TemplateRefusal {
    /// It asks for values nothing can fill.
    Unknown(Vec<String>),
    NameTaken,
}

pub async fn list(ports: &impl Ports, scope: TenantScope) -> laravel::Result<Vec<Template>> {
    ports.signatures().templates(scope).await
}

/// Keeps a new template, or changes the one with `id` (`404` when there is none).
pub async fn save(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: Option<u64>,
    details: TemplateDetails,
) -> laravel::Result<Result<(), TemplateRefusal>> {
    let scope = TenantScope::of(tenant);
    let unknown: Vec<String> = placeholders(&details.body)
        .into_iter()
        .filter(|name| !PLACEHOLDERS.contains(name))
        .map(str::to_owned)
        .collect();
    if !unknown.is_empty() {
        return Ok(Err(TemplateRefusal::Unknown(unknown)));
    }
    if let Some(id) = id {
        laravel::abort_unless(ports.signatures().template(scope, id).await?.is_some(), 404)?;
    }

    let saved = db::transaction(async |_| {
        let id = match id {
            Some(id) => {
                ports.signatures().save_template(scope, id, &details).await?;
                id
            }
            None => ports.signatures().add_template(scope, &details).await?,
        };
        let entry = entry(AuditAction::TemplateSaved, id, &details.name);
        ports.journal().audit(tenant, Some(actor), entry).await
    })
    .await;

    match saved {
        Ok(()) => Ok(Ok(())),
        Err(error) if db::is_unique_violation(&error) => Ok(Err(TemplateRefusal::NameTaken)),
        Err(error) => Err(error),
    }
}

/// Takes the template away. Letters already made from it keep their own text.
pub async fn remove(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> laravel::Result<()> {
    let scope = TenantScope::of(tenant);
    let Some(template) = ports.signatures().template(scope, id).await? else {
        return laravel::abort_unless(false, 404);
    };

    db::transaction(async |_| {
        ports.signatures().remove_template(scope, id).await?;
        let entry = entry(AuditAction::TemplateRemoved, id, &template.details.name);
        ports.journal().audit(tenant, Some(actor), entry).await
    })
    .await
}

fn entry(action: AuditAction, id: u64, name: &str) -> AuditEntry {
    AuditEntry {
        action,
        subject: name.to_owned(),
        meta: json!({ "template": id }),
        before: None,
        after: None,
    }
}
