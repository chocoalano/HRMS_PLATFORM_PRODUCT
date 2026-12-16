//! The faces kept to check kiosk punches against. A face is biometric data: it is kept only for
//! someone who allowed it, as the numbers a provider made of a photo, never the photo itself.

use laravel::db;
use serde_json::json;

use crate::domains::attendance::application::ports::{Journal, Ports};
use crate::domains::attendance::domain::repositories::FaceRepository;
use crate::domains::attendance::domain::{
    AuditAction, AuditEntry, BiometricVerificationProvider, FaceFault, FaceRefusal, StoredFace,
};
use crate::domains::organization::{People as _, Ports as _};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

/// Keeps what the provider makes of the photo, in place of any face kept for the person before.
/// `consented` is that the person said yes; whoever records it answers for it.
pub async fn enroll(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    employee_id: u64,
    photo: &[u8],
    consented: bool,
) -> laravel::Result<Result<(), FaceRefusal>> {
    let scope = TenantScope::of(tenant);
    if !consented {
        return Ok(Err(FaceRefusal::NoConsent));
    }
    let provider = ports.biometrics();
    if !provider.present() {
        return Ok(Err(FaceRefusal::NoProvider));
    }
    let people = ports.organization().people().all(scope).await?;
    if !people.iter().any(|one| one.id == employee_id && !one.has_left) {
        return Ok(Err(FaceRefusal::UnknownEmployee));
    }
    let reference = match provider.enroll(photo).await {
        Ok(reference) => reference,
        Err(FaceFault::NoFace) => return Ok(Err(FaceRefusal::NoFace)),
        Err(FaceFault::Unavailable) => return Ok(Err(FaceRefusal::Unavailable)),
    };

    db::transaction(async |_| {
        let face = StoredFace {
            employee_id,
            provider: provider.name().to_owned(),
            reference,
            consented_by_sub: actor.sub.clone(),
            enrolled_at: laravel::now().timestamp(),
        };
        ports.faces().keep(scope, &face).await?;
        let entry = AuditEntry {
            action: AuditAction::FaceEnrolled,
            subject: format!("employee:{employee_id}"),
            meta: json!({ "provider": face.provider, "consent_recorded_by": actor.sub }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(Ok(()))
    })
    .await
}

/// Takes the face away at once. False when none was kept.
pub async fn remove(ports: &impl Ports, tenant: &Tenant, actor: &User, employee_id: u64) -> laravel::Result<bool> {
    let scope = TenantScope::of(tenant);

    db::transaction(async |_| {
        if !ports.faces().remove(scope, employee_id).await? {
            return Ok(false);
        }
        let entry = AuditEntry {
            action: AuditAction::FaceRemoved,
            subject: format!("employee:{employee_id}"),
            meta: json!({}),
        };
        ports.journal().audit(tenant, Some(actor), entry).await?;

        Ok(true)
    })
    .await
}
