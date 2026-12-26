//! The application tests run: a central database on a real PostgreSQL server, and tenant databases
//! made for each test the way the platform's provisioner makes them.
//!
//! `TEST_DATABASE_URL` names a server and a user that may create databases and roles. Use a server
//! that checks passwords (`scram-sha-256`) to have the isolation tests mean what they say.

#[cfg(test)]
mod api_contract_tests;
mod architecture_tests;
#[cfg(test)]
mod branch_access_tests;
#[cfg(test)]
mod cleanup_tests;
#[cfg(test)]
pub mod fixtures;
#[cfg(test)]
mod health_tests;
#[cfg(test)]
mod notice_recipient_tests;
#[cfg(test)]
mod routes_tests;
#[cfg(test)]
mod shell_tests;

use std::io::Write;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};

use laravel::Application;
use laravel::config::database::ConnectionConfig;
use laravel::db;
use laravel::db::sqlx::AssertSqlSafe;
use laravel::foundation::ApplicationBuilder;
use laravel_database::db::migrations::Migrator;
use url::Url;

/// The password every tenant's runtime role shares in tests.
pub const SHARED_PASSWORD: &str = "test-shared-runtime-password-0001";

/// Where `files:backup` writes in tests.
pub fn backup_folder() -> PathBuf {
    std::env::temp_dir().join(format!("hrmstest_files_{}", std::process::id()))
}

/// Create a fresh application for tests, reading `.env.testing` or `.env` with the overrides below.
pub fn create() -> Application {
    configure().create()
}

pub fn configure() -> ApplicationBuilder {
    configure_with_tenants(&[])
}

/// An application with a database ready for each of the platform tenants named, which are the only
/// ones it can reach.
pub fn configure_with_tenants(tenant_ids: &[&str]) -> ApplicationBuilder {
    // Each application names its own tenant databases, so parallel tests never share one.
    let prefix = tenant_prefix(std::process::id());
    let server = server();
    let mut central = server.clone();
    central.set_path("hrms_testing");
    static FIRST: Once = Once::new();
    FIRST.call_once(|| {
        // Already there when another run is going.
        let _ = psql(&server, "CREATE DATABASE hrms_testing");
        if let Err(error) = clean_up_after(&server, CENTRAL_COPIES, std::process::id()) {
            eprintln!("the test databases will stay behind: {error}");
        }
    });

    let databases = TenantDatabases {
        server: server.clone(),
        prefix: prefix.clone(),
    };
    let tenants: Vec<(Url, String)> = tenant_ids.iter().map(|id| databases.provision(id)).collect();
    let databases = std::sync::Mutex::new(Some(databases));

    crate::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("APP_NAME", "HRMS"),
            ("BCRYPT_ROUNDS", "4"),
            ("CACHE_STORE", "memory"),
            // A test that delivers events names its own address.
            ("HRMS_WEBHOOK_URL", ""),
            ("HRMS_WEBHOOK_SECRET", ""),
            ("DB_CONNECTION", "postgres"),
            ("INERTIA_SSR", "false"),
            ("MAIL_MAILER", "log"),
            ("QUEUE_CONNECTION", "sync"),
            ("SESSION_DRIVER", "memory"),
        ])
        .with_env("DATABASE_URL", central.to_string())
        .with_env("TENANCY_DB_HOST", server.host_str().unwrap_or("127.0.0.1").to_owned())
        .with_env("TENANCY_DB_PORT", server.port().unwrap_or(5432).to_string())
        .with_env("TENANCY_PREFIX", prefix)
        // Or `files:backup` compares a test's files with the developer's real second copy.
        .with_env("HRMS_FILES_BACKUP_PATH", backup_folder().to_string_lossy().into_owned())
        .with_env("TENANCY_SHARED_PASSWORD", SHARED_PASSWORD)
        .with_env("TENANCY_POOL_MAX", "2")
        // With `TENANCY_POOL_MAX` this keeps the 50 pools the tests had, which parallel tests need: each
        // tenant a test makes is a pool, and one that is idle is dropped to make room.
        .with_env("TENANCY_CONNECTION_BUDGET", "100")
        // Eight tests at once on a busy machine can take longer than the 10 seconds a person would wait
        // to open a tenant's connection, and a test fails for that, not for what it checks.
        .with_env("TENANCY_ACQUIRE_TIMEOUT", "30")
        // Dropped with the application, which drops what was provisioned.
        .with_services(move |app| {
            if let Some(databases) = databases.lock().ok().and_then(|mut slot| slot.take()) {
                app.instance(databases);
            }
        })
        .booted(move |_| {
            let tenants = tenants.clone();
            async move {
                for (url, role) in tenants {
                    migrate(&url, &role).await?;
                }

                Ok(())
            }
        })
        .refresh_database()
}

