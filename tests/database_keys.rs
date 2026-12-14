mod support;

use app::models::User;
use app::support::permissions::Permission;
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

fn row(table: &str, key: &str) -> String {
    let keys = json!({"id":key}).to_string();
    let encoded: String = keys.bytes().map(|byte| format!("%{byte:02X}")).collect();
    format!("/database/rows?table={table}&keys={encoded}")
}

#[laravel::test(app = with_browser)]
#[ignore = "Requires the disposable browser schema with text keys"]
async fn text_keys_identify_exactly_one_row_and_can_change(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let pool = sqlx::MySqlPool::connect(&std::env::var("TEST_HOTEL_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let read =
        || sqlx::query_as::<_, (String, String)>("SELECT id, name FROM home_categories ORDER BY id").fetch_all(&pool);
    let save = |key: &str, column: &str, original: &str, value: &str| {
        app.put("/database/rows").acting_as(&owner).json(json!({
            "table":"home_categories","keys":json!({"id":key}).to_string(),
            "changes":json!([{"column":column,"original":original,"value":value}]).to_string(),
            "confirmation":"home_categories","current_password":"password"
        }))
    };
    app.post("/database/queries")
        .acting_as(&owner)
        .json(json!({"sql":"SELECT id, name FROM home_categories","page":1}))
        .await
        .assert_ok()
        .assert_json_path("result.columns.0.editable", true)
        .assert_json_path("result.columns.1.editable", true)
        .assert_json_count_at("result.rows", 2);
    for key in ["01", "1 ", "0001"] {
        save(key, "name", "Second", "Renamed")
            .await
            .assert_ok()
            .assert_json_path_where("error", |message: String| !message.is_empty());
        app.get(row("home_categories", key))
            .acting_as(&owner)
            .await
            .assert_ok()
            .assert_json_path_where("error", |message: String| !message.is_empty());
    }
    let stock = vec![
        ("001".to_owned(), "First".to_owned()),
        ("1".to_owned(), "Second".to_owned()),
    ];
    assert_eq!(read().await.unwrap(), stock);
    for (key, column, original, value) in [
        ("1", "name", "Second", "Renamed"),
        ("1", "id", "1", "2"),
        ("2", "id", "2", "1"),
        ("1", "name", "Renamed", "Second"),
    ] {
        save(key, column, original, value)
            .await
            .assert_ok()
            .assert_json_path("error", json!(null));
    }
    assert_eq!(read().await.unwrap(), stock);
    Ok(())
}

#[laravel::test(app = with_browser)]
#[ignore = "Requires the disposable browser schema with text keys"]
async fn the_row_editor_loads_and_saves_complete_long_values(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let pool = sqlx::MySqlPool::connect(&std::env::var("TEST_HOTEL_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let read =
        || sqlx::query_scalar::<_, String>("SELECT heightmap FROM room_models WHERE id='model_2'").fetch_one(&pool);
    let stock = read().await.unwrap();
    assert!(stock.chars().count() > 2000);
    app.post("/database/queries")
        .acting_as(&owner)
        .json(json!({"sql":"SELECT id, heightmap FROM room_models WHERE id LIKE 'model_2%' ORDER BY id","page":1}))
        .await
        .assert_ok()
        .assert_json_path_where("result.rows.0.1", |cell: String| {
            cell.chars().count() == 513 && cell.ends_with('…')
        });
    app.get(row("room_models", "model_2"))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_json_path("error", json!(null))
        .assert_json_path("result.table", "room_models")
        .assert_json_count_at("result.rows", 1)
        .assert_json_count_at("result.columns", 14)
        .assert_json_path("result.rows.0.0", "model_2")
        .assert_json_path("result.rows.0.5", stock.as_str())
        .assert_json_path("result.columns.5.schema.limit", 65535);
    let longer = format!("{stock}\r\n00…");
    for (from, to) in [(&stock, &longer), (&longer, &stock)] {
        app.put("/database/rows")
            .acting_as(&owner)
            .json(json!({
                "table":"room_models","keys":r#"{"id":"model_2"}"#,
                "changes":json!([{"column":"heightmap","original":from,"value":to}]).to_string(),
                "confirmation":"room_models","current_password":"password"
            }))
            .await
            .assert_ok()
            .assert_json_path("error", json!(null));
        assert_eq!(&read().await.unwrap(), to);
    }
    Ok(())
}

#[laravel::test]
async fn reading_one_row_requires_browse_access(app: Application) -> laravel::Result<()> {
    let path = row("users", "1");
    app.get(&path).await.assert_redirect_to("/login");
    let viewer = support::admin_with(&[Permission::DatabaseView, Permission::DatabaseEdit]).await?;
    app.get(&path).acting_as(&viewer).await.assert_forbidden();
    Ok(())
}
