use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("two_factor_policy", |table| {
            table.id();
        })
        .await?;

    tx.schema()
        .create("two_factors", |table| {
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.text("secret");
            table.big_integer("last_step");
            table.primary(["user_id"]);
        })
        .await?;

    tx.schema()
        .create("two_factor_recovery_codes", |table| {
            table.foreign_id("user_id");
            table
                .foreign(["user_id"])
                .references("two_factors", ["user_id"])
                .cascade_on_delete();
            table.string("digest");
            table.primary(["user_id", "digest"]);
        })
        .await
}
