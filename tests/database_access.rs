mod support;

use app::models::User;
use app::support::permissions::Permission;
use laravel::testing::prelude::*;

#[laravel::test]
async fn database_readers_cannot_submit_edits(app: Application) -> laravel::Result<()> {
    let reader = support::admin_with(&[Permission::DatabaseView, Permission::DatabaseBrowse]).await?;
    app.post("/database/edits").acting_as(&reader).await.assert_forbidden();
    let editor = support::admin_with(&[Permission::DatabaseView, Permission::DatabaseEdit]).await?;
    app.post("/database/edits").acting_as(&editor).await.assert_forbidden();
    let blind = support::admin_with(&[Permission::DatabaseBrowse, Permission::DatabaseEdit]).await?;
    app.post("/database/queries").acting_as(&blind).await.assert_forbidden();
    app.post("/database/edits").acting_as(&blind).await.assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn database_edit_failures_are_limited_and_audited(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let payload = json!({"table":"catalog_pages","column":"caption","keys":r#"{"id":"1"}"#,"original":"Page","value":"New page","confirmation":"catalog_pages.caption","current_password":"wrong"});
    for _ in 0..5 {
        app.post("/database/edits")
            .acting_as(&owner)
            .json(payload.clone())
            .await
            .assert_invalid(&["current_password"]);
    }
    app.post("/database/edits")
        .acting_as(&owner)
        .json(payload)
        .await
        .assert_status(429);
    app.assert_database_has("audit_logs", json!({"action":"database.denied"}))
        .await;
    Ok(())
}
