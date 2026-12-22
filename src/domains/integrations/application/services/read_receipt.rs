//! Where receipts are read, and the reading of one. The reader is off until someone who may declares
//! that receipt files may leave the application; every file that does is noted in the audit trail,
//! by what it is and never by what it holds.

use serde_json::json;

use crate::domains::integrations::application::commands::ReaderCommand;
use crate::domains::integrations::application::ports::{Journal, Ports, ReceiptReader};
use crate::domains::integrations::domain::policies::{SECRET_MAX, SECRET_MIN, check_url};
use crate::domains::integrations::domain::receipt::{READER_DECLARATION, digest};
use crate::domains::integrations::domain::repositories::{Declared, ReaderRepository, ReaderSave};
use crate::domains::integrations::domain::{
    AuditAction, AuditEntry, IntegrationRefusal, ReaderProvider, ReaderSettings, Reading, ReceiptFile, Unread,
};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

type Done<T> = laravel::Result<Result<T, IntegrationRefusal>>;

pub async fn settings(ports: &impl Ports, scope: TenantScope) -> laravel::Result<ReaderSettings> {
    Ok(ports.readers().settings(scope).await?.unwrap_or_default())
}

/// Saves where receipts are read. Switching the reader on takes a declaration, which is kept with
/// who made it and when; the secret is sealed and never read back to a page.
pub async fn save(ports: &impl Ports, tenant: &Tenant, actor: &User, command: ReaderCommand) -> Done<ReaderSettings> {
    let scope = TenantScope::of(tenant);
    let secret = command
        .secret
        .map(|secret| secret.trim().to_owned())
        .filter(|secret| !secret.is_empty());
    if secret
        .as_ref()
        .is_some_and(|secret| !(SECRET_MIN..=SECRET_MAX).contains(&secret.chars().count()))
    {
        return Ok(Err(IntegrationRefusal::WeakSecret));
    }
    let url = match (
        command.provider,
        command.url.as_deref().map(str::trim).filter(|url| !url.is_empty()),
    ) {
        (ReaderProvider::HttpV1, None) => return Ok(Err(IntegrationRefusal::NoReaderUrl)),
        (_, None) => None,
        (_, Some(url)) => match check_url(url, ports.strict()) {
            Ok(url) => Some(url),
            Err(refusal) => return Ok(Err(IntegrationRefusal::BadUrl(refusal))),
        },
    };

    laravel::db::transaction(async |_| {
        let held = ports.readers().settings(scope).await?.unwrap_or_default();
        if command.provider == ReaderProvider::HttpV1 && secret.is_none() && !held.has_secret {
            return Ok(Err(IntegrationRefusal::WeakSecret));
        }
        // The declaration is about who the files go to, so another outside service needs it anew.
        let elsewhere = command.provider == ReaderProvider::HttpV1
            && (held.provider != ReaderProvider::HttpV1 || held.url.as_deref() != url.as_ref().map(|url| url.as_str()));
        let declaring = command.enabled && (!held.enabled || elsewhere);
        if declaring && !command.declared {
            return Ok(Err(IntegrationRefusal::NeedsDeclaration));
        }
        let declaration = declaring.then(|| Declared {
            by_sub: actor.sub.clone(),
            at: laravel::now().timestamp(),
            version: READER_DECLARATION.to_owned(),
        });
        ports
            .readers()
            .save(
                scope,
                &ReaderSave {
                    enabled: command.enabled,
                    provider: command.provider,
                    url: url.as_ref().map(|url| url.as_str().to_owned()),
                    secret: secret.clone(),
                    sandbox: command.sandbox,
                    declaration: declaration.clone(),
                },
            )
            .await?;
        let entry = AuditEntry {
            action: AuditAction::ReaderSaved,
            subject: "integrations:receipt_reader".to_owned(),
            meta: json!({
                "enabled": command.enabled,
                "provider": command.provider.as_str(),
                "host": url.as_ref().and_then(|url| url.host_str()),
                "secret_changed": secret.is_some(),
                "declared": declaration.as_ref().map(|declared| declared.version.clone()),
            }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(ports.readers().settings(scope).await?.unwrap_or_default()))
    })
    .await
}

/// Reads a receipt, when the tenant has the reader on, and says so in the audit trail first: the
/// file's size, its SHA-256 and where it goes, never its contents. A reader that fails leaves the
/// person with the form as it was.
pub async fn read(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    file: &ReceiptFile<'_>,
) -> laravel::Result<Result<Reading, Unread>> {
    let scope = TenantScope::of(tenant);
    let Some(target) = ports.readers().target(scope).await? else {
        return Ok(Err(Unread::Disabled));
    };
    let entry = AuditEntry {
        action: AuditAction::ReceiptSent,
        subject: "integrations:receipt_reader".to_owned(),
        meta: json!({
            "provider": target.provider.as_str(),
            "host": target.url.as_deref().and_then(|url| url::Url::parse(url).ok()).and_then(|url| url.host_str().map(str::to_owned)),
            "sha256": digest(file.contents),
            "bytes": file.contents.len(),
        }),
    };
    ports.journal().audit(tenant, Some(actor), entry).await?;

    Ok(ports.reader().read(&target, file).await)
}
