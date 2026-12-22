//! Performance: cycles and who takes part, the competency library and each cycle's copy of it,
//! goals with what is measured of them, the history of the answers to a person's goals, and the
//! check-ins. Notes about a person are encrypted. Targets and records are in ten-thousandths.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("performance_cycles", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("name").length(120);
            table.date("starts_on");
            table.date("ends_on");
            table.date("join_until");
            table.string("scope_kind").length(12);
            table.json("scope_names");
            table.string("cadence").length(10);
            // Weights, scale, anonymity threshold and cap; fixed once the cycle leaves draft.
            table.json("settings");
            table.string("status").length(14);
            table.date("opened_on").nullable();
            table.date("started_on").nullable();
            table.string("client_key").length(64).nullable();
            table.string("created_by_sub");
            table.timestamps();

            table.unique(["tenant_id", "name"]);
            table.unique(["tenant_id", "created_by_sub", "client_key"]);
        })
        .await?;
    tx.schema()
        .create("performance_participants", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("cycle_id");
            table.big_integer("employee_id");
            table.big_integer("manager_employee_id").nullable();
            table.string("department").nullable();
            table.string("position").nullable();
            table.string("branch").nullable();
            table.string("plan_status").length(10);
            table.integer("plan_version");
            table.text("plan_note").nullable();
            table.date("submitted_on").nullable();
            table.date("decided_on").nullable();
            table.string("decided_by_sub").nullable();
            table.timestamps();

            table.unique(["tenant_id", "cycle_id", "employee_id"]);
            table.index(["tenant_id", "cycle_id", "manager_employee_id"]);
            table.index(["tenant_id", "employee_id"]);
        })
        .await?;
    tx.schema()
        .create("performance_competencies", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("name").length(120);
            table.text("description");
            // One description for each point of the scale.
            table.json("levels");
            table.timestamp("archived_at").nullable();
            table.string("created_by_sub");
            table.timestamps();

            table.index(["tenant_id", "name"]);
        })
        .await?;
    // Only those in use must differ.
    tx.query(
        "CREATE UNIQUE INDEX performance_competencies_name ON performance_competencies (tenant_id, lower(name)) \
         WHERE archived_at IS NULL",
    )
    .statement()
    .await?;
    tx.schema()
        .create("performance_cycle_competencies", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("cycle_id");
            table.big_integer("competency_id");
            table.string("target").length(10);
            table.string("target_name").length(150);
            table.string("name").length(120);
            table.text("description");
            table.json("levels");
            table.timestamps();

            table.index(["tenant_id", "cycle_id"]);
        })
        .await?;
    tx.schema()
        .create("performance_goals", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("cycle_id");
            table.string("level").length(10);
            table.string("department").nullable();
            table.big_integer("employee_id").nullable();
            table.big_integer("parent_id").nullable();
            table.string("kind").length(3);
            table.string("title").length(150);
            table.text("description");
            table.integer("weight");
            table.string("client_key").length(64).nullable();
            table.string("created_by_sub");
            table.timestamps();

            table.unique(["tenant_id", "created_by_sub", "client_key"]);
            table.index(["tenant_id", "cycle_id", "employee_id"]);
            table.index(["tenant_id", "parent_id"]);
        })
        .await?;
    tx.schema()
        .create("performance_measures", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("goal_id");
            table.integer("position");
            table.string("title").length(150);
            table.string("direction").length(10);
            table.big_integer("target");
            table.string("unit").length(30);
            table.big_integer("actual").nullable();
            table.date("actual_on").nullable();
            table.timestamps();

            table.index(["tenant_id", "goal_id"]);
        })
        .await?;
    tx.schema()
        .create("performance_plan_reviews", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("cycle_id");
            table.big_integer("employee_id");
            table.string("action").length(10);
            table.integer("version");
            table.text("note").nullable();
            table.string("actor_sub");
            table.big_integer("actor_employee_id").nullable();
            table.json("snapshot");
            table.timestamps();

            table.index(["tenant_id", "cycle_id", "employee_id"]);
        })
        .await?;
    tx.schema()
        .create("performance_checkins", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("cycle_id");
            table.big_integer("goal_id");
            table.string("author_sub");
            table.big_integer("author_employee_id").nullable();
            table.date("checked_on");
            table.text("note").nullable();
            table.json("recorded");
            table.string("evidence_path").nullable();
            table.string("evidence_name").nullable();
            table.string("evidence_mime").length(100).nullable();
            table.string("evidence_sha256").length(64).nullable();
            table.string("client_key").length(64).nullable();
            table.timestamps();

            table.unique(["tenant_id", "author_sub", "client_key"]);
            table.index(["tenant_id", "goal_id"]);
        })
        .await?;

    Ok(())
}
