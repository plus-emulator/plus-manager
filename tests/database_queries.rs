mod support;

use app::models::User;
use app::support::permissions::Permission::*;
use laravel::testing::prelude::*;

const PATH: &str = "/database/queries";
const INSERT: &str = "INSERT INTO catalog_page_images (slot, page_id, image) VALUES (253,2123950,'launch')";
const UPDATE: &str = "update `catalog_pages` set caption = 'Owner''s shop', position=2 where id=2123950;";
const DELETE: &str = "DELETE FROM catalog_page_images WHERE slot = 1 AND page_id = 2123950";

fn with_browser() -> Application {
    let url = std::env::var("TEST_HOTEL_DATABASE_URL").unwrap();
    app::testing::configure()
        .with_envs([
            ("HOTEL_DATABASE_URL", url.as_str()),
            ("BROWSER_DATABASE_URL", url.as_str()),
        ])
        .create()
}

#[laravel::test]
async fn sql_previews_require_query_and_matching_row_permission(app: Application) -> laravel::Result<()> {
    for (permission, denied) in [
        (DatabaseManage, vec![INSERT, UPDATE, DELETE]),
        (DatabaseEdit, vec![INSERT, DELETE]),
        (DatabaseDelete, vec![INSERT, UPDATE]),
        (DatabaseCreate, vec![UPDATE, DELETE]),
    ] {
        let user = support::admin_with(&[DatabaseView, DatabaseBrowse, DatabaseQuery, permission]).await?;
        for sql in denied {
            app.post(PATH)
                .acting_as(&user)
                .json(json!({"sql":sql,"page":1}))
                .await
                .assert_forbidden();
        }
    }
    let user = support::admin_with(&[
        DatabaseView,
        DatabaseBrowse,
        DatabaseCreate,
        DatabaseEdit,
        DatabaseDelete,
    ])
    .await?;
    for sql in [INSERT, UPDATE, DELETE] {
        app.post(PATH)
            .acting_as(&user)
            .json(json!({"sql":sql,"page":1}))
            .await
            .assert_forbidden();
    }
    Ok(())
}

#[laravel::test(app=with_browser)]
#[ignore = "Requires disposable hotel database with row grants"]
async fn single_row_sql_returns_previews_without_writing(app: Application) -> laravel::Result<()> {
    for (permission, sql, expected) in [
        (
            DatabaseEdit,
            UPDATE,
            json!({"table":"catalog_pages","preview":{"kind":"edit","values":{"caption":"Owner's shop","position":"2"}}}),
        ),
        (
            DatabaseCreate,
            INSERT,
            json!({"table":"catalog_page_images","rows":[],"preview":{"kind":"create","values":{"slot":"253","page_id":"2123950","image":"launch"}}}),
        ),
        (
            DatabaseDelete,
            DELETE,
            json!({"table":"catalog_page_images","rows":[["2123950","1","frontpage_teaser"]],"preview":{"kind":"delete"}}),
        ),
    ] {
        let user = support::admin_with(&[DatabaseView, DatabaseBrowse, DatabaseQuery, permission]).await?;
        app.post(PATH)
            .acting_as(&user)
            .json(json!({"sql":sql,"page":1}))
            .await
            .assert_ok()
            .assert_json(json!({"error":null,"result":expected}));
    }
    let owner = User::factory().super_admin().create().await?;
    for (sql, expected) in [
        (
            "SELECT caption FROM catalog_pages WHERE id=2123950",
            json!([["Front Page"]]),
        ),
        (
            "SELECT slot,image FROM catalog_page_images WHERE page_id=2123950 AND slot=1",
            json!([["1", "frontpage_teaser"]]),
        ),
        (
            "SELECT slot FROM catalog_page_images WHERE page_id=2123950 AND slot=253",
            json!([]),
        ),
    ] {
        app.post(PATH)
            .acting_as(&owner)
            .json(json!({"sql":sql,"page":1}))
            .await
            .assert_ok()
            .assert_json_path("result.rows", expected);
    }
    Ok(())
}

#[laravel::test(app=with_browser)]
#[ignore = "Requires disposable hotel database with row grants"]
async fn sql_writes_reject_broad_targets_unsafe_values_and_multiple_statements(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    for sql in [
        "UPDATE catalog_pages SET caption='Home'",
        "UPDATE catalog_pages SET caption='Home' WHERE caption='Front Page'",
        "UPDATE catalog_pages SET caption='Home' WHERE id=2123950 OR id=2123951",
        "UPDATE catalog_pages SET caption='Home',caption='Other' WHERE id=2123950",
        "UPDATE catalog_pages SET caption=NOW() WHERE id=2123950",
        "UPDATE catalog_pages SET caption='Home' WHERE id='2123950suffix'",
        "UPDATE catalog_pages SET caption='Home' WHERE id=1",
        "UPDATE catalog_offer_products SET amount=3 WHERE offer_id=5",
        "DELETE FROM users WHERE id=71002",
        "DELETE FROM catalog_page_images WHERE page_id=2123950",
        "DELETE FROM catalog_page_images WHERE page_id=2123950 AND page_id=2123950",
        "DELETE FROM catalog_page_images WHERE page_id=2123950 AND slot>0",
        "DELETE FROM catalog_page_images WHERE page_id=2123950 AND slot=1; SELECT * FROM users",
        "DELETE FROM catalog_page_images WHERE page_id=2123950 AND slot=1 LIMIT 1",
        "INSERT INTO catalog_page_images (page_id,slot,image) VALUES (2123950,253,'one'),(2123950,254,'two')",
        "INSERT INTO catalog_page_images (page_id,slot,image) VALUES (2123950,253)",
        "INSERT INTO catalog_page_images (page_id,slot) VALUES (2123950,253)",
        "INSERT INTO catalog_page_images (page_id,slot,slot) VALUES (2123950,253,254)",
        "INSERT INTO users (username) VALUES ('alice')",
    ] {
        app.post(PATH)
            .acting_as(&owner)
            .json(json!({"sql":sql,"page":1}))
            .await
            .assert_ok()
            .assert_json_path("result", json!(null))
            .assert_json_path_where("error", |message: String| !message.is_empty());
    }
    Ok(())
}

