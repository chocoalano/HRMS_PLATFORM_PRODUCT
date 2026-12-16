//! The pipeline of a requisition: its own copy of the stages, the candidates on them and their
//! history, interviews and scorecards. A requisition that was opened before the pipeline existed is
//! given the usual stages here, which runs once.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("ats_stages", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("requisition_id");
            table.string("name").length(60);
            table.integer("position");
            table.string("kind").length(10);
            table.timestamps();

            table.unique(["tenant_id", "requisition_id", "name"]);
        })
        .await?;
    tx.schema()
        .create("ats_applications", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("candidate_id");
            table.big_integer("requisition_id");
            table.big_integer("stage_id");
            table.string("status").length(10);
            // Goes up with every change, so that a card someone else moved is not moved again.
            table.integer("version");
            table.timestamp("changed_at");
            table.timestamps();

            table.unique(["tenant_id", "candidate_id", "requisition_id"]);
            table.index(["tenant_id", "requisition_id"]);
        })
        .await?;
    tx.schema()
        .create("ats_stage_history", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("application_id");
            table.string("event").length(12);
            table.string("from_stage_name").length(60).nullable();
            // The stage may be renamed or removed later; the name is what it was then.
            table.big_integer("to_stage_id");
            table.string("to_stage_name").length(60);
            table.string("by_sub");
            // Free text about a person, encrypted.
            table.text("reason").nullable();
            table.timestamp("at");

            table.index(["tenant_id", "application_id"]);
        })
        .await?;
    tx.schema()
        .create("ats_interviews", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("application_id");
            table.timestamp("starts_at");
            table.timestamp("ends_at");
            table.string("place").length(200);
            table.string("note").length(1000);
            table.json("criteria");
            table.timestamp("cancelled_at").nullable();
            // What the form that made it was opened with, so that sending it twice makes one.
            table.string("client_key").length(64).nullable();
            table.string("created_by_sub");
            table.timestamps();

            table.unique(["tenant_id", "created_by_sub", "client_key"]);
            table.index(["tenant_id", "application_id"]);
        })
        .await?;
    tx.schema()
        .create("ats_interviewers", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("interview_id");
            table.big_integer("employee_id");
            table.timestamps();

            table.unique(["tenant_id", "interview_id", "employee_id"]);
            table.index(["tenant_id", "employee_id"]);
        })
        .await?;
    tx.schema()
        .create("ats_scorecards", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("application_id");
            table.big_integer("interview_id");
            table.big_integer("evaluator_employee_id");
            table.json("scores");
            table.integer("total");
            table.text("note").nullable();
            table.timestamp("submitted_at");
            table.timestamps();

            table.unique(["tenant_id", "interview_id", "evaluator_employee_id"]);
            table.index(["tenant_id", "application_id"]);
        })
        .await?;

    give_stages(tx).await
}

/// Gives every requisition that was opened and has no stages the usual ones, as `DEFAULT_STAGES` of
/// the recruitment domain had them when this was written: a migration uses nothing of the
/// application, and a later change of the list changes no requisition kept already.
pub async fn give_stages(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        "INSERT INTO ats_stages (tenant_id, requisition_id, name, position, kind, created_at, updated_at) \
         SELECT r.tenant_id, r.id, usual.name, usual.position, usual.kind, now(), now() \
         FROM ats_requisitions r \
         CROSS JOIN (VALUES ('Applied', 1, 'active'), ('Screening', 2, 'active'), ('HR Interview', 3, 'active'), \
             ('User Interview', 4, 'active'), ('Technical Test', 5, 'active'), ('Offering', 6, 'active'), \
             ('Hired', 7, 'hired'), ('Rejected', 8, 'rejected')) AS usual (name, position, kind) \
         WHERE r.opened_at IS NOT NULL AND NOT EXISTS (SELECT 1 FROM ats_stages made \
             WHERE made.tenant_id = r.tenant_id AND made.requisition_id = r.id)",
    )
    .statement()
    .await?;

    Ok(())
}
