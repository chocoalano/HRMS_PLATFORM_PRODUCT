//! Identity numbers in PostgreSQL, encrypted with the application's key.

use std::collections::HashMap;

use hmac::{Hmac, KeyInit, Mac};
use laravel::db;
use laravel::model::{create, update};
use sha2::Sha256;

use super::records::{EmployeeIdentity as Row, Sealed};
use crate::domains::employees::domain::EmployeeIdentity;
use crate::domains::employees::domain::repositories::IdentityRepository;
use crate::shared::tenancy::TenantScope;

pub struct PostgresIdentityRepository;

/// The application's key first, then the ones rotated out.
fn keys() -> Vec<String> {
    let config = laravel::config();

    config
        .app
        .key
        .iter()
        .chain(&config.app.previous_keys)
        .cloned()
        .collect()
}

/// A keyed hash of the NIK, different in every tenant. Without the key, a NIK cannot be worked back
/// from it by trying them all.
fn index(key: &str, scope: TenantScope, nik: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).expect("HMAC takes a key of any length");
    mac.update(format!("employee-nik:{}:{nik}", scope.id()).as_bytes());

    mac.finalize()
        .into_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(in crate::domains::employees) fn current_index(scope: TenantScope, nik: &str) -> String {
    index(&keys()[0], scope, nik)
}

impl IdentityRepository for PostgresIdentityRepository {
    async fn of_employee(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<Option<EmployeeIdentity>> {
        let row = Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::employee_id.eq(employee_id))
            .first()
            .await?;

        Ok(row
            .and_then(|row| row.data)
            .map(|data| EmployeeIdentity::from(data.into_inner())))
    }

    async fn remove(&self, scope: TenantScope, employee_id: u64) -> laravel::Result<bool> {
        let theirs = Row::tenant_id.eq(scope.id()) & Row::employee_id.eq(employee_id);
        let held = Row::query().filter(theirs).exists().await?;
        if held {
            Row::query()
                .filter(Row::tenant_id.eq(scope.id()) & Row::employee_id.eq(employee_id))
                .delete()
                .await?;
        }

        Ok(held)
    }

    async fn all(&self, scope: TenantScope) -> laravel::Result<HashMap<u64, EmployeeIdentity>> {
        let rows = Row::query().filter(Row::tenant_id.eq(scope.id())).get().await?;

        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let data = row.data?.into_inner();

                Some((row.employee_id, EmployeeIdentity::from(data)))
            })
            .collect())
    }

    async fn save(&self, scope: TenantScope, employee_id: u64, identity: &EmployeeIdentity) -> laravel::Result<()> {
        let nik_index = identity.nik.as_deref().map(|nik| current_index(scope, nik));
        let sealed = Sealed::from(identity);
        let mine = Row::tenant_id.eq(scope.id()) & Row::employee_id.eq(employee_id);

        match Row::query().filter(mine).first().await? {
            Some(mut row) => {
                update!(row {
                    data: sealed,
                    nik_index: nik_index,
                })
                .await?;
            }
            None => {
                create!(Row {
                    tenant_id: scope.id(),
                    employee_id: employee_id,
                    data: sealed,
                    nik_index: nik_index,
                })
                .await?;
            }
        }

        Ok(())
    }

    async fn holding_nik(&self, scope: TenantScope, nik: &str) -> laravel::Result<Vec<u64>> {
        // A record written before the key was rotated is indexed with the earlier one.
        let indexes: Vec<Option<String>> = keys().iter().map(|key| Some(index(key, scope, nik))).collect();

        Row::query()
            .filter(Row::tenant_id.eq(scope.id()) & Row::nik_index.is_in(indexes))
            .pluck(Row::employee_id)
            .await
    }

    async fn take_nik(&self, scope: TenantScope, nik: &str) -> laravel::Result<()> {
        let index = current_index(scope, nik);
        // The two-key form keeps these apart from the turns taken on a person's id.
        db::query!("SELECT pg_advisory_xact_lock(1, hashtext({index}))")
            .statement()
            .await?;

        Ok(())
    }
}
