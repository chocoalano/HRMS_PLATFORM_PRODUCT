//! Takes the ceiling out of what approvers of cash advances already asked for can read: it is a
//! multiple of the salary. The check keeps what was asked for.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        "UPDATE approval_requests SET checks = ( \
             SELECT json_agg( \
                 CASE WHEN one->>'label' = 'Batas kasbon' \
                 THEN json_build_object( \
                     'label', one->>'label', \
                     'value', regexp_replace(one->>'value', ' dari paling banyak .*$', ', masih dalam batas'), \
                     'ok', (one->>'ok')::boolean) \
                 ELSE one END ORDER BY place) \
             FROM json_array_elements(checks) WITH ORDINALITY AS listed(one, place)) \
         WHERE subject = 'cash_advance' AND checks::text LIKE '%dari paling banyak%'",
    )
    .statement()
    .await?;

    Ok(())
}
