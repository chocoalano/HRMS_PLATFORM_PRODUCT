//! Machines and their PINs in PostgreSQL. The secret is encrypted with the application's key.

use laravel::db::Json;
use laravel::model::{create, update};

use super::records::{AttendanceMachine as Row, MachineLogProfile as ProfileRow, MachinePin as PinRow};
use crate::domains::attendance::domain::repositories::MachineRepository;
use crate::domains::attendance::domain::{LogMapping, LogProfile, Machine, MachinePin, Push};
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
            serial_number: machine.push.as_ref().map(|push| push.serial.clone()),
            allowed_networks: machine.push.as_ref().map(|push| push.networks.clone()),
            reads_status: machine.push.as_ref().is_some_and(|push| push.reads_status),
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

    async fn set_push(&self, scope: TenantScope, id: u64, push: Option<&Push>) -> laravel::Result<()> {
        let row = Row::tenant_id.eq(scope.id()) & Row::id.eq(id);
        update!(Row::query().filter(row) {
            serial_number: push.map(|push| push.serial.clone()),
            allowed_networks: push.map(|push| push.networks.clone()),
            reads_status: push.is_some_and(|push| push.reads_status),
        })
        .await?;

        Ok(())
    }

    async fn heard(
        &self,
        scope: TenantScope,
        id: u64,
        stamp: Option<&str>,
        unknown_pins: &[String],
    ) -> laravel::Result<()> {
        let row = Row::tenant_id.eq(scope.id()) & Row::id.eq(id);
        update!(Row::query().filter(row) {
            upload_stamp: stamp.map(str::to_owned),
            unknown_pins: Some(Json(unknown_pins.to_vec())),
        })
        .await?;

        Ok(())
    }

    async fn clock_set(&self, scope: TenantScope, id: u64) -> laravel::Result<()> {
        let row = Row::tenant_id.eq(scope.id()) & Row::id.eq(id);
        update!(Row::query().filter(row) {
            clock_set_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(())
    }

    async fn resend(&self, scope: TenantScope, id: u64, asked: bool) -> laravel::Result<()> {
        let row = Row::tenant_id.eq(scope.id()) & Row::id.eq(id);
        update!(Row::query().filter(row) {
            upload_stamp: None::<String>,
            resend_asked: asked,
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

    async fn profiles(&self, scope: TenantScope) -> laravel::Result<Vec<LogProfile>> {
        let rows = ProfileRow::query()
            .filter(ProfileRow::tenant_id.eq(scope.id()))
            .order_by(ProfileRow::name.asc())
            .get()
            .await?;

        Ok(rows.into_iter().map(LogProfile::from).collect())
    }

    async fn save_profile(&self, scope: TenantScope, name: &str, mapping: &LogMapping) -> laravel::Result<LogProfile> {
        ProfileRow::query()
            .filter(ProfileRow::tenant_id.eq(scope.id()) & ProfileRow::name.eq(name))
            .delete()
            .await?;
        let row = create!(ProfileRow {
            tenant_id: scope.id(),
            name: name.to_owned(),
            mapping: Json(mapping.clone()),
        })
        .await?;

        Ok(row.into())
    }

    async fn remove_profile(&self, scope: TenantScope, id: u64) -> laravel::Result<bool> {
        let mine = ProfileRow::tenant_id.eq(scope.id()) & ProfileRow::id.eq(id);
        let found = ProfileRow::query().filter(mine).first().await?.is_some();
        ProfileRow::query()
            .filter(ProfileRow::tenant_id.eq(scope.id()) & ProfileRow::id.eq(id))
            .delete()
            .await?;

        Ok(found)
    }
}
