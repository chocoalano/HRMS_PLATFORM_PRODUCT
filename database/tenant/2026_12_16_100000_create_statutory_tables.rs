//! BPJS, PPh 21 and THR: the tenant's switch, the table of rates with the day each starts, what is
//! kept about each employee, and the holidays THR is paid for. Snapshot lines keep the figures and
//! the rate rows they were figured with, and the employer's share of a contribution as `memo`.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("statutory_settings", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.boolean("enabled").default(false);
            table.integer("risk_class").default(1);
            table.timestamps();

            table.unique(["tenant_id"]);
        })
        .await?;
    tx.schema()
        .create("statutory_rates", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("kind").length(24);
            table.string("code").length(8);
            table.date("effective_from");
            table.big_integer("lower").default(0);
            table.big_integer("upper").nullable();
            table.big_integer("value");
            table.string("source").length(300);
            table.boolean("verified").default(false);
            table.string("note").length(300).default("");
            table.string("created_by_sub");
            table.timestamps();

            table.index(["tenant_id", "kind", "code", "effective_from"]);
        })
        .await?;
    tx.schema()
        .create("statutory_profiles", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("employee_id");
            table.boolean("tax_borne").default(false);
            table.string("updated_by_sub");
            table.timestamps();

            table.unique(["tenant_id", "employee_id"]);
        })
        .await?;
    tx.schema()
        .create("statutory_exclusions", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("employee_id");
            table.string("kind").length(8);
            table.string("reason").length(200);
            table.string("recorded_by_sub");
            table.timestamps();

            table.unique(["tenant_id", "employee_id", "kind"]);
        })
        .await?;
    tx.schema()
        .create("thr_events", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("name").length(80);
            table.date("holiday_on");
            table.string("period").length(7);
            table.string("created_by_sub");
            table.timestamps();

            table.index(["tenant_id", "period"]);
        })
        .await?;
    tx.schema()
        .alter("payroll_snapshot_lines", |table| {
            table.big_integer("memo").default(0);
            table.jsonb("basis").nullable();
        })
        .await?;

    Ok(())
}
