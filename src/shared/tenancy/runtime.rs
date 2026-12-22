//! The one door to a tenant's database.
//!
//! The central database holds accounts, tenants and the framework's own tables. Each tenant's HR
//! data is in the `hrms` schema of that tenant's database, which the platform provisions and
//! migrates. HRMS only reads and writes rows there, signed in as a role that may open that one
//! database and nothing else.
//!
//! Nothing here is global state: [`run`] makes the tenant's database the destination of queries for
//! the work given to it, and only for that. Outside it, a query on tenant data goes to the central
//! database, which has no such tables, and fails.
//!
//! A query is tied to a connection when it is built, so build queries inside the closure.

use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};

use laravel::config::Section;
use laravel::config::app::Environment;
use laravel::config::database::ConnectionConfig;
use laravel::db;
use laravel::db::sqlx::AssertSqlSafe;
use laravel::time::ToSpan;

use crate::shared::tenancy::{Tenant, TenantScope, zone};

pub use crate::shared::database::CENTRAL;

const NOT_READY: &str = "Organisasi sedang disiapkan. Coba lagi sebentar.";
const MISMATCH: &str = "tenant identity mismatch";
/// The newest file in `database/tenant/`, which a database must have recorded to be served. A test
/// holds this to the folder.
pub const NEWEST_MIGRATION: &str = "2026_12_18_230000_create_dead_letter_actions";

/// How to reach tenant databases. Only the database and the role differ between tenants.
#[derive(Clone, Section)]
pub struct Tenancy {
    /// The one password every tenant's runtime role signs in with; the platform sets the same one.
    #[env("TENANCY_SHARED_PASSWORD", required)]
    pub shared_password: String,
    #[env("TENANCY_DB_HOST", default = "127.0.0.1")]
    pub host: String,
    #[env("TENANCY_DB_PORT", default = 5432)]
    pub port: u16,
    #[env("TENANCY_DB_SSLMODE", default = "prefer")]
    pub sslmode: String,
    /// The platform's `TENANCY_PREFIX`: it starts the name of every tenant database and role.
    #[env("TENANCY_PREFIX", default = "esas")]
    pub prefix: String,
    /// Connections one tenant's pool may hold.
    #[env("TENANCY_POOL_MAX", default = 3)]
    pub pool_max: u32,
    /// Seconds before an idle connection is closed.
    #[env("TENANCY_POOL_IDLE_TIMEOUT", default = 60)]
    pub pool_idle_timeout: i64,
    /// Tenant pools kept at once; the one unused the longest makes room. A pool that work is using
    /// is never dropped, so for a while there can be more.
    #[env("TENANCY_POOL_LIMIT", default = 50)]
    pub pool_limit: usize,
}

impl Tenancy {
    /// [`check`](Self::check), and in production a connection that proves it reached the server it
    /// asked for (PRD §4.3): the shared password goes over it.
    pub fn check_for(&self, environment: &Environment) -> Result<(), TenancyError> {
        self.check()?;

        if environment.is_production() && self.sslmode != "verify-full" {
            return Err(TenancyError::WeakTransport(self.sslmode.clone()));
        }

        Ok(())
    }

    /// Refuses a shared password the platform would not have set. It goes into connection URLs, so
    /// other characters would change what they mean.
    pub fn check(&self) -> Result<(), TenancyError> {
        let usable = self.shared_password.len() >= 24
            && self
                .shared_password
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'));

        if usable {
            Ok(())
        } else {
            Err(TenancyError::WeakSharedPassword)
        }
    }
}

impl fmt::Debug for Tenancy {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Tenancy")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("prefix", &self.prefix)
            .field("shared_password", &"<redacted>")
            .finish_non_exhaustive()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum TenancyError {
    #[error("`TENANCY_SHARED_PASSWORD` needs 24 or more letters, digits, `-` or `_`")]
    WeakSharedPassword,
    #[error("in production `TENANCY_DB_SSLMODE` has to be `verify-full`, not `{0}`")]
    WeakTransport(String),
    #[error("this needs a tenant's database, and no tenant is in scope")]
    NoContext,
    #[error("the platform's tenant id `{0}` isn't a UUID")]
    InvalidTenant(String),
    #[error("`TENANCY_PREFIX` makes a name PostgreSQL won't take: `{0}`")]
    InvalidName(String),
}

/// Which tenant the current work is for, and where its data is. It is worked out from the id the
/// platform gave for the tenant, never from a request, a slug or a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TenantContext {
    tenant_id: String,
    database: String,
    role: String,
}

impl TenantContext {
    pub fn of(sso_tenant_id: &str) -> Result<Self, TenancyError> {
        let settings = laravel::config().section::<Tenancy>().clone();
        let uuid = sso_tenant_id.to_ascii_lowercase();
        let shaped = uuid.len() == 36
            && uuid.bytes().enumerate().all(|(index, byte)| {
                if matches!(index, 8 | 13 | 18 | 23) {
                    byte == b'-'
                } else {
                    byte.is_ascii_hexdigit()
                }
            });
        if !shaped {
            return Err(TenancyError::InvalidTenant(sso_tenant_id.to_owned()));
        }
        let hex = uuid.replace('-', "");

        Ok(Self {
            database: identifier(format!("{}_tenant_{hex}", settings.prefix))?,
            role: identifier(format!("{}_t{hex}_hrms", settings.prefix))?,
            tenant_id: uuid,
        })
    }

