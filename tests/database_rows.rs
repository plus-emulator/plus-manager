mod support;

use app::models::User;
use app::support::permissions::Permission::*;
use laravel::testing::prelude::*;
use serde_json::Value;

const ROWS: &str = "/database/rows";

fn with_browser() -> Application {
    let url = std::env::var("TEST_HOTEL_DATABASE_URL").unwrap();
    app::testing::configure()
        .with_envs([
            ("HOTEL_DATABASE_URL", url.as_str()),
            ("BROWSER_DATABASE_URL", url.as_str()),
        ])
        .create()
}

fn payload(table: &str, values: Value, confirmation: &str) -> Value {
    json!({"table":table,"values":values.to_string(),"confirmation":confirmation,"current_password":"password"})
}

#[laravel::test]
async fn database_actions_have_independent_permissions(app: Application) -> laravel::Result<()> {
    for permissions in [
        vec![DatabaseView, DatabaseBrowse, DatabaseEdit, DatabaseManage],
        vec![DatabaseCreate, DatabaseDelete],
        vec![DatabaseView, DatabaseCreate, DatabaseDelete],
        vec![DatabaseBrowse, DatabaseCreate, DatabaseDelete],
    ] {
        let user = support::admin_with(&permissions).await?;
        app.post(ROWS).acting_as(&user).await.assert_forbidden();
        app.delete(ROWS).acting_as(&user).await.assert_forbidden();
    }
    let creator = support::admin_with(&[DatabaseView, DatabaseBrowse, DatabaseCreate]).await?;
    let remover = support::admin_with(&[DatabaseView, DatabaseBrowse, DatabaseDelete]).await?;
    app.delete(ROWS).acting_as(&creator).await.assert_forbidden();
    app.post(ROWS).acting_as(&remover).await.assert_forbidden();
    let mut invalid = payload("items_youtube", json!({}), "wrong");
    invalid["current_password"] = json!("wrong");
    app.post(ROWS)
        .acting_as(&creator)
        .json(invalid.clone())
        .await
        .assert_invalid(&["current_password"]);
    app.delete(ROWS)
        .acting_as(&remover)
        .json(invalid)
        .await
        .assert_invalid(&["current_password"]);
    app.post("/database/queries")
        .acting_as(&creator)
        .json(json!({"sql":"SELECT id FROM users","page":1}))
        .await
        .assert_forbidden();
    for (permission, denied) in [(DatabaseAnalyze, "check"), (DatabaseManage, "analyze")] {
        let staff = support::admin_with(&[DatabaseView, permission]).await?;
        app.post("/database/checks")
            .acting_as(&staff)
            .form([("operation", denied), ("table", "furniture")])
            .await
            .assert_forbidden();
    }
    Ok(())
}

