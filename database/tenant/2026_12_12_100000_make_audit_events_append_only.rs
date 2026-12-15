//! An audit entry stays as written (PRD AN-02), and says who by the platform's id, which outlives
//! the local account row, and which request made it happen.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("audit_events", |table| {
            table.string("actor_sub").nullable();
            table.string("causation_id").length(64).nullable();
        })
        .await?;

    // The runtime role may write rows of every table of the schema, so the refusal is the table's
    // own; it owns no table and cannot take the triggers off. The schema builder has neither
    // functions nor triggers.
    tx.query(
        "CREATE FUNCTION refuse_audit_change() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            RAISE EXCEPTION 'audit_events is append-only';
        END
        $$;
        CREATE TRIGGER audit_events_append_only BEFORE UPDATE OR DELETE ON audit_events
            FOR EACH ROW EXECUTE FUNCTION refuse_audit_change();
        CREATE TRIGGER audit_events_no_truncate BEFORE TRUNCATE ON audit_events
            FOR EACH STATEMENT EXECUTE FUNCTION refuse_audit_change();",
    )
    .unprepared()
    .await?;

    Ok(())
}