    /// The platform's id of the tenant.
    pub fn tenant_id(&self) -> &str {
        &self.tenant_id
    }

    pub fn database(&self) -> &str {
        &self.database
    }

    pub fn role(&self) -> &str {
        &self.role
    }
}

tokio::task_local! {
    static CURRENT: TenantContext;
}

/// The tenant the current code runs for.
pub fn current() -> Result<TenantContext, TenancyError> {
    CURRENT.try_with(Clone::clone).map_err(|_| TenancyError::NoContext)
}

/// Runs `work` with the tenant's database as the destination of every query that doesn't name the
/// central connection. A database that can't be reached, isn't ready or says it is another
/// tenant's is answered with `503`, and `work` doesn't run: there is no other database to fall back
/// to.
pub async fn run<T>(tenant: &Tenant, work: impl AsyncFnOnce() -> laravel::Result<T>) -> laravel::Result<T> {
    let context = TenantContext::of(&tenant.sso_tenant_id)?;
    // Held until the work is over, however it ends, so that other tenants can't drop the pool.
    let lease = lease(&context)?;
    verify(&lease.0, &context).await?;

    // On the heap: these scopes nest inside a request's own, and the futures together are too big
    // for a worker's stack.
    let scoped = Box::pin(async move {
        let zone = zone::current(TenantScope::of(tenant)).await?;

        zone::within(zone, CURRENT.scope(context, Box::pin(work()))).await
    });

    db::using_connection(lease.0.clone(), scoped).await
}

struct Pool {
    name: String,
    /// How much work is using it now.
    users: usize,
}

/// Most recently used last.
static POOLS: Mutex<Vec<Pool>> = Mutex::new(Vec::new());

fn pools() -> MutexGuard<'static, Vec<Pool>> {
    POOLS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One use of a tenant's pool, by the pool's connection name.
struct Lease(String);

impl Drop for Lease {
    fn drop(&mut self) {
        if let Some(pool) = pools().iter_mut().find(|pool| pool.name == self.0) {
            pool.users = pool.users.saturating_sub(1);
        }
    }
}

/// The named connection to a tenant's database, registered on first use. [`run`] is the way to use
/// it, and keeps it registered; it is public for tests that look into a tenant's database.
pub fn connection(context: &TenantContext) -> laravel::Result<String> {
    Ok(lease(context)?.0.clone())
}