#[laravel::test(app=with_browser)]
#[ignore = "Requires disposable hotel database with row grants"]
async fn database_create_and_delete_check_entire_composite_row(app: Application) -> laravel::Result<()> {
    let pool = sqlx::MySqlPool::connect(&std::env::var("TEST_HOTEL_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let creator = support::admin_with(&[DatabaseView, DatabaseBrowse, DatabaseCreate]).await?;
    let remover = support::admin_with(&[DatabaseView, DatabaseBrowse, DatabaseDelete]).await?;
    let table = "catalog_page_texts";
    let values = json!({"page_id":"2123950","slot":"249","text":"<b>Panel's</b> test"});
    let confirm = "DELETE catalog_page_texts page_id=2123950, slot=249";
    let read = "SELECT * FROM catalog_page_texts";
    app.post("/database/queries")
        .acting_as(&creator)
        .json(json!({"sql":read,"page":1}))
        .await
        .assert_ok()
        .assert_json_count_at("result.create_fields", 3);
    for invalid in [
        payload(table, values.clone(), "wrong"),
        payload(
            table,
            json!({"page_id":"2123950","slot":"249","text":"a".repeat(513)}),
            "CREATE catalog_page_texts",
        ),
        payload("users", json!({"username":"fake"}), "CREATE users"),
    ] {
        app.post(ROWS)
            .acting_as(&creator)
            .json(invalid)
            .await
            .assert_ok()
            .assert_json_path_where("error", |e: String| !e.is_empty());
    }
    app.post(ROWS)
        .acting_as(&creator)
        .json(payload(table, values.clone(), "CREATE catalog_page_texts"))
        .await
        .assert_ok()
        .assert_json_path("error", json!(null));
    app.post("/database/queries")
        .acting_as(&remover)
        .json(json!({"sql":read,"page":1}))
        .await
        .assert_ok()
        .assert_json_path("result.deletable", true);
    let lookup = "SELECT text FROM catalog_page_texts WHERE page_id=2123950 AND slot=249";
    for invalid in [
        payload(table, values.clone(), "DELETE catalog_page_texts"),
        payload(table, json!({"page_id":"2123950","slot":"249"}), confirm),
        payload(
            table,
            json!({"page_id":"2123950","slot":"249","text":"<b>panel's</b> test"}),
            confirm,
        ),
        payload(
            table,
            json!({"page_id":"2123950","slot":"249","text":"<b>Panel's</b> test","ignored":"1"}),
            confirm,
        ),
        payload("users", json!({"id":"1"}), "DELETE users id=1"),
    ] {
        app.delete(ROWS)
            .acting_as(&remover)
            .json(invalid)
            .await
            .assert_ok()
            .assert_json_path_where("error", |e: String| !e.is_empty());
    }
    assert_eq!(
        sqlx::query_scalar::<_, String>(lookup).fetch_one(&pool).await.unwrap(),
        "<b>Panel's</b> test"
    );
    app.delete(ROWS)
        .acting_as(&remover)
        .json(payload(table, values.clone(), confirm))
        .await
        .assert_ok()
        .assert_json_path("error", json!(null));
    assert!(
        sqlx::query_scalar::<_, String>(lookup)
            .fetch_optional(&pool)
            .await
            .unwrap()
            .is_none()
    );
    app.delete(ROWS)
        .acting_as(&remover)
        .json(payload(table, values, confirm))
        .await
        .assert_json_path_where("error", |e: String| !e.is_empty());
    for action in ["database.create", "database.delete"] {
        app.assert_database_has("audit_logs", json!({"action":action})).await;
    }
    Ok(())
}

#[laravel::test(app=with_browser)]
#[ignore = "Requires disposable hotel database with row grants"]
async fn database_generated_ids_and_partial_projections_are_protected(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let table = "items_youtube";
    let mut values = json!({"youtube_id":"Abc_123-xyz","title":"Sample","description":"Example","enabled":"0"});
    let mut forged = values.clone();
    forged["id"] = json!("1");
    app.post(ROWS)
        .acting_as(&owner)
        .json(payload(table, forged, "CREATE items_youtube"))
        .await
        .assert_json_path_where("error", |e: String| !e.is_empty());
    app.post(ROWS)
        .acting_as(&owner)
        .json(payload(table, values.clone(), "CREATE items_youtube"))
        .await
        .assert_json_path("error", json!(null));
    app.post("/database/queries")
        .acting_as(&owner)
        .json(json!({"sql":"SELECT id,title FROM items_youtube","page":1}))
        .await
        .assert_json_path("result.deletable", false);
    let pool = sqlx::MySqlPool::connect(&std::env::var("TEST_HOTEL_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let id: String = sqlx::query_scalar("SELECT CAST(id AS CHAR) FROM items_youtube WHERE youtube_id='Abc_123-xyz'")
        .fetch_one(&pool)
        .await
        .unwrap();
    values["id"] = json!(id);
    app.delete(ROWS)
        .acting_as(&owner)
        .json(payload(table, values, &format!("DELETE items_youtube id={id}")))
        .await
        .assert_json_path("error", json!(null));
    Ok(())
}

#[laravel::test(app=with_browser)]
#[ignore = "Requires disposable hotel database with row grants"]
async fn rows_with_long_values_can_be_deleted(app: Application) -> laravel::Result<()> {
    let remover = support::admin_with(&[DatabaseView, DatabaseBrowse, DatabaseQuery, DatabaseDelete]).await?;
    let values = json!({"page_id":"2123951","slot":"248","text":"long ".repeat(120)});
    let confirm = "DELETE catalog_page_texts page_id=2123951, slot=248";
    app.post("/database/queries")
        .acting_as(&remover)
        .json(json!({"sql":"DELETE FROM catalog_page_texts WHERE page_id=2123951 AND slot=248","page":1}))
        .await
        .assert_ok()
        .assert_json_path("error", json!(null))
        .assert_json_path("result.rows.0.2", "long ".repeat(120));
    app.delete(ROWS)
        .acting_as(&remover)
        .json(payload("catalog_page_texts", values, confirm))
        .await
        .assert_ok()
        .assert_json_path("error", json!(null));
    Ok(())
}

#[laravel::test(app=with_browser)]
#[ignore = "Requires disposable hotel database with row grants and tests/slow_guard_view.sql"]
async fn row_actions_work_when_the_guard_view_is_slower_than_the_query_limit(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let read = json!({"sql":"SELECT * FROM catalog_page_texts","page":1});
    let started = std::time::Instant::now();
    app.post("/database/queries")
        .acting_as(&owner)
        .json(read.clone())
        .await
        .assert_ok()
        .assert_json_path("error", json!(null))
        .assert_json_path("result.deletable", true)
        .assert_json_count_at("result.create_fields", 3);
    assert!(
        started.elapsed().as_secs() >= 3,
        "the guard view should be slow in this test"
    );
    let cached = std::time::Instant::now();
    app.post("/database/queries")
        .acting_as(&owner)
        .json(read)
        .await
        .assert_json_path("result.deletable", true);
    assert!(
        cached.elapsed().as_secs() < 3,
        "a recent guard result should be reused for page loads"
    );
    let values = json!({"page_id":"2123950","slot":"247","text":"slow guard"});
    app.post(ROWS)
        .acting_as(&owner)
        .json(payload(
            "catalog_page_texts",
            values.clone(),
            "CREATE catalog_page_texts",
        ))
        .await
        .assert_ok()
        .assert_json_path("error", json!(null));
    app.delete(ROWS)
        .acting_as(&owner)
        .json(payload(
            "catalog_page_texts",
            values,
            "DELETE catalog_page_texts page_id=2123950, slot=247",
        ))
        .await
        .assert_ok()
        .assert_json_path("error", json!(null));
    Ok(())
}