/// Runs the tenant migrations as the platform does: with the framework's migrator, on a connection
/// of its own that commits, after which the runtime role may read the record but not rewrite it.
async fn migrate(url: &Url, role: &str) -> laravel::Result<()> {
    let connection = db::manager().connect(
        ConnectionConfig::new(url.as_str())
            .max_connections(1)
            .initialize("SET search_path TO hrms"),
    )?;
    let migrations = db::migrations!("database/tenant");
    Migrator {
        connection: connection.clone(),
        migrations: &migrations,
    }
    .migrate(|_| {})
    .await?;
    connection
        .query(AssertSqlSafe(format!(
            r#"REVOKE INSERT, UPDATE, DELETE ON hrms.migrations FROM "{role}""#
        )))
        .unprepared()
        .await?;

    Ok(())
}

/// The server tests run on.
pub fn server() -> Url {
    let url = std::env::var("TEST_DATABASE_URL").unwrap_or_else(|_| {
        let user = std::env::var("USER").unwrap_or_else(|_| "postgres".to_owned());
        format!("postgres://{user}@127.0.0.1/postgres")
    });

    Url::parse(&url).expect("TEST_DATABASE_URL is a PostgreSQL URL")
}

/// The test database and the numbered copies of it that the framework makes, one for each test that
/// runs at a time. It keeps them between runs; this run does not.
const CENTRAL_COPIES: &str = "^hrms_testing(_(unit_)?[0-9]+)?$";

/// The start of the names of one application's tenant databases and roles. It carries the process
/// that made them, so that what a killed run left can be told from what a running one uses.
pub fn tenant_prefix(run: u32) -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);

    format!("hrmstest_{run:06x}{:03x}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Waits for the run, then drops its tenant databases and roles, those of runs that are gone, and,
/// when no other run is connected to them, the databases matching `$2`.
const JANITOR: &str = r#"
server=$1 copies=$2 run=$3
while kill -0 "$run" 2>/dev/null; do sleep 1; done
sleep 1
query() { psql "$server" -XAtqc "$1"; }
gone() {
    owner=$(printf %.6s "${1#hrmstest_}")
    case $owner in *[!0-9a-f]* | "") return 1 ;; esac
    ! kill -0 "$(printf %d "0x$owner")" 2>/dev/null
}
for name in $(query "SELECT datname FROM pg_database WHERE starts_with(datname, 'hrmstest_')"); do
    gone "$name" && query "DROP DATABASE \"$name\" WITH (FORCE)"
done
for name in $(query "SELECT rolname FROM pg_roles WHERE starts_with(rolname, 'hrmstest_')"); do
    gone "$name" && query "DROP ROLE \"$name\""
done
if [ "$(query "SELECT count(*) FROM pg_stat_activity WHERE datname ~ '$copies'")" = 0 ]; then
    for name in $(query "SELECT datname FROM pg_database WHERE datname ~ '$copies'"); do
        query "DROP DATABASE \"$name\""
    done
fi
"#;

/// Starts a process that cleans up once the test run `run` has ended. It is in its own group, so
/// that stopping the run with Ctrl-C does not stop it too.
pub fn clean_up_after(server: &Url, copies: &str, run: u32) -> std::io::Result<Child> {
    Command::new("sh")
        .args(["-c", JANITOR, "janitor", server.as_str(), copies, &run.to_string()])
        .env("PGPASSWORD", server.password().unwrap_or_default())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
}

