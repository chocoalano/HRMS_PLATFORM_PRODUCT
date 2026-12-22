//! What follows a hire: the record that an application became an employee, the templates of what
//! has to be ready for a new one, and the tasks made from them. A task's note is encrypted: it is
//! about a person. An application is converted at most once.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("ats_conversions", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("application_id");
            table.big_integer("candidate_id");
            table.big_integer("requisition_id");
            table.big_integer("employee_id");
            table.string("mode").length(10);
            table.date("start_date");
            table.string("converted_by_sub");
            table.timestamps();

            table.unique(["tenant_id", "application_id"]);
            table.index(["tenant_id", "employee_id"]);
        })
        .await?;
    tx.schema()
        .create("ats_onboarding_templates", |table| {
            table.id();
            table.big_integer("tenant_id");
            // None is the company's usual one.
            table.big_integer("department_id").nullable();
            table.string("name").length(120);
            table.timestamps();

            table.unique(["tenant_id", "department_id"]);
        })
        .await?;
    // A unique constraint lets any number of NULLs through.
    tx.query(
        "CREATE UNIQUE INDEX ats_onboarding_templates_usual ON ats_onboarding_templates (tenant_id) \
         WHERE department_id IS NULL",
    )
    .statement()
    .await?;
    tx.schema()
        .create("ats_onboarding_template_items", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("template_id");
            table.integer("position");
            table.string("title").length(150);
            table.string("task_group").length(10);
            table.string("kind").length(16);
            table.integer("due_days");
            table.big_integer("owner_employee_id").nullable();
            table.boolean("requires_evidence");
            // Places of other lines of the same template, from 1.
            table.json("depends_on");
            table.timestamps();

            table.unique(["tenant_id", "template_id", "position"]);
        })
        .await?;
    tx.schema()
        .create("ats_onboarding_tasks", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("conversion_id");
            table.big_integer("employee_id");
            table.integer("position");
            table.string("title").length(150);
            table.string("task_group").length(10);
            table.string("kind").length(16);
            table.date("due_on");
            table.big_integer("owner_employee_id").nullable();
            table.boolean("requires_evidence");
            // Ids of the tasks to be done first.
            table.json("depends_on");
            table.string("status").length(8);
            table.text("note").nullable();
            // The pay a salary task is to enter.
            table.big_integer("amount").nullable();
            table.string("evidence_path").nullable();
            table.string("evidence_name").nullable();
            table.string("evidence_mime").length(100).nullable();
            table.string("evidence_sha256").length(64).nullable();
            table.string("done_by_sub").nullable();
            table.timestamp("done_at").nullable();
            table.date("reminded_on").nullable();
            table.date("escalated_on").nullable();
            table.timestamps();

            table.index(["tenant_id", "conversion_id"]);
            table.index(["tenant_id", "owner_employee_id", "status"]);
            table.index(["tenant_id", "status", "due_on"]);
        })
        .await?;

    Ok(())
}
