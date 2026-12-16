//! Shared kiosks, the faces kept to check them against, and what each punch says of its face.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("kiosk_devices", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("site_id");
            table.string("name").length(100);
            table.string("face_policy").length(10).default("photo");
            table.timestamp("last_seen_at").nullable();
            table.timestamp("archived_at").nullable();
            table.timestamps();

            table.index(["tenant_id", "site_id"]);
        })
        .await?;
    tx.schema()
        .create("face_references", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("employee_id");
            table.string("provider").length(20);
            // What the provider made of the face, sealed with the application's key.
            table.text("reference");
            table.string("consented_by_sub").length(100);
            table.timestamps();

            table.unique(["tenant_id", "employee_id"]);
        })
        .await?;
    tx.schema()
        .alter("punches", |table| {
            table.big_integer("kiosk_id").nullable();
            table.string("face_status").length(12).nullable();
            table.double("face_similarity").nullable();
        })
        .await
}