/// Runs a `psql` script as the test server's administrator.
pub fn psql(url: &Url, script: &str) -> Result<String, String> {
    let mut child = Command::new("psql")
        .args([url.as_str(), "-v", "ON_ERROR_STOP=1", "-XAtq", "-f", "-"])
        .env("PGPASSWORD", url.password().unwrap_or_default())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("psql didn't start: {error}"))?;
    child
        .stdin
        .take()
        .expect("stdin is piped")
        .write_all(script.as_bytes())
        .map_err(|error| error.to_string())?;
    let output = child.wait_with_output().map_err(|error| error.to_string())?;

    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).into_owned())
    }
}

/// Stands in for the platform's provisioner, and drops what it made when the application goes.
struct TenantDatabases {
    server: Url,
    prefix: String,
}

impl TenantDatabases {
    /// The database and the runtime role of one tenant, without tables. Returns where the tables go.
    fn provision(&self, tenant_id: &str) -> (Url, String) {
        let hex = tenant_id.replace('-', "");
        let database = format!("{}_tenant_{hex}", self.prefix);
        let role = format!("{}_t{hex}_hrms", self.prefix);
        psql(
            &self.server,
            &format!(
                r#"CREATE ROLE "{role}" LOGIN NOINHERIT NOSUPERUSER NOCREATEDB NOCREATEROLE PASSWORD '{SHARED_PASSWORD}';
CREATE DATABASE "{database}";
REVOKE ALL ON DATABASE "{database}" FROM PUBLIC;
GRANT CONNECT ON DATABASE "{database}" TO "{role}";
ALTER ROLE "{role}" IN DATABASE "{database}" SET search_path TO hrms;
\connect "{database}"
REVOKE ALL ON SCHEMA public FROM PUBLIC;
CREATE SCHEMA tenancy;
CREATE TABLE tenancy.tenant_identity (tenant_id uuid PRIMARY KEY);
INSERT INTO tenancy.tenant_identity VALUES ('{tenant_id}');
CREATE SCHEMA core;
CREATE TABLE core.companies (id bigserial PRIMARY KEY, code varchar(16) NOT NULL UNIQUE,
    name varchar(255) NOT NULL, archived_at timestamp, created_at timestamp NOT NULL, updated_at timestamp NOT NULL);
CREATE TABLE core.branches (id bigserial PRIMARY KEY, company_id bigint NOT NULL REFERENCES core.companies (id),
    name varchar(255) NOT NULL, created_at timestamp NOT NULL, updated_at timestamp NOT NULL);
GRANT USAGE ON SCHEMA core TO "{role}";
GRANT SELECT ON core.companies, core.branches TO "{role}";
CREATE SCHEMA hrms;
GRANT USAGE ON SCHEMA hrms, tenancy TO "{role}";
GRANT SELECT ON tenancy.tenant_identity TO "{role}";
ALTER DEFAULT PRIVILEGES IN SCHEMA hrms GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO "{role}";
ALTER DEFAULT PRIVILEGES IN SCHEMA hrms GRANT USAGE, SELECT ON SEQUENCES TO "{role}";
"#
            ),
        )
        .expect("a tenant database for the test");

        let mut url = self.server.clone();
        url.set_path(&database);

        (url, role)
    }
}

impl Drop for TenantDatabases {
    fn drop(&mut self) {
        let prefix = &self.prefix;
        let list = |query: String| psql(&self.server, &query).unwrap_or_default();

        for database in list(format!(
            "SELECT datname FROM pg_database WHERE starts_with(datname, '{prefix}_');"
        ))
        .lines()
        {
            let _ = psql(&self.server, &format!(r#"DROP DATABASE "{database}" WITH (FORCE);"#));
        }
        for role in list(format!(
            "SELECT rolname FROM pg_roles WHERE starts_with(rolname, '{prefix}_');"
        ))
        .lines()
        {
            let _ = psql(&self.server, &format!(r#"DROP ROLE "{role}";"#));
        }
    }
}
