use app::models::User;
use laravel::testing::prelude::*;

fn with_browser() -> Application {
    let url = std::env::var("TEST_HOTEL_DATABASE_URL").unwrap();
    app::testing::configure()
        .with_envs([
            ("HOTEL_DATABASE_URL", url.as_str()),
            ("BROWSER_DATABASE_URL", url.as_str()),
        ])
        .create()
}

#[laravel::test(app = with_browser)]
#[ignore = "Requires the disposable browser schema with text keys"]
async fn database_text_keys_are_read_only(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    app.post("/database/queries")
        .acting_as(&owner)
        .json(json!({"sql":"SELECT id, name FROM home_categories","page":1}))
        .await
        .assert_ok()
        .assert_json_path("result.columns.1.editable", false)
        .assert_json_count_at("result.rows", 2);
    Ok(())
}
