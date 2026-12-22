//! Closes the failed-deduction exceptions of installments paid off early. Settling did not close
//! them, and neither putting an installment off nor writing it off is possible once it is paid.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        "UPDATE payroll_exceptions AS stuck \
         SET status = 'resolved', note = 'Kasbon sudah dilunasi lebih awal', \
             resolved_at = NOW(), updated_at = NOW() \
         WHERE stuck.kind = 'deduction_failed' AND stuck.status = 'open' \
           AND EXISTS (SELECT 1 FROM cash_advance_installments AS paid \
                       WHERE paid.id = stuck.subject_id AND paid.tenant_id = stuck.tenant_id \
                         AND paid.status = 'settled')",
    )
    .statement()
    .await?;

    Ok(())
}
