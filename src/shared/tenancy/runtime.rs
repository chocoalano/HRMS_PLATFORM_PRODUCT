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
use std::time::Duration;

use laravel::config::Section;
use laravel::config::app::Environment;
use laravel::config::database::ConnectionConfig;
use laravel::db;
use laravel::db::sqlx::AssertSqlSafe;
use laravel::time::ToSpan;

use crate::shared::tenancy::{Tenant, TenantScope, zone};

pub use crate::shared::database::CENTRAL;

const NOT_READY: &str = "Organisasi sedang disiapkan. Coba lagi sebentar.";
pub const BUSY: &str = "Server sedang sibuk. Coba lagi sebentar.";
const MISMATCH: &str = "tenant identity mismatch";
/// How long a connection that was busy, not broken, is left alone before the one second try.
const BUSY_RETRY_AFTER: Duration = Duration::from_millis(250);
/// The newest file in `database/tenant/`, which a database must have recorded to be served. A test
/// holds this to the folder.
pub const NEWEST_MIGRATION: &str = "2027_01_02_100000_add_approval_to_support_calls";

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
    /// Seconds work waits for one of a tenant's connections, which includes opening it, before it
    /// is answered with `503`.
    #[env("TENANCY_ACQUIRE_TIMEOUT", default = 10)]
    pub acquire_timeout: i64,
    /// Connections this process keeps open to tenant databases, idle ones included. It caps
    /// `pool_limit`, so that the pools kept never hold more than the server can give: the
    /// processes of all applications together have to stay below its `max_connections`.
    #[env("TENANCY_CONNECTION_BUDGET", default = 60)]
    pub connection_budget: u32,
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

        if !usable {
            return Err(TenancyError::WeakSharedPassword);
        }

        self.check_pools()
    }

    /// Refuses pool settings that would leave no tenant able to work, or the budget unable to hold
    /// even one pool.
    fn check_pools(&self) -> Result<(), TenancyError> {
        let fits = self.pool_max >= 1
            && self.pool_limit >= 1
            && (1..=120).contains(&self.acquire_timeout)
            && self.connection_budget >= self.pool_max;

        if fits {
            Ok(())
        } else {
            Err(TenancyError::BadPools {
                pool_max: self.pool_max,
                pool_limit: self.pool_limit,
                acquire_timeout: self.acquire_timeout,
                connection_budget: self.connection_budget,
            })
        }
    }

    /// How many tenant pools may stay open: the limit, held to what the budget can pay for.
    pub fn pools_kept(&self) -> usize {
        let affordable = usize::try_from(self.connection_budget / self.pool_max.max(1)).unwrap_or(usize::MAX);

        self.pool_limit.min(affordable).max(1)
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
    #[error(
        "`TENANCY_POOL_MAX` ({pool_max}) and `TENANCY_POOL_LIMIT` ({pool_limit}) need 1 or more, \
         `TENANCY_ACQUIRE_TIMEOUT` ({acquire_timeout}) 1 to 120 seconds, and `TENANCY_CONNECTION_BUDGET` \
         ({connection_budget}) at least `TENANCY_POOL_MAX`"
    )]
    BadPools {
        pool_max: u32,
        pool_limit: usize,
        acquire_timeout: i64,
        connection_budget: u32,
    },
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

/// One use of a tenant's pool, by the pool's connection name. While it is held the pool is not
/// dropped to make room for another tenant's.
pub struct Lease(String);

impl Lease {
    /// The name of the pool's connection.
    pub fn name(&self) -> &str {
        &self.0
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        if let Some(pool) = pools().iter_mut().find(|pool| pool.name == self.0) {
            pool.users = pool.users.saturating_sub(1);
        }
    }
}

/// The named connection to a tenant's database, registered on first use, for as long as the
/// returned [`Lease`] is held. [`run`] is the way to use it; this is public for tests that look into
/// a tenant's database, which hold the lease for as long as they use the name: without it another
/// tenant's work may drop the pool in between.
pub fn connection(context: &TenantContext) -> laravel::Result<Lease> {
    lease(context)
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
                .acquire_timeout(settings.acquire_timeout.seconds())
                .initialize(AssertSqlSafe(guard)),
        );
    }
    drop_idle(&mut pools, &manager.connection_names(), settings.pools_kept());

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

/// Why a tenant's database did not answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// It says it is another tenant's.
    Mismatch,
    /// The server has no connection to give now, or none came in time. The database and the pool
    /// are as they were.
    Busy,
    /// It is missing, behind on migrations, or can't be reached.
    NotReady,
}

impl Failure {
    /// Tells them apart by what the error says; the framework wraps the driver's error without
    /// a type to match.
    pub fn of(error: &str) -> Self {
        let busy = ["PoolTimedOut", "too many clients", "remaining connection slots"]
            .iter()
            .any(|sign| error.contains(sign));

        if error.contains(MISMATCH) {
            Self::Mismatch
        } else if busy {
            Self::Busy
        } else {
            Self::NotReady
        }
    }
}

/// Whether `error` is the answer for a database the server had no connection for.
pub fn is_busy(error: &laravel::Error) -> bool {
    error.to_string().contains(BUSY)
}

/// Makes sure the tenant's database answers before any work is done for it. A busy server is tried
/// once more after a moment and the pool is left alone: starting it over would only open more
/// connections where there are too few. Any other failure starts over with new connections.
async fn verify(connection: &str, context: &TenantContext) -> laravel::Result<()> {
    let mut retried = false;

    loop {
        let Err(error) = db::connection(connection)?.query("SELECT 1").statement().await else {
            return Ok(());
        };

        match Failure::of(&format!("{error:?}")) {
            Failure::Busy if !retried => {
                retried = true;
                tokio::time::sleep(BUSY_RETRY_AFTER).await;
            }
            Failure::Busy => {
                tracing::warn!(tenant_id = context.tenant_id, "tenant database busy: {error}");

                return Err(laravel::abort_with(503, BUSY));
            }
            Failure::Mismatch => {
                db::manager().purge(connection);
                tracing::error!(
                    tenant_id = context.tenant_id,
                    database = context.database,
                    "security: the database says it is not this tenant's"
                );

                return Err(laravel::abort_with(503, NOT_READY));
            }
            Failure::NotReady => {
                db::manager().purge(connection);
                tracing::warn!(tenant_id = context.tenant_id, "tenant database not ready: {error}");

                return Err(laravel::abort_with(503, NOT_READY));
            }
        }
    }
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
