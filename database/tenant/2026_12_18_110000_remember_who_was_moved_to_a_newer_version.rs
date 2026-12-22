//! Says, on an enrolment left behind on an older version of a course, which one took its place, so
//! that the time spent on it still counts as time spent learning.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("lms_enrollments", |table| {
            table.big_integer("moved_to_id").nullable();
        })
        .await?;

    Ok(())
}
