use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("roles", |table| {
            table.id();
            table.string("name").unique();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("role_permissions", |table| {
            table.foreign_id("role_id").constrained().cascade_on_delete();
            table.string("permission");

            table.primary(["role_id", "permission"]);
        })
        .await?;

    tx.schema()
        .create("role_user", |table| {
            table.foreign_id("role_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();

            table.unique(["role_id", "user_id"]);
        })
        .await
}
