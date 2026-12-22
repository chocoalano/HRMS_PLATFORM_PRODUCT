//! How long the trail is kept, what a legal hold keeps from being disposed of, and the notes the
//! keepers write beside a row that was wrong. The trail itself is not touched: its triggers, which
//! refuse an `UPDATE`, a `DELETE` and a `TRUNCATE`, stay as they are.
//!
//! The notes and the holds are evidence too. A note is never changed or removed. A hold is never
//! removed, and the only thing that is ever written to it is its release, once. The runtime role may
//! write every table of the schema and owns none, so the refusal is the table's own; the schema
//! builder has neither functions nor triggers.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("audit_retention_rules", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("category").length(16);
            table.integer("years");
            table.string("set_by_sub");
            table.timestamps();

            table.unique(["tenant_id", "category"]);
        })
        .await?;
    tx.schema()
        .create("audit_legal_holds", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("scope_kind").length(8);
            table.string("object_kind").length(64).nullable();
            table.big_integer("object_id").nullable();
            table.string("actor_sub").nullable();
            table.timestamp("period_from").nullable();
            table.timestamp("period_until").nullable();
            table.string("reason").length(500);
            table.string("placed_by_sub");
            table.string("released_by_sub").nullable();
            table.timestamp("released_at").nullable();
            table.string("release_reason").length(500).nullable();
            table.timestamps();

            table.index(["tenant_id", "released_at"]);
        })
        .await?;
    tx.schema()
        .create("audit_corrections", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("audit_event_id");
            table.string("kind").length(12);
            table.string("reason").length(500);
            table.string("created_by_sub");
            table.timestamps();

            table.index(["tenant_id", "audit_event_id"]);
        })
        .await?;

    tx.query(
        "ALTER TABLE audit_retention_rules ADD CONSTRAINT audit_retention_rules_floor CHECK (years >= 5);
        CREATE FUNCTION refuse_governance_change() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            RAISE EXCEPTION '% is append-only', TG_TABLE_NAME;
        END
        $$;
        CREATE FUNCTION guard_legal_hold_release() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            IF OLD.released_at IS NOT NULL THEN
                RAISE EXCEPTION 'a legal hold that was released is not changed';
            END IF;
            IF ROW(NEW.id, NEW.tenant_id, NEW.scope_kind, NEW.object_kind, NEW.object_id, NEW.actor_sub,
                   NEW.period_from, NEW.period_until, NEW.reason, NEW.placed_by_sub, NEW.created_at)
               IS DISTINCT FROM
               ROW(OLD.id, OLD.tenant_id, OLD.scope_kind, OLD.object_kind, OLD.object_id, OLD.actor_sub,
                   OLD.period_from, OLD.period_until, OLD.reason, OLD.placed_by_sub, OLD.created_at) THEN
                RAISE EXCEPTION 'a legal hold is only ever released';
            END IF;
            RETURN NEW;
        END
        $$;
        CREATE TRIGGER audit_corrections_append_only BEFORE UPDATE OR DELETE ON audit_corrections
            FOR EACH ROW EXECUTE FUNCTION refuse_governance_change();
        CREATE TRIGGER audit_corrections_no_truncate BEFORE TRUNCATE ON audit_corrections
            FOR EACH STATEMENT EXECUTE FUNCTION refuse_governance_change();
        CREATE TRIGGER audit_legal_holds_no_delete BEFORE DELETE ON audit_legal_holds
            FOR EACH ROW EXECUTE FUNCTION refuse_governance_change();
        CREATE TRIGGER audit_legal_holds_no_truncate BEFORE TRUNCATE ON audit_legal_holds
            FOR EACH STATEMENT EXECUTE FUNCTION refuse_governance_change();
        CREATE TRIGGER audit_legal_holds_release_only BEFORE UPDATE ON audit_legal_holds
            FOR EACH ROW EXECUTE FUNCTION guard_legal_hold_release();",
    )
    .unprepared()
    .await?;

    Ok(())
}
