//! The company's inventory: each thing once, under its own code, with where it stands. A handover
//! says which of them went to whom.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("company_assets", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("code").length(50);
            table.string("kind").length(20);
            table.string("name").length(100);
            table.string("serial").length(100).nullable();
            table.string("status").length(20);
            table.timestamps();

            table.unique(["tenant_id", "code"]);
            table.index(["tenant_id", "status"]);
        })
        .await?;
    tx.schema()
        .alter("employee_assets", |table| {
            table.big_integer("company_asset_id").nullable();
        })
        .await?;

    // Handovers recorded before the inventory: one item per serial number, or per handover without
    // one, held or available as its latest handover says. The schema builder cannot copy rows.
    tx.query(
        "INSERT INTO company_assets (tenant_id, code, kind, name, serial, status, created_at, updated_at)
        SELECT DISTINCT ON (tenant_id, COALESCE(lower(serial), id::text))
            tenant_id, 'AST-' || id, kind, name, serial,
            CASE WHEN returned_on IS NULL THEN 'assigned' ELSE 'available' END, now(), now()
        FROM employee_assets
        ORDER BY tenant_id, COALESCE(lower(serial), id::text), handed_over_on DESC, id DESC;
        UPDATE employee_assets AS handover SET company_asset_id = item.id
        FROM company_assets AS item
        WHERE item.tenant_id = handover.tenant_id
            AND (lower(item.serial) = lower(handover.serial) OR item.code = 'AST-' || handover.id);",
    )
    .unprepared()
    .await?;

    Ok(())
}
