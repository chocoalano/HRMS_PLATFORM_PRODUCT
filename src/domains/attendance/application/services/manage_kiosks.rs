//! Keeping the kiosks, and the tokens they are known by.

use laravel::db;
use serde_json::json;

use crate::domains::attendance::application::ports::{Journal, KioskDirectory, Ports};
use crate::domains::attendance::application::services::machine_punches::open_site;
use crate::domains::attendance::domain::repositories::{KioskRepository, SiteRepository};
use crate::domains::attendance::domain::{
    AuditAction, AuditEntry, BiometricVerificationProvider, FacePolicy, Kiosk, KioskRefusal,
};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

/// A kiosk, and the token it was just given. Nobody is shown the token again.
pub struct Issued {
    pub kiosk: Kiosk,
    pub token: String,
}

fn audit(action: AuditAction, id: u64, meta: serde_json::Value) -> AuditEntry {
    AuditEntry {
        action,
        subject: format!("kiosk:{id}"),
        meta,
    }
}

pub async fn register(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    name: &str,
    site_id: u64,
    policy: FacePolicy,
) -> laravel::Result<Result<Issued, KioskRefusal>> {
    let scope = TenantScope::of(tenant);
    if policy == FacePolicy::Verify && !ports.biometrics().present() {
        return Ok(Err(KioskRefusal::NoProvider));
    }

    db::transaction(async |_| {
        ports.sites().lock(scope).await?;
        if open_site(ports, scope, site_id).await?.is_none() {
            return Ok(Err(KioskRefusal::UnknownSite));
        }
        let kiosk = ports.kiosks().add(scope, name.trim(), site_id, policy).await?;
        let meta = json!({ "site_id": site_id, "face_policy": policy });
        ports
            .journal()
            .audit(tenant, Some(actor), audit(AuditAction::KioskAdded, kiosk.id, meta))
            .await?;
        let token = ports.kiosk_directory().issue(tenant, kiosk.id).await?;

        Ok(Ok(Issued { kiosk, token }))
    })
    .await
}

pub async fn change(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: u64,
    name: &str,
    policy: FacePolicy,
) -> laravel::Result<Result<(), KioskRefusal>> {
    let scope = TenantScope::of(tenant);
    if policy == FacePolicy::Verify && !ports.biometrics().present() {
        return Ok(Err(KioskRefusal::NoProvider));
    }

    db::transaction(async |_| {
        if !open(ports, scope, id).await? {
            return Ok(Err(KioskRefusal::NotFound));
        }
        ports.kiosks().change(scope, id, name.trim(), policy).await?;
        let meta = json!({ "face_policy": policy });
        ports
            .journal()
            .audit(tenant, Some(actor), audit(AuditAction::KioskChanged, id, meta))
            .await?;

        Ok(Ok(()))
    })
    .await
}

/// Gives the kiosk a new token. The old one stops working at once.
pub async fn renew(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    id: u64,
) -> laravel::Result<Result<String, KioskRefusal>> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        if !open(ports, scope, id).await? {
            return Ok(Err(KioskRefusal::NotFound));
        }
        ports
            .journal()
            .audit(
                tenant,
                Some(actor),
                audit(AuditAction::KioskTokenRenewed, id, json!({})),
            )
            .await?;

        Ok(Ok(ports.kiosk_directory().issue(tenant, id).await?))
    })
    .await
}

pub async fn retire(ports: &impl Ports, tenant: &Tenant, actor: &User, id: u64) -> laravel::Result<bool> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        if !open(ports, scope, id).await? {
            return Ok(false);
        }
        ports.kiosks().archive(scope, id).await?;
        ports
            .journal()
            .audit(tenant, Some(actor), audit(AuditAction::KioskArchived, id, json!({})))
            .await?;
        ports.kiosk_directory().release(tenant, id).await?;

        Ok(true)
    })
    .await
}

async fn open(ports: &impl Ports, scope: TenantScope, id: u64) -> laravel::Result<bool> {
    Ok(ports
        .kiosks()
        .find(scope, id)
        .await?
        .is_some_and(|kiosk| !kiosk.archived))
}
