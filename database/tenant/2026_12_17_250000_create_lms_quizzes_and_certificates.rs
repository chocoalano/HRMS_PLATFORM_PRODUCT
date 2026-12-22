//! Quizzes and certificates: the question bank, the quiz of each course version with the copy of
//! its questions taken when it was published, the attempts, and the certificates given.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("lms_courses", |table| {
            // Whether completing the course gives a certificate, how long it holds, and how long
            // before that the course is to be taken again.
            table.boolean("certificate").default(true);
            table.integer("validity_months").nullable();
            table.integer("renew_days").default(30);
        })
        .await?;
    tx.schema()
        .alter("lms_enrollments", |table| {
            table.integer("extra_attempts").default(0);
            table.date("reminded_on").nullable();
            table.date("escalated_on").nullable();
        })
        .await?;
    tx.schema()
        .create("lms_questions", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("kind").length(8);
            table.string("topic").length(100);
            table.text("question");
            // A JSON list of the answers to choose from, and which of them is right.
            table.text("options");
            table.integer("correct");
            table.boolean("archived");
            table.string("client_key").length(64).nullable();
            table.string("created_by_sub");
            table.timestamps();

            table.unique(["tenant_id", "created_by_sub", "client_key"]);
        })
        .await?;
    tx.schema()
        .create("lms_quizzes", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("version_id");
            table.integer("pass_score");
            table.integer("time_limit_minutes").nullable();
            table.integer("max_attempts");
            // How many of the chosen questions each attempt draws; all of them when empty.
            table.integer("draw").nullable();
            // A JSON list of the bank questions chosen.
            table.text("question_ids");
            table.timestamps();

            table.unique(["tenant_id", "version_id"]);
        })
        .await?;
    tx.schema()
        .create("lms_quiz_items", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("version_id");
            table.big_integer("question_id");
            table.string("kind").length(8);
            table.text("question");
            table.text("options");
            table.integer("correct");
            table.integer("position");
            table.timestamps();

            table.index(["tenant_id", "version_id"]);
        })
        .await?;
    tx.schema()
        .create("lms_quiz_attempts", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("enrollment_id");
            table.big_integer("employee_id");
            table.big_integer("version_id");
            table.integer("number");
            table.string("status").length(10);
            table.timestamp("started_at");
            table.timestamp("deadline_at").nullable();
            table.timestamp("submitted_at").nullable();
            // What was drawn, and in what order each question's answers were shown.
            table.text("presented");
            table.text("answers").nullable();
            table.integer("correct_count");
            table.integer("question_count");
            table.boolean("passed");
            table.timestamps();

            table.unique(["tenant_id", "enrollment_id", "number"]);
            table.index(["tenant_id", "status"]);
        })
        .await?;
    tx.query("CREATE UNIQUE INDEX lms_quiz_attempts_open ON lms_quiz_attempts (tenant_id, enrollment_id) WHERE status = 'open'")
        .statement()
        .await?;
    tx.schema()
        .create("lms_certificates", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.string("serial").length(20);
            table.big_integer("enrollment_id");
            table.big_integer("course_id");
            table.big_integer("version_id");
            table.big_integer("employee_id");
            // As they were when it was given: what is printed does not change afterwards.
            table.string("employee_name");
            table.string("employee_number");
            table.string("course_title").length(150);
            table.integer("version_number");
            table.integer("score").nullable();
            table.date("issued_on");
            // The last day it holds.
            table.date("expires_on").nullable();
            // The day the course was assigned again because it was running out.
            table.date("renewed_on").nullable();
            table.timestamps();

            table.unique(["serial"]);
            table.unique(["tenant_id", "enrollment_id"]);
            table.index(["tenant_id", "employee_id"]);
        })
        .await?;

    Ok(())
}
