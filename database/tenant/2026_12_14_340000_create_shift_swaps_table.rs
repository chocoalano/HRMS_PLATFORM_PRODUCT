//! One person asking a colleague to take their shift and give them theirs.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("shift_swaps", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("requester_id");
            table.big_integer("requester_entry_id");
            table.date("requester_date");
            table.big_integer("colleague_id");
            table.big_integer("colleague_entry_id");
            table.date("colleague_date");
            table.string("reason").length(300);
            table.string("status").length(10);
            table.string("requested_by_sub");
            table.string("decided_by_sub").nullable();
            table.timestamp("decided_at").nullable();
            table.string("decision_note").length(300).nullable();
            table.timestamps();

            table.index(["tenant_id", "status"]);
            table.index(["tenant_id", "requester_id"]);
            table.index(["tenant_id", "colleague_id"]);
        })
        .await
}
