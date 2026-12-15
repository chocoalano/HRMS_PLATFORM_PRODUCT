//! Machines and their PINs in PostgreSQL. The secret is encrypted with the application's key.

use laravel::model::{create, update};

use super::records::{AttendanceMachine as Row, MachinePin as PinRow};
use crate::domains::attendance::domain::repositories::MachineRepository;
use crate::domains::attendance::domain::{Machine, MachinePin};
use crate::shared::tenancy::TenantScope;

pub struct PostgresMachineRepository;

impl MachineRepository for PostgresMachineRepository {
    async fn machines(&self, scope: TenantScope) -> laravel::Result<Vec<Machine>> {
        let rows = Row::query()
            .filter(Row::tenant_id.eq(scope.id()))
            .order_by(Row::name.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(Machine::from).collect())
    }

    async fn find(&self, scope: TenantScope, id: u64) -> laravel::Result<Option<Machine>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::id.eq(id))
            .first()
            .await?;

        Ok(row.map(Machine::from))
    }

    async fn add(&self, scope: TenantScope, machine: Machine) -> laravel::Result<Machine> {
        let row = create!(Row {
            tenant_id: scope.id(),
            site_id: machine.site_id,
            name: machine.name,
            secret: machine.secret,
        })
        .await?;

        Ok(row.into())
    }

    async fn archive(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        let row = Row::tenant_id.eq(scope.id()) & Row::id.eq(id);
        update!(Row::query().filter(row) {
            archived_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(())
    }

    async fn seen(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        let row = Row::tenant_id.eq(scope.id()) & Row::id.eq(id);
        update!(Row::query().filter(row) {
            last_seen_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(())
    }

    async fn pins(&self, scope: TenantScope) -> laravel::Result<Vec<MachinePin>> {
        let rows = PinRow::query()
            .filter(PinRow::tenant_id.eq(scope.id()))
            .order_by(PinRow::pin.asc())
            .get()
            .await?;

        Ok(rows
            .into_iter()
            .map(|row| MachinePin {
                employee_id: row.employee_id,
                pin: row.pin,
            })
            .collect())
    }

    async fn set_pin(&self, scope: TenantScope, employee_id: u64, pin: Option<&str>) -> laravel::Result<()> {
        PinRow::query()
            .filter(PinRow::tenant_id.eq(scope.id()) & PinRow::employee_id.eq(employee_id))
            .delete()
            .await?;
        if let Some(pin) = pin {
            create!(PinRow {
                tenant_id: scope.id(),
                employee_id: employee_id,
                pin: pin.to_owned(),
            })
            .await?;
        }

        Ok(())
    }
}
