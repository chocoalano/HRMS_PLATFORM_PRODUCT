//! Calibration and publication: the committee, the figures of each person as they stood when reviews
//! closed, every change the committee made to them and why, and the potential a manager gives.
//!
//! The figures are kept rather than computed again, so that nothing changed later moves a
//! calibrated or published result.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("performance_participants", |table| {
            table.string("potential").length(6).nullable();
            table.string("potential_by_sub").nullable();
        })
        .await?;
    tx.schema()
        .create("performance_committee_members", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("cycle_id");
            table.big_integer("employee_id");
            // The account appointed, which alone may act for the record.
            table.string("member_sub");
            table.boolean("all_departments");
            table.json("departments");
            table.timestamps();

            table.unique(["tenant_id", "cycle_id", "employee_id"]);
        })
        .await?;
    tx.schema()
        .create("performance_results", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("cycle_id");
            table.big_integer("employee_id");
            table.string("department").nullable();
            // The approval of the goals the figure was built on.
            table.integer("plan_version");
            // Scores are kept in ten-thousandths. The raw one is never written again.
            table.big_integer("kpi_score").nullable();
            table.big_integer("competency_score").nullable();
            table.big_integer("raw_score").nullable();
            table.string("potential").length(6).nullable();
            table.big_integer("calibrated_score").nullable();
            table.string("calibrated_potential").length(6).nullable();
            // Goes up with every change of the committee.
            table.integer("revision");
            // The groups that may be shown, their means and what they wrote. Encrypted.
            table.text("sheet");
            table.integer("box_number").nullable();
            table.date("published_on").nullable();
            table.date("acknowledged_on").nullable();
            table.text("response").nullable();
            table.timestamps();

            table.unique(["tenant_id", "cycle_id", "employee_id"]);
        })
        .await?;
    tx.schema()
        .create("performance_calibrations", |table| {
            table.id();
            table.big_integer("tenant_id");
            table.big_integer("cycle_id");
            table.big_integer("employee_id");
            table.big_integer("by_employee_id");
            table.string("by_sub");
            table.big_integer("score_before").nullable();
            table.big_integer("score_after").nullable();
            table.string("potential_before").length(6).nullable();
            table.string("potential_after").length(6).nullable();
            // Encrypted.
            table.text("reason");
            table.date("made_on");
            table.timestamps();

            table.index(["tenant_id", "cycle_id", "employee_id"]);
        })
        .await?;

    Ok(())
}
