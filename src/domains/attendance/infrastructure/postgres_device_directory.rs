//! The central list of serial numbers, and the company each belongs to.

use laravel::model::{create, update};

use super::records::AttendanceDevice as Row;
use crate::domains::attendance::application::ports::Directory;
use crate::shared::tenancy::Tenant;

pub struct PostgresDeviceDirectory;

impl Directory for PostgresDeviceDirectory {
    async fn owner(&self, serial: &str) -> laravel::Result<Option<(Tenant, u64)>> {
        let Some(row) = Row::first_where(Row::serial_number.eq(serial)).await? else {
            return Ok(None);
        };
        let tenant = Tenant::find(row.tenant_id).await?;

        Ok(tenant.map(|tenant| (tenant, row.machine_id)))
    }

    async fn claim(&self, tenant: &Tenant, machine_id: u64, serial: &str) -> laravel::Result<bool> {
        match Row::first_where(Row::serial_number.eq(serial)).await? {
            Some(row) if row.tenant_id != tenant.id => return Ok(false),
            Some(row) => {
                update!(Row::query().filter(Row::id.eq(row.id)) { machine_id }).await?;
            }
            None => {
                create!(Row {
                    serial_number: serial.to_owned(),
                    tenant_id: tenant.id,
                    machine_id: machine_id,
                })
                .await?;
            }
        }

        Ok(true)
    }

    async fn release(&self, tenant: &Tenant, machine_id: u64) -> laravel::Result<()> {
        Row::query()
            .filter(Row::tenant_id.eq(tenant.id) & Row::machine_id.eq(machine_id))
            .delete()
            .await?;

        Ok(())
    }
}
