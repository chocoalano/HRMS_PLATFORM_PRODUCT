use laravel::db::AnyTransaction;

/// HR data now lives in each tenant's own database, so the central database drops its tables for
/// it. It refuses while they hold employees or an audit trail: move those first.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        "DO $$ BEGIN
            IF EXISTS (SELECT 1 FROM employees) OR EXISTS (SELECT 1 FROM audit_events) THEN
                RAISE EXCEPTION 'the central database still holds HR data; move it to the tenant databases first';
            END IF;
        END $$",
    )
    .unprepared()
    .await?;

    for table in [
        "model_has_roles",
        "model_has_permissions",
        "role_has_permissions",
        "roles",
        "permissions",
        "audit_events",
        "employees",
    ] {
        tx.schema().drop(table).await?;
    }
    // Whoever was listed gets the default role again on their next visit, in the tenant's database.
    tx.query("DELETE FROM tenant_users").statement().await?;

    // Tenant roles live on the same server and must not even open this database.
    tx.query("DO $$ BEGIN EXECUTE format('REVOKE CONNECT, TEMPORARY ON DATABASE %I FROM PUBLIC', current_database()); END $$")
        .unprepared()
        .await?;

    Ok(())
}
