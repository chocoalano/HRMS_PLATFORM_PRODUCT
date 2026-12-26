//! What other domains may know of the deliveries: that something was sent for a request, and how it
//! stands. Neither what was sent nor what the receiver said leaves.

use laravel::time::Timestamp;

use crate::domains::integrations::application::ports::Ports;
use crate::domains::integrations::domain::repositories::DeliveryRepository;
use crate::shared::tenancy::TenantScope;

/// One delivery, as far as the trail's reader is told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeliveryLine {
    pub event_name: String,
    pub subject: String,
    /// `pending`, `accepted`, `failed`, `cancelled` or `discarded`.
    pub status: &'static str,
    pub attempts: u32,
    pub created_at: Timestamp,
}

/// The deliveries one correlation id caused, the oldest first.
pub async fn deliveries_of(
    ports: &impl Ports,
    scope: TenantScope,
    correlation_id: &str,
) -> laravel::Result<Vec<DeliveryLine>> {
    let found = ports.deliveries().by_correlation(scope, correlation_id).await?;

    Ok(found
        .into_iter()
        .map(|delivery| DeliveryLine {
            event_name: delivery.event_name,
            subject: delivery.subject,
            status: delivery.status.as_str(),
            attempts: delivery.attempts,
            created_at: delivery.created_at,
        })
        .collect())
}
