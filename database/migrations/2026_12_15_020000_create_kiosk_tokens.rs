//! Which company each kiosk belongs to. A kiosk names only its token, so this has to be known
//! before its company's database can be opened. Only what the token hashes to is kept.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("kiosk_tokens", |table| {
            table.id();
            table.string("token_hash").length(64).unique();
            table.foreign_id("tenant_id").constrained().cascade_on_delete();
            table.big_integer("kiosk_id");
            table.timestamps();

            table.index(["tenant_id", "kiosk_id"]);
        })
        .await
}
