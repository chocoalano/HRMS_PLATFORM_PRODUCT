//! Learning: courses, their versions with chapters and lessons, the rules that assign them, who is
//! enrolled on which version, and how far each person has got.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("lms_courses", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.boolean("mandatory");
            // Days from the assignment to the due date; a mandatory course has them.
            table.integer("due_days").nullable();
            table.boolean("archived");
            table.big_integer("published_version_id").nullable();
            table.string("client_key").length(64).nullable();
            table.string("created_by_sub");
            table.timestamps();

            table.unique(["tenant_id", "created_by_sub", "client_key"]);
        })
        .await?;
    tx.schema()
        .create("lms_course_versions", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("course_id");
            table.integer("number");
            table.string("status").length(10);
            table.string("title").length(150);
            table.text("description");
            table.date("published_on").nullable();
            table.string("published_by_sub").nullable();
            table.timestamps();

            table.unique(["tenant_id", "course_id", "number"]);
        })
        .await?;
    tx.query("CREATE UNIQUE INDEX lms_course_versions_draft ON lms_course_versions (tenant_id, course_id) WHERE status = 'draft'")
        .statement()
        .await?;
    tx.schema()
        .create("lms_chapters", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("version_id");
            table.string("title").length(150);
            table.integer("position");
            table.timestamps();

            table.index(["tenant_id", "version_id"]);
        })
        .await?;
    tx.schema()
        .create("lms_lessons", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("version_id");
            table.big_integer("chapter_id");
            table.string("kind").length(12);
            table.string("title").length(150);
            table.integer("position");
            table.text("body").nullable();
            table.string("url").length(2000).nullable();
            // Versions copied from one another share a file, which goes when no lesson names it.
            table.string("file_path").nullable();
            table.string("file_name").nullable();
            table.string("file_mime").length(100).nullable();
            table.big_integer("file_size").nullable();
            table.timestamps();

            table.index(["tenant_id", "version_id"]);
            table.index(["tenant_id", "file_path"]);
        })
        .await?;
    tx.schema()
        .create("lms_assignment_rules", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("course_id");
            table.string("kind").length(12);
            // A department, branch or position; empty for new hires.
            table.string("value");
            table.date("joined_since").nullable();
            table.string("created_by_sub");
            table.timestamps();

            table.unique(["tenant_id", "course_id", "kind", "value"]);
        })
        .await?;
    tx.schema()
        .create("lms_enrollments", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("course_id");
            table.big_integer("version_id");
            table.big_integer("employee_id");
            // A course taken again, as a certificate runs out, is another round.
            table.integer("round");
            table.string("source").length(12);
            table.date("assigned_on");
            table.date("due_on").nullable();
            table.string("assigned_by_sub").nullable();
            table.date("completed_on").nullable();
            table.date("cancelled_on").nullable();
            table.timestamps();

            table.unique(["tenant_id", "course_id", "employee_id", "round"]);
            table.index(["tenant_id", "employee_id"]);
            table.index(["tenant_id", "version_id"]);
        })
        .await?;
    tx.schema()
        .create("lms_lesson_progress", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("enrollment_id");
            table.big_integer("lesson_id");
            table.big_integer("employee_id");
            table.integer("seconds");
            table.timestamp("last_beat_at");
            table.date("opened_on");
            table.date("completed_on").nullable();
            table.timestamps();

            table.unique(["tenant_id", "enrollment_id", "lesson_id"]);
            table.index(["tenant_id", "employee_id", "last_beat_at"]);
        })
        .await?;

    Ok(())
}
