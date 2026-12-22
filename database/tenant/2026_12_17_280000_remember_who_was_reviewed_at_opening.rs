//! Keeps, on each participant, whether anyone was asked to review them when reviews opened. The
//! assignments alone could not say: a manager's is removed when the reporting line is, and the next
//! manager was then never asked.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("performance_participants", |table| {
            table.boolean("asked_at_opening").default(false);
        })
        .await?;
    tx.query(
        "UPDATE performance_participants AS taking SET asked_at_opening = TRUE \
         WHERE EXISTS (SELECT 1 FROM performance_review_assignments AS asked \
                       WHERE asked.tenant_id = taking.tenant_id AND asked.cycle_id = taking.cycle_id \
                         AND asked.subject_employee_id = taking.employee_id)",
    )
    .statement()
    .await?;

    Ok(())
}
