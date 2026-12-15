use laravel::db::AnyTransaction;
use spatie_permission::TeamRole;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    spatie_permission::migrate_for::<TeamRole>(tx).await
}
