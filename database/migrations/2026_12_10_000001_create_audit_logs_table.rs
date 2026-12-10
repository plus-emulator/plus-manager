use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("audit_logs", |table| {
            table.id();
            table.foreign_id("user_id").nullable().references("users").null_on_delete();
            table.string("username");
            table.string("action");
            table.string("target").nullable();
            table.string("ip").length(45).nullable();
            table.timestamp("created_at");

            table.index(["created_at"]);
        })
        .await
}
