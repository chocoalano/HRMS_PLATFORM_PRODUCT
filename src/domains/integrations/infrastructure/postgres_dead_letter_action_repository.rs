//! The record of what was set aside (`dead_letter_actions`), written through the shared code, which
//! also reads it for the outbox.

use crate::domains::integrations::domain::DeadLetter;
use crate::shared::events::{self, Discard};
use crate::shared::tenancy::TenantScope;

/// Call it in the transaction that marks the item.
pub async fn record(scope: TenantScope, letter: &DeadLetter, by: &Discard) -> laravel::Result<()> {
    events::record_discard(scope, letter.source.as_str(), letter.id, &letter.reference, by).await
}
