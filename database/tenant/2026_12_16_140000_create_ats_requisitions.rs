//! Requests for people to be hired, which nobody may hire for until they are agreed to.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("ats_requisitions", |table| {
            table.id();
            table.big_integer("tenant_id");
            // `REQ-<year>-<sequence>`, given once and never used again.
            table.string("number").length(20);
            table.string("title").length(150);
            table.big_integer("department_id").nullable();
            table.string("position_title").length(150);
            table.integer("headcount");
            table.integer("hired_count").default(0);
            table.string("reason").length(20);
            table.string("reason_note").length(1000);
            // Gross pay a month for one person, in whole rupiah.
            table.big_integer("salary_min");
            table.big_integer("salary_max");
            table.date("target_date");
            table.string("status").length(12);
            // What the form that made it was opened with, so that sending it twice makes one.
            table.string("client_key").length(64).nullable();
            table.string("requested_by_sub");
            table.big_integer("requested_by_employee_id");
            table.big_integer("approval_request_id").nullable();
            table.string("decided_by_sub").nullable();
            table.timestamp("decided_at").nullable();
            table.string("decision_note").length(300).nullable();
            table.timestamp("opened_at").nullable();
            table.timestamp("closed_at").nullable();
            table.string("close_reason").length(500).nullable();
            table.timestamps();

            table.unique(["tenant_id", "number"]);
            table.unique(["tenant_id", "requested_by_sub", "client_key"]);
            table.index(["tenant_id", "status"]);
        })
        .await
}