/// Registers the tenant's pool if need be and counts one more use of it, in one step, so that it
/// can't be dropped in between.
fn lease(context: &TenantContext) -> laravel::Result<Lease> {
    let settings = laravel::config().section::<Tenancy>().clone();
    let name = format!("tenant:{}", context.database);
    let manager = db::manager();
    let mut pools = pools();
    let users = match pools.iter().position(|pool| pool.name == name) {
        Some(at) => pools.remove(at).users,
        None => 0,
    };
    pools.push(Pool {
        name: name.clone(),
        users: users + 1,
    });

    if !manager.connection_names().contains(&name) {
        let TenantContext {
            tenant_id,
            database,
            role,
        } = context;
        let url = format!(
            "postgres://{role}:{}@{}:{}/{database}?sslmode={}",
            settings.shared_password, settings.host, settings.port, settings.sslmode
        );
        // Every new physical connection, also after a reconnect or a restore, has to find the
        // database it expects. The values are a validated UUID and names built from it.
        let guard = format!(
            "DO $$ BEGIN
                IF current_database() <> '{database}' OR current_user <> '{role}'
                    OR (SELECT tenant_id::text FROM tenancy.tenant_identity) IS DISTINCT FROM '{tenant_id}'
                THEN RAISE EXCEPTION '{MISMATCH}'; END IF;
                IF to_regclass('hrms.employees') IS NULL OR to_regclass('hrms.model_has_permissions') IS NULL
                    OR to_regclass('hrms.employee_access') IS NULL
                    OR NOT EXISTS (SELECT 1 FROM information_schema.columns
                        WHERE table_schema = 'hrms' AND table_name = 'employee_access' AND column_name = 'sub')
                    OR to_regclass('hrms.outbox_events') IS NULL
                    OR to_regclass('hrms.employee_identities') IS NULL
                    OR to_regclass('hrms.employment_changes') IS NULL
                    OR to_regclass('hrms.reminders_sent') IS NULL
                    OR to_regclass('hrms.employee_assets') IS NULL
                    OR to_regclass('hrms.employee_documents') IS NULL
                    OR to_regclass('hrms.employee_history') IS NULL
                    OR to_regclass('hrms.company_assets') IS NULL
                    OR to_regclass('hrms.import_runs') IS NULL
                    OR to_regclass('hrms.reconciliation_issues') IS NULL
                    OR to_regclass('hrms.notifications') IS NULL
                    OR to_regclass('hrms.export_requests') IS NULL
                    OR to_regclass('hrms.idempotency_keys') IS NULL
                    OR to_regclass('hrms.document_templates') IS NULL
                    OR to_regclass('hrms.signature_requests') IS NULL
                    OR to_regclass('hrms.signature_events') IS NULL
                    OR to_regclass('hrms.departments') IS NULL
                    OR to_regclass('hrms.positions') IS NULL
                    OR to_regclass('hrms.reporting_lines') IS NULL
                    OR to_regclass('hrms.approval_delegations') IS NULL
                    OR to_regclass('hrms.offboarding_ticks') IS NULL
                    OR to_regclass('hrms.attendance_sites') IS NULL
                    OR to_regclass('hrms.site_assignments') IS NULL
                    OR to_regclass('hrms.shifts') IS NULL
                    OR to_regclass('hrms.roster_entries') IS NULL
                    OR to_regclass('hrms.punches') IS NULL
                    OR to_regclass('hrms.attendance_corrections') IS NULL
                    OR to_regclass('hrms.approval_rules') IS NULL
                    OR to_regclass('hrms.approval_requests') IS NULL
                    OR to_regclass('hrms.approval_steps') IS NULL
                    OR to_regclass('hrms.holidays') IS NULL
                    OR to_regclass('hrms.work_calendar_settings') IS NULL
                    OR to_regclass('hrms.leave_types') IS NULL
                    OR to_regclass('hrms.leave_requests') IS NULL
                    OR to_regclass('hrms.leave_ledgers') IS NULL
                    OR to_regclass('hrms.overtime_rules') IS NULL
                    OR to_regclass('hrms.overtime_requests') IS NULL
                    OR to_regclass('hrms.salaries') IS NULL
                    OR to_regclass('hrms.payroll_settings') IS NULL
                    OR NOT EXISTS (SELECT 1 FROM hrms.migrations WHERE migration = '{NEWEST_MIGRATION}')
                    OR NOT EXISTS (SELECT 1 FROM information_schema.columns
                        WHERE table_schema = 'hrms' AND table_name = 'employees' AND column_name = 'branch_id')
                    OR NOT EXISTS (SELECT 1 FROM information_schema.columns
                        WHERE table_schema = 'hrms' AND table_name = 'employment_changes' AND column_name = 'approval')
                    OR NOT EXISTS (SELECT 1 FROM information_schema.columns
                        WHERE table_schema = 'hrms' AND table_name = 'audit_events' AND column_name = 'after_hash')
                    OR NOT EXISTS (SELECT 1 FROM information_schema.columns
                        WHERE table_schema = 'hrms' AND table_name = 'outbox_events' AND column_name = 'failed_at')
                THEN RAISE EXCEPTION 'tenant schema is not ready'; END IF;
            END $$"
        );
        manager.add_connection(
            name.clone(),
            ConnectionConfig::new(url)
                .max_connections(settings.pool_max)
                .idle_timeout(settings.pool_idle_timeout.seconds())
                .acquire_timeout(5.seconds())
                .initialize(AssertSqlSafe(guard)),
        );
    }
    drop_idle(&mut pools, &manager.connection_names(), settings.pool_limit.max(1));

    Ok(Lease(name))
}

/// Drops the pools unused the longest until at most `limit` are open, leaving those in use. Only
/// pools in `open`, this application's, count.
fn drop_idle(pools: &mut Vec<Pool>, open: &[String], limit: usize) {
    let mut excess = pools.iter().filter(|pool| open.contains(&pool.name)).count();
    excess = excess.saturating_sub(limit);
    pools.retain(|pool| {
        let goes = excess > 0 && pool.users == 0 && open.contains(&pool.name);
        if goes {
            db::manager().remove_connection(&pool.name);
            excess -= 1;
        }

        !goes
    });
}

/// Makes sure the tenant's database answers before any work is done for it.
async fn verify(connection: &str, context: &TenantContext) -> laravel::Result<()> {
    let Err(error) = db::connection(connection)?.query("SELECT 1").statement().await else {
        return Ok(());
    };

    // The next attempt starts over with new connections.
    db::manager().purge(connection);
    if format!("{error:?}").contains(MISMATCH) {
        tracing::error!(
            tenant_id = context.tenant_id,
            database = context.database,
            "security: the database says it is not this tenant's"
        );
    } else {
        tracing::warn!(tenant_id = context.tenant_id, "tenant database not ready: {error}");
    }

    Err(laravel::abort_with(503, NOT_READY))
}

fn identifier(name: String) -> Result<String, TenancyError> {
    let valid = name.len() <= 63
        && name
            .bytes()
            .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'_'));

    if valid {
        Ok(name)
    } else {
        Err(TenancyError::InvalidName(name))
    }
}
