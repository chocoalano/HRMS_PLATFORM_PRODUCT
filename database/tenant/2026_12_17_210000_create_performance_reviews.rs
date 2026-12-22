//! Reviews: the peers a person asks for, who reviews whom, and what peers and subordinates sent.
//!
//! The last table is what keeps a 360 review anonymous, by what it does not have: no reviewer, no
//! assignment, no time, and no numbered key, whose order would be the order of sending. Its key is a
//! random UUID, and the rows about one person are all rewritten whenever one is added.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("performance_cycles", |table| {
            table.date("review_opened_on").nullable();
        })
        .await?;
    tx.schema()
        .create("performance_peer_proposals", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("cycle_id");
            table.big_integer("subject_employee_id");
            table.big_integer("peer_employee_id");
            table.string("status").length(10);
            table.string("decided_by_sub").nullable();
            table.timestamps();

            table.unique(["tenant_id", "cycle_id", "subject_employee_id", "peer_employee_id"]);
        })
        .await?;
    tx.schema()
        .create("performance_review_assignments", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("cycle_id");
            table.big_integer("subject_employee_id");
            table.big_integer("reviewer_employee_id");
            table.string("relation").length(12);
            table.boolean("submitted");
            // The draft, or what was sent under the reviewer's name. Encrypted; emptied once what a
            // peer or subordinate sent has moved away.
            table.text("answers").nullable();
            // Who wrote the draft. It is shown to that account alone, so that pointing the employee
            // record at another account does not hand over what was written.
            table.string("drafted_by_sub").nullable();

            table.unique([
                "tenant_id",
                "cycle_id",
                "subject_employee_id",
                "reviewer_employee_id",
                "relation",
            ]);
            table.index(["tenant_id", "cycle_id", "reviewer_employee_id"]);
        })
        .await?;
    tx.schema()
        .create("performance_anonymous_responses", |table| {
            table.string("id").length(36).primary();
            table.big_integer("tenant_id");
            table.big_integer("cycle_id");
            table.big_integer("subject_employee_id");
            table.string("relation").length(12);
            table.text("answers");

            table.index(["tenant_id", "cycle_id", "subject_employee_id"]);
        })
        .await?;

    Ok(())
}
