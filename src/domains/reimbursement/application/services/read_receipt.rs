//! Reading a receipt before the claim is made. What the reader finds is kept as a proposal under the
//! file's SHA-256, for the person it was read for; the claim form may fill itself from it, and an
//! approver is shown it beside the claim. Nothing a reader says is ever taken as a fact.

use crate::domains::organization::manage_delegations;
use crate::domains::reimbursement::application::commands::Receipt;
use crate::domains::reimbursement::application::ports::{Journal, Ports, Reader};
use crate::domains::reimbursement::domain::repositories::ReimbursementRepository;
use crate::domains::reimbursement::domain::{
    AuditAction, AuditEntry, MAX_RECEIPT_BYTES, ReceiptReading, ReimbursementRefusal, Unreadable,
};
use crate::shared::auth::User;
use crate::shared::tenancy::{Tenant, TenantScope};

/// What a reading came to.
#[derive(Debug, PartialEq, Eq)]
pub enum Proposal {
    Read(ReceiptReading),
    /// There is none, and the claim is made as it would be without one.
    Without(Unreadable),
}

/// The SHA-256 a reading is kept under.
pub fn digest(contents: &[u8]) -> String {
    crate::domains::integrations::digest(contents)
}

/// Reads a receipt for the person who is about to claim. A reader that is off, down, or does not
/// recognise the receipt leaves them with the form as it was.
pub async fn read(
    ports: &impl Ports,
    tenant: &Tenant,
    actor: &User,
    receipt: &Receipt,
) -> laravel::Result<Result<Proposal, ReimbursementRefusal>> {
    let scope = TenantScope::of(tenant);
    let Some(person) = manage_delegations::person_of(ports.organization(), scope, actor.id).await? else {
        return Ok(Err(ReimbursementRefusal::NoRecord));
    };
    if receipt.contents.is_empty() || receipt.contents.len() > MAX_RECEIPT_BYTES {
        return Ok(Err(ReimbursementRefusal::BadReceipt));
    }
    let reading = match ports.reader().read(tenant, actor, receipt).await? {
        Ok(reading) if reading.is_empty() => return Ok(Ok(Proposal::Without(Unreadable::Nothing))),
        Ok(reading) => reading,
        Err(why) => return Ok(Ok(Proposal::Without(why))),
    };
    let sha256 = digest(&receipt.contents);
    laravel::db::transaction(async |_| {
        ports.reimbursement().lock(scope, person.id).await?;
        ports
            .reimbursement()
            .keep_reading(scope, person.id, &sha256, &reading)
            .await?;
        // What was read is a proposal about the person's own spending: the audit says that it was
        // kept and under which file, not what it said.
        let entry = AuditEntry {
            action: AuditAction::ReceiptRead,
            subject: format!("reimbursement_receipt:{sha256}"),
            meta: serde_json::json!({ "provider": reading.provider, "has_total": reading.total.is_some() }),
        };
        ports.journal().audit(tenant, Some(actor), entry).await
    })
    .await?;

    Ok(Ok(Proposal::Read(reading)))
}
