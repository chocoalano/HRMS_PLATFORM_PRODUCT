//! The receipt reader of the tenant, as integrations has it.

use crate::domains::integrations::{self, ReceiptFile, Unread};
use crate::domains::reimbursement::application::commands::Receipt;
use crate::domains::reimbursement::application::ports::Reader;
use crate::domains::reimbursement::domain::{ReceiptReading, Unreadable};
use crate::shared::auth::User;
use crate::shared::tenancy::Tenant;

pub struct ReceiptReaders;

impl Reader for ReceiptReaders {
    async fn read(
        &self,
        tenant: &Tenant,
        actor: &User,
        receipt: &Receipt,
    ) -> laravel::Result<Result<ReceiptReading, Unreadable>> {
        let ports = integrations::ports();
        let file = ReceiptFile {
            name: &receipt.name,
            contents: &receipt.contents,
        };
        let provider = integrations::read_receipt::settings(&ports, crate::shared::tenancy::TenantScope::of(tenant))
            .await?
            .provider
            .as_str()
            .to_owned();
        let read = integrations::read_receipt::read(&ports, tenant, actor, &file).await?;

        Ok(match read {
            Ok(reading) => Ok(ReceiptReading {
                provider,
                merchant: reading.merchant,
                date: reading.date,
                total: reading.total,
                confidence_bps: reading.confidence_bps,
            }),
            Err(Unread::Disabled) => Err(Unreadable::Disabled),
            Err(Unread::Failed) => Err(Unreadable::Failed),
        })
    }
}
