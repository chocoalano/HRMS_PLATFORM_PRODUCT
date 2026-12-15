//! Every change to a master record: what it was and became, the day it holds from and why. The
//! values are encrypted; rows are only ever added.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("employee_history", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.foreign_id("employee_id").constrained().cascade_on_delete();
            table.text("changes");
            table.string("reason").length(500);
            table.date("effective_date");
            table.string("source").length(20);
            table.string("actor_sub").nullable();
            table.timestamps();

            table.index(["tenant_id", "employee_id"]);
        })
        .await
}