#[laravel::test(app=with_browser)]
#[ignore = "Requires disposable hotel database with row grants"]
async fn unknown_column_suggests_the_primary_key(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    app.post(PATH)
        .acting_as(&owner)
        .json(json!({"sql":"SELECT * FROM catalog_offer_products WHERE id=1","page":1}))
        .await
        .assert_ok()
        .assert_json_path_where("error", |message: String| {
            message.contains("offer_id") && message.contains("position")
        });
    Ok(())
}

#[laravel::test(app = with_browser)]
#[ignore = "Requires a disposable PlusEMU database with column grants"]
async fn player_edits_follow_login_state_and_save_together(app: Application) -> laravel::Result<()> {
    let editor = support::admin_with(&[DatabaseView, DatabaseBrowse, DatabaseQuery, DatabaseEdit]).await?;
    let read = json!({"sql":"SELECT id, username, rank FROM users WHERE id >= 71001 ORDER BY id LIMIT 2","page":1});
    app.post(PATH)
        .acting_as(&editor)
        .json(read.clone())
        .await
        .assert_ok()
        .assert_json_path("result.online_rows", json!([0]))
        .assert_json_path("result.columns.1.editable", true)
        .assert_json_path("result.columns.2.editable", true);
    for (id, name) in [(71001, "active_player"), (71002, "offline_player")] {
        let sql = format!("UPDATE users SET username='changed_player', rank=3 WHERE id={id}");
        let preview = app
            .post(PATH)
            .acting_as(&editor)
            .json(json!({"sql":sql,"page":1}))
            .await;
        let changes = json!([
            {"column":"username","original":name,"value":"changed_player"},
            {"column":"rank","original":"1","value":"3"},
            {"column":"last_change","original":null,"value":"2026-01-03 14:01:02"}
        ]);
        let saved = app
            .put("/database/rows")
            .acting_as(&editor)
            .json(json!({
                "table":"users","keys":json!({"id":id.to_string()}).to_string(),
                "changes":changes.to_string(),"confirmation":"users","current_password":"password"
            }))
            .await;
        preview.assert_ok();
        saved.assert_ok();
        if id == 71001 {
            preview.assert_json_path_where("error", |e: String| e.contains("online"));
            saved.assert_json_path_where("error", |e: String| e.contains("online"));
        } else {
            preview.assert_json_path("result.preview.values.username", "changed_player");
            saved.assert_json_path("error", json!(null));
        }
    }
    app.post(PATH)
        .acting_as(&editor)
        .json(read)
        .await
        .assert_ok()
        .assert_json_path(
            "result.rows",
            json!([["71001", "active_player", "1"], ["71002", "changed_player", "3"]]),
        );
    Ok(())
}

#[laravel::test(app = with_browser)]
#[ignore = "Requires disposable hotel database with row grants"]
async fn readers_sort_by_any_column_from_the_table_header(app: Application) -> laravel::Result<()> {
    let reader = support::admin_with(&[DatabaseView, DatabaseBrowse]).await?;
    let pool = sqlx::MySqlPool::connect(&std::env::var("TEST_HOTEL_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let browse = |body: serde_json::Value| app.post(PATH).acting_as(&reader).json(body);
    let ids = |response: serde_json::Value| -> Vec<String> {
        response["result"]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row[0].as_str().unwrap().to_owned())
            .collect()
    };
    let table = "SELECT * FROM catalog_club_offers";
    for (descending, expected) in [
        (
            false,
            "SELECT CAST(id AS CHAR) FROM catalog_club_offers ORDER BY days ASC, id",
        ),
        (
            true,
            "SELECT CAST(id AS CHAR) FROM catalog_club_offers ORDER BY days DESC, id",
        ),
    ] {
        let expected: Vec<String> = sqlx::query_scalar(expected).fetch_all(&pool).await.unwrap();
        let sorted = browse(json!({"sql":table,"page":1,"sort":"days","descending":descending})).await;
        sorted
            .assert_ok()
            .assert_json_path("result.order", json!({"column":"days","descending":descending}));
        assert_eq!(ids(sorted.json()), expected);
    }
    browse(json!({"sql":table,"page":1}))
        .await
        .assert_ok()
        .assert_json_path("result.order", json!({"column":"id","descending":false}));
    browse(json!({"sql":table,"page":1,"sort":"missing"}))
        .await
        .assert_ok()
        .assert_json_path_where("error", |message: String| !message.is_empty());
    let owner = User::factory().super_admin().create().await?;
    app.post(PATH)
        .acting_as(&owner)
        .json(json!({"sql":"SELECT id FROM catalog_club_offers ORDER BY id DESC","page":1}))
        .await
        .assert_ok()
        .assert_json_path("result.order", json!({"column":"id","descending":true}));
    Ok(())
}
