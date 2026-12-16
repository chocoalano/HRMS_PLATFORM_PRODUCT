//! The central list of kiosk tokens, and the company each belongs to. Only what a token hashes to
//! is kept, under the application's key, so that reading the table gives nobody a token.

use laravel::model::{create, update};
use laravel::str;

use super::records::KioskToken as Row;
use crate::domains::attendance::application::ports::KioskDirectory;
use crate::shared::events::hmac_hex;
use crate::shared::tenancy::Tenant;

pub struct PostgresKioskDirectory;

/// What a token is looked up by.
fn hashed(token: &str) -> String {
    let config = laravel::config();
    let key = config.app.key.as_deref().expect("the application has a key");

    hmac_hex(key, format!("kiosk token\n{token}").as_bytes())
}

impl KioskDirectory for PostgresKioskDirectory {
    async fn owner(&self, token: &str) -> laravel::Result<Option<(Tenant, u64)>> {
        let Some(row) = Row::first_where(Row::token_hash.eq(hashed(token))).await? else {
            return Ok(None);
        };
        let tenant = Tenant::find(row.tenant_id).await?;

        Ok(tenant.map(|tenant| (tenant, row.kiosk_id)))
    }

    async fn issue(&self, tenant: &Tenant, kiosk_id: u64) -> laravel::Result<String> {
        let token = format!("hkd_{}", str::random(40));
        let token_hash = hashed(&token);
        let held = Row::first_where(Row::tenant_id.eq(tenant.id) & Row::kiosk_id.eq(kiosk_id)).await?;
        match held {
            Some(held) => {
                update!(Row::query().filter(Row::id.eq(held.id)) { token_hash }).await?;
            }
            None => {
                create!(Row {
                    token_hash: token_hash,
                    tenant_id: tenant.id,
                    kiosk_id: kiosk_id,
                })
                .await?;
            }
        }

        Ok(token)
    }

    async fn release(&self, tenant: &Tenant, kiosk_id: u64) -> laravel::Result<()> {
        Row::query()
            .filter(Row::tenant_id.eq(tenant.id) & Row::kiosk_id.eq(kiosk_id))
            .delete()
            .await?;

        Ok(())
    }
}
