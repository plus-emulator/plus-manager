mod support;

use app::models::User;
use app::support::permissions::Permission;
use laravel::testing::prelude::*;

#[laravel::test]
async fn database_maintenance_cannot_read_or_change_rows(app: Application) -> laravel::Result<()> {
    let admin = support::admin_with(&[Permission::DatabaseView, Permission::DatabaseManage]).await?;
    for path in ["/database/queries", "/database/edits"] {
        app.post(path).await.assert_redirect_to("/login");
        app.post(path).acting_as(&admin).await.assert_forbidden();
    }
    Ok(())
}

#[laravel::test]
async fn database_edit_requires_the_current_password(app: Application) -> laravel::Result<()> {
    let admin = User::factory().super_admin().create().await?;
    app.post("/database/edits")
        .acting_as(&admin)
        .json(edit("Front Page", "Home", "wrong"))
        .await
        .assert_invalid(&["current_password"]);
    Ok(())
}

fn edit(original: &str, value: &str, password: &str) -> serde_json::Value {
    json!({"table":"catalog_pages","column":"caption","keys":r#"{"id":"2123950"}"#,"original":original,"value":value,"confirmation":"catalog_pages.caption","current_password":password})
}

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
#[ignore = "Requires a disposable PlusEMU database with the stock schema"]
async fn database_queries_read_every_column_and_reject_unsafe_sql(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let path = "/database/queries";
    app.post(path).acting_as(&owner).json(json!({"sql":"SELECT id, caption FROM catalog_pages WHERE id = 2123950 AND caption LIKE 'Front%' ORDER BY id DESC LIMIT 1","page":1})).await.assert_ok()
        .assert_json(json!({"result":{"table":"catalog_pages","columns":[{"name":"id","primary":true,"editable":true},{"name":"caption","editable":true}],"rows":[["2123950","Front Page"]]},"error":null}));
    for sql in [
        "SELECT password, mail FROM users LIMIT 1",
        "SELECT id FROM users WHERE mail LIKE '%' ORDER BY auth_ticket_expires_at",
        "SELECT * FROM messenger_requests",
        "SELECT * FROM user_ignores",
    ] {
        app.post(path)
            .acting_as(&owner)
            .json(json!({"sql":sql,"page":1}))
            .await
            .assert_ok()
            .assert_json_path("error", json!(null));
    }
    app.get("/database")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .each("database.tables", |table| table.equals("browsable", true).etc());
    app.post(path)
        .acting_as(&owner)
        .json(json!({"sql":"SELECT id FROM furniture LIMIT 2","page":2}))
        .await
        .assert_ok()
        .assert_json_count_at("result.rows", 2)
        .assert_json_path("result.more", true);
    for sql in [
        "UPDATE rooms SET caption = 'gone'",
        "DELETE FROM users",
        "DROP TABLE users",
        "TRUNCATE TABLE items",
        "SELECT * FROM rooms; SELECT * FROM items",
        "SELECT * FROM rooms /*!50000 FOR UPDATE */",
        "SELECT * FROM rooms FOR UPDATE",
        "SELECT * FROM users INTO OUTFILE 'file'",
        "SELECT sleep(10) FROM users",
        "SELECT * FROM mysql.user",
        "SELECT * FROM users UNION SELECT * FROM rooms",
        "SELECT * FROM rooms LIMIT 10000",
        "SELECT * FROM rooms WHERE id = 1 OR id = 2",
        "SELECT * FROM rooms WHERE id IN (SELECT id FROM users)",
        "SELECT id FROM users WHERE username = 'a' --",
    ] {
        app.post(path)
            .acting_as(&owner)
            .json(json!({"sql":sql,"page":1}))
            .await
            .assert_ok()
            .assert_json_path("result", json!(null))
            .assert_json_path_where("error", |message: String| !message.is_empty());
    }
    Ok(())
}

#[laravel::test(app = with_browser)]
#[ignore = "Requires a disposable PlusEMU database with the stock schema"]
async fn database_edits_require_exact_keys_confirmation_and_unchanged_value(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let path = "/database/edits";
    let pool = sqlx::MySqlPool::connect(&std::env::var("TEST_HOTEL_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let before = "Front Page";
    let after = "Owner's page";
    for (field, input) in [
        ("keys", "{}"),
        ("keys", r#"{"id":"2123950 OR 1=1"}"#),
        ("keys", r#"{"id":"2123950","other":"1"}"#),
        ("column", "id"),
        ("confirmation", "other"),
        ("original", "front page"),
        ("value", "   "),
    ] {
        let mut payload = edit(before, after, "password");
        payload[field] = json!(input);
        app.post(path)
            .acting_as(&owner)
            .json(payload)
            .await
            .assert_ok()
            .assert_json_path_where("error", |message: String| !message.is_empty());
    }
    for (from, to) in [(before, after), (after, before)] {
        app.post(path)
            .acting_as(&owner)
            .json(edit(from, to, "password"))
            .await
            .assert_ok()
            .assert_json_path("error", json!(null));
        let actual: String = sqlx::query_scalar("SELECT caption FROM catalog_pages WHERE id=2123950")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(actual, to);
        app.post(path)
            .acting_as(&owner)
            .json(edit(from, "Stale", "password"))
            .await
            .assert_ok()
            .assert_json_path_where("error", |message: String| !message.is_empty());
    }
    app.assert_database_has("audit_logs", json!({"action":"database.edit"}))
        .await;
    Ok(())
}

#[laravel::test(app = with_browser)]
#[ignore = "Requires a disposable PlusEMU database with column grants"]
async fn database_editors_change_one_catalogue_product_by_both_keys(app: Application) -> laravel::Result<()> {
    let editor = support::admin_with(&[
        Permission::DatabaseView,
        Permission::DatabaseBrowse,
        Permission::DatabaseEdit,
    ])
    .await?;
    app.post("/database/queries")
        .acting_as(&editor)
        .json(json!({"sql":"SELECT * FROM catalog_offer_products","page":1}))
        .await
        .assert_ok()
        .assert_json_path("result.columns.9.editable", true)
        .assert_json_path("result.columns.3.editable", true)
        .assert_json_path("result.columns.0.editable", true);
    let pool = sqlx::MySqlPool::connect(&std::env::var("TEST_HOTEL_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let payload = json!({"table":"catalog_offer_products","column":"amount","keys":r#"{"offer_id":"5","position":"0"}"#,"original":"1","value":"3","confirmation":"catalog_offer_products.amount","current_password":"password"});
    for (field, invalid) in [
        ("keys", r#"{"offer_id":"5"}"#),
        ("value", "3.0"),
        ("value", "3 OR 1"),
        ("value", "0"),
        ("value", "1001"),
        ("value", "-1"),
        ("original", "01"),
    ] {
        let mut bad = payload.clone();
        bad[field] = json!(invalid);
        app.post("/database/edits")
            .acting_as(&editor)
            .json(bad)
            .await
            .assert_ok()
            .assert_json_path_where("error", |message: String| !message.is_empty());
    }
    for (before, after) in [("1", "3"), ("3", "1")] {
        let mut good = payload.clone();
        good["original"] = json!(before);
        good["value"] = json!(after);
        app.post("/database/edits")
            .acting_as(&editor)
            .json(good)
            .await
            .assert_ok()
            .assert_json_path("error", json!(null));
        let values = sqlx::query_scalar::<_, u32>(
            "SELECT amount FROM catalog_offer_products WHERE offer_id IN (5,6) AND position=0 ORDER BY offer_id",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(values, vec![after.parse::<u32>().unwrap(), 1]);
    }
    Ok(())
}

fn read_only(columns: &serde_json::Value) -> Vec<&str> {
    columns
        .as_array()
        .unwrap()
        .iter()
        .filter(|column| column["editable"] == false)
        .map(|column| column["name"].as_str().unwrap())
        .collect()
}

#[laravel::test(app = with_browser)]
#[ignore = "Requires a disposable PlusEMU database with the stock schema"]
async fn every_column_is_listed_and_only_generated_values_are_read_only(app: Application) -> laravel::Result<()> {
    let editor = support::admin_with(&[
        Permission::DatabaseView,
        Permission::DatabaseBrowse,
        Permission::DatabaseEdit,
    ])
    .await?;
    let browse = |table: &str| {
        app.post("/database/queries")
            .acting_as(&editor)
            .json(json!({"sql":format!("SELECT * FROM {table}"),"page":1}))
    };
    let users = browse("users").await.assert_ok().json();
    let columns = &users["result"]["columns"];
    assert_eq!(columns.as_array().unwrap().len(), 21);
    assert_eq!(read_only(columns), Vec::<&str>::new());
    for (index, name) in [(0, "id"), (2, "password"), (3, "mail"), (4, "auth_ticket_expires_at")] {
        assert_eq!(columns[index]["name"], name);
    }
    assert!(
        columns
            .as_array()
            .unwrap()
            .iter()
            .all(|column| !matches!(column["name"].as_str(), Some("auth_ticket" | "auth_ticket_session")))
    );
    for sql in [
        "SELECT auth_ticket FROM users",
        "SELECT id FROM users WHERE auth_ticket_session IS NOT NULL",
        "SELECT id FROM users ORDER BY auth_ticket",
    ] {
        app.post("/database/queries")
            .acting_as(&editor)
            .json(json!({"sql":sql,"page":1}))
            .await
            .assert_forbidden();
    }
    app.put("/database/rows")
        .acting_as(&editor)
        .json(json!({
            "table":"users","keys":r#"{"id":"71002"}"#,
            "changes":json!([{"column":"auth_ticket","original":null,"value":"known"}]).to_string(),
            "confirmation":"users","current_password":"password"
        }))
        .await
        .assert_ok()
        .assert_json_path_where("error", |message: String| message.contains("readable column"));
    let furniture = browse("furniture").await.assert_ok().json();
    let computed = ["furnidata_sprite_id", "furnidata_classname"];
    assert_eq!(read_only(&furniture["result"]["columns"]), computed);
    let generated = furniture["result"]["columns"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|column| column["generated"] == true)
        .map(|column| column["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(generated, computed);
    let roles = browse("roles").await.assert_ok().json();
    assert_eq!(read_only(&roles["result"]["columns"]), Vec::<&str>::new());
    browse("plugin_once_keys")
        .await
        .assert_ok()
        .assert_json_path("result.columns.1.name", "key_hash")
        .assert_json_path("result.columns.1.schema.kind", "binary")
        .assert_json_path("result.columns.1.editable", true);
    Ok(())
}

#[laravel::test(app = with_browser)]
#[ignore = "Requires a disposable PlusEMU database with the stock schema"]
async fn row_saves_accept_any_text_null_and_new_keys(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let pool = sqlx::MySqlPool::connect(&std::env::var("TEST_HOTEL_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let save = |table: &str, keys: serde_json::Value, changes: serde_json::Value| {
        app.put("/database/rows").acting_as(&owner).json(json!({
            "table":table,"keys":keys.to_string(),"changes":changes.to_string(),
            "confirmation":table,"current_password":"password"
        }))
    };
    let read = || {
        sqlx::query_as::<_, (Option<String>, Option<String>, Option<String>, Option<String>)>(
            "SELECT mail, motto, password, ip_last FROM users WHERE id=71002",
        )
        .fetch_one(&pool)
    };
    let before = read().await.unwrap();
    let text = "<b>Owner</b>\n second line ";
    let after = (
        Some(text.to_owned()),
        Some(String::new()),
        Some("$2y$10$hash".to_owned()),
        None,
    );
    for (from, to) in [(&before, &after), (&after, &before)] {
        save(
            "users",
            json!({"id":"71002"}),
            json!([
                {"column":"mail","original":from.0,"value":to.0},
                {"column":"motto","original":from.1,"value":to.1},
                {"column":"password","original":from.2,"value":to.2},
                {"column":"ip_last","original":from.3,"value":to.3}
            ]),
        )
        .await
        .assert_ok()
        .assert_json_path("error", json!(null));
        assert_eq!(&read().await.unwrap(), to);
    }
    let offers = || sqlx::query_scalar::<_, i64>("SELECT id FROM catalog_club_offers ORDER BY id").fetch_all(&pool);
    let stock = offers().await.unwrap();
    let first = stock[0].to_string();
    for (from, to) in [(first.as_str(), "71050"), ("71050", first.as_str())] {
        save(
            "catalog_club_offers",
            json!({"id":from}),
            json!([{"column":"id","original":from,"value":to}]),
        )
        .await
        .assert_ok()
        .assert_json_path("error", json!(null));
        assert_eq!(offers().await.unwrap().contains(&71050), to == "71050");
    }
    assert_eq!(offers().await.unwrap(), stock);
    save(
        "catalog_club_offers",
        json!({"id":first}),
        json!([{"column":"id","original":first,"value":stock[1].to_string()}]),
    )
    .await
    .assert_ok()
    .assert_json_path_where("error", |message: String| message.contains("Duplicate"));
    Ok(())
}

#[laravel::test(app = with_browser)]
#[ignore = "Requires the disposable browser schema with live player fixtures"]
async fn database_edits_respect_player_and_room_activity(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    for (table, column, keys, original, value, allowed) in [
        (
            "user_currencies",
            "amount",
            json!({"user_id":"71001","type":"5"}),
            "25",
            "30",
            false,
        ),
        (
            "user_currencies",
            "amount",
            json!({"user_id":"71002","type":"5"}),
            "25",
            "-10",
            false,
        ),
        ("items", "x", json!({"id":"71004"}), "3", "5", false),
        ("bots", "motto", json!({"id":"71005"}), "Hello", "Bye", false),
        (
            "user_currencies",
            "amount",
            json!({"user_id":"71002","type":"5"}),
            "25",
            "31",
            true,
        ),
        (
            "user_currencies",
            "amount",
            json!({"user_id":"71002","type":"5"}),
            "31",
            "25",
            true,
        ),
    ] {
        let response = app
            .post("/database/edits")
            .acting_as(&owner)
            .json(json!({
                "table":table,"column":column,"keys":keys.to_string(),"original":original,"value":value,
                "confirmation":format!("{table}.{column}"),"current_password":"password"
            }))
            .await;
        response.assert_ok();
        if allowed {
            response.assert_json_path("error", json!(null));
        } else {
            response.assert_json_path_where("error", |message: String| !message.is_empty());
        }
    }
    app.assert_database_has(
        "audit_logs",
        json!({"action":"database.edit","target":"user_currencies.amount (user_id=71002, type=5) 25 -> 31"}),
    )
    .await;
    Ok(())
}

#[laravel::test(app = with_browser)]
#[ignore = "Requires the disposable browser schema with live player fixtures"]
async fn related_rows_follow_player_and_room_activity(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let wallet = "0x0000000000000000000000000000000000071007";
    for (table, keys, change, allowed) in [
        (
            "user_collectibles",
            json!({"id":"71009"}),
            json!({"column":"source","original":"shop","value":"staff"}),
            true,
        ),
        (
            "wired_chests",
            json!({"item_id":"71004"}),
            json!({"column":"coins","original":"5","value":"6"}),
            false,
        ),
        (
            "room_bans",
            json!({"user_id":"71002","room_id":"71003"}),
            json!({"column":"expire","original":null,"value":"2027-01-01 00:00:00.000000"}),
            false,
        ),
        (
            "user_badges",
            json!({"id":"71010"}),
            json!({"column":"user_id","original":"71002","value":"71001"}),
            false,
        ),
        (
            "user_badges",
            json!({"id":"71010"}),
            json!({"column":"badge_slot","original":"0","value":"1"}),
            true,
        ),
        (
            "items",
            json!({"id":"71012"}),
            json!({"column":"room_id","original":"0","value":"71003"}),
            false,
        ),
        (
            "items",
            json!({"id":"71012"}),
            json!({"column":"room_id","original":"0","value":"71011"}),
            true,
        ),
        (
            "collectible_wallets",
            json!({"address":wallet}),
            json!({"column":"mint_tokens","original":"0","value":"3"}),
            true,
        ),
        (
            "user_achievements",
            json!({"userid":"71002","group":"ACH_PanelMove"}),
            json!({"column":"userid","original":"71002","value":"71001"}),
            false,
        ),
        (
            "room_items_moodlight",
            json!({"id":"71016"}),
            json!({"column":"item_id","original":"71012","value":"71004"}),
            false,
        ),
        (
            "room_items_moodlight",
            json!({"id":"71016"}),
            json!({"column":"item_id","original":"71012","value":"71015"}),
            true,
        ),
    ] {
        let response = app
            .put("/database/rows")
            .acting_as(&owner)
            .json(json!({
                "table":table,"keys":keys.to_string(),"changes":json!([change]).to_string(),
                "confirmation":table,"current_password":"password"
            }))
            .await;
        response.assert_ok();
        if allowed {
            response.assert_json_path("error", json!(null));
        } else {
            response.assert_json_path_where("error", |message: String| message.contains("online players"));
        }
    }
    app.assert_database_has(
        "audit_logs",
        json!({"action":"database.edit","target":"collectible_wallets.mint_tokens (address=0x00000000000000…) 0 -> 3"}),
    )
    .await;
    Ok(())
}

#[laravel::test(app = with_browser)]
#[ignore = "Requires the disposable browser schema with live player fixtures"]
async fn key_edits_that_cascade_warn_guard_and_audit_linked_rows(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    app.post("/database/queries")
        .acting_as(&owner)
        .json(json!({"sql":"SELECT * FROM catalog_offers WHERE id = 71020","page":1}))
        .await
        .assert_ok()
        .assert_json_path_where("result.columns.0.cascades", |links: Vec<String>| {
            links.contains(&"catalog_offer_products.offer_id".to_owned())
        })
        .assert_json_path("result.columns.1.cascades", json!([]));
    let save = |table: &str, keys: serde_json::Value, column: &str, original: &str, value: &str| {
        app.put("/database/rows").acting_as(&owner).json(json!({
            "table":table,"keys":keys.to_string(),
            "changes":json!([{"column":column,"original":original,"value":value}]).to_string(),
            "confirmation":table,"current_password":"password"
        }))
    };
    save("catalog_offers", json!({"id":"71020"}), "id", "71020", "71021")
        .await
        .assert_ok()
        .assert_json_path("error", json!(null));
    app.assert_database_has(
        "audit_logs",
        json!({"action":"database.edit","target":"catalog_offers.id (id=71020) 71020 -> 71021, also changes catalog_offer_products.offer_id (1 row)"}),
    )
    .await;
    save("panel_cascade_owners", json!({"code":"busy"}), "code", "busy", "moved")
        .await
        .assert_ok()
        .assert_json_path_where("error", |message: String| message.contains("online players"));
    save("panel_cascade_owners", json!({"code":"quiet"}), "code", "quiet", "calm")
        .await
        .assert_ok()
        .assert_json_path("error", json!(null));
    app.assert_database_has(
        "audit_logs",
        json!({"action":"database.edit","target":"panel_cascade_owners.code (code=quiet), also changes panel_cascade_items.code (2 rows)"}),
    )
    .await;
    Ok(())
}

fn product_edit(changes: serde_json::Value) -> serde_json::Value {
    json!({
        "table":"catalog_offer_products","keys":r#"{"offer_id":"5","position":"0"}"#,
        "changes":changes.to_string(),"confirmation":"catalog_offer_products","current_password":"password"
    })
}

#[laravel::test]
async fn saving_a_row_requires_edit_access_and_a_password(app: Application) -> laravel::Result<()> {
    let path = "/database/rows";
    app.put(path).await.assert_redirect_to("/login");
    let reader = support::admin_with(&[
        Permission::DatabaseView,
        Permission::DatabaseBrowse,
        Permission::DatabaseCreate,
        Permission::DatabaseDelete,
    ])
    .await?;
    app.put(path).acting_as(&reader).await.assert_forbidden();
    let owner = User::factory().super_admin().create().await?;
    let mut body = product_edit(json!([{"column":"amount","original":"1","value":"3"}]));
    body["current_password"] = json!("wrong");
    app.put(path)
        .acting_as(&owner)
        .json(body)
        .await
        .assert_invalid(&["current_password"]);
    Ok(())
}

#[laravel::test(app = with_browser)]
#[ignore = "Requires a disposable PlusEMU database with column grants"]
async fn saving_a_row_is_atomic_and_checks_every_field(app: Application) -> laravel::Result<()> {
    let editor = support::admin_with(&[
        Permission::DatabaseView,
        Permission::DatabaseBrowse,
        Permission::DatabaseEdit,
    ])
    .await?;
    let pool = sqlx::MySqlPool::connect(&std::env::var("TEST_HOTEL_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let path = "/database/rows";
    let amount = json!({"column":"amount","original":"1","value":"4"});
    let furniture = json!({"column":"furniture_id","original":"1","value":"2"});
    let read = || {
        sqlx::query_as::<_,(u32,u32)>("SELECT amount, furniture_id FROM catalog_offer_products WHERE offer_id IN (5,6) AND position=0 ORDER BY offer_id").fetch_all(&pool)
    };
    for changes in [
        json!([]),
        json!([amount, amount]),
        json!([amount,{"column":"position","original":"0","value":"1"}]),
        json!([amount,{"column":"furniture_id","original":"9","value":"2"}]),
        json!([furniture,{"column":"amount","original":"1","value":"1001"}]),
        json!([amount,{"column":"furniture_id","original":"1","value":" 2"}]),
        json!([amount,{"column":"product_type","original":"furni","value":"badge"}]),
    ] {
        app.put(path)
            .acting_as(&editor)
            .json(product_edit(changes))
            .await
            .assert_ok()
            .assert_json_path_where("error", |message: String| !message.is_empty());
        assert_eq!(read().await.unwrap(), vec![(1, 1), (1, 2)]);
    }
    let body = product_edit(json!([amount, furniture]));
    for (field, invalid) in [("keys", r#"{"offer_id":"5"}"#), ("confirmation", "users")] {
        let mut bad = body.clone();
        bad[field] = json!(invalid);
        app.put(path)
            .acting_as(&editor)
            .json(bad)
            .await
            .assert_ok()
            .assert_json_path_where("error", |message: String| !message.is_empty());
    }
    app.put(path)
        .acting_as(&editor)
        .json(body)
        .await
        .assert_ok()
        .assert_json_path("error", json!(null));
    assert_eq!(read().await.unwrap(), vec![(4, 2), (1, 2)]);
    app.assert_database_has("audit_logs", json!({"action":"database.edit","user_id":editor.id}))
        .await;
    let revert = product_edit(
        json!([{"column":"furniture_id","original":"2","value":"1"},{"column":"amount","original":"4","value":"1"}]),
    );
    app.put(path)
        .acting_as(&editor)
        .json(revert)
        .await
        .assert_ok()
        .assert_json_path("error", json!(null));
    assert_eq!(read().await.unwrap(), vec![(1, 1), (1, 2)]);
    Ok(())
}

#[laravel::test(app = with_browser)]
#[ignore = "Requires a disposable PlusEMU database with column grants"]
async fn row_editor_distinguishes_integer_fields_from_text(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    app.post("/database/queries")
        .acting_as(&owner)
        .json(json!({"sql":"SELECT id, caption, icon FROM catalog_pages LIMIT 1","page":1}))
        .await
        .assert_ok()
        .assert_json_path("result.columns.1.integer", false)
        .assert_json_path("result.columns.2.integer", true);
    Ok(())
}

#[laravel::test(app = with_browser)]
#[ignore = "Requires a disposable PlusEMU database with column grants"]
async fn schema_matches_live_columns_and_preserves_hotel_limits(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let query = |sql: &str| {
        app.post("/database/queries")
            .acting_as(&owner)
            .json(json!({"sql":sql,"page":1}))
    };
    query("SELECT id, caption, catalog_mode, icon FROM catalog_pages LIMIT 1")
        .await
        .assert_ok()
        .assert_json_path("result.columns.1.schema.sql_type", "varchar(128)")
        .assert_json_path("result.columns.1.schema.limit", 128)
        .assert_json_path("result.columns.1.schema.allow_null", false)
        .assert_json_path("result.columns.2.schema.options", json!(["NORMAL", "BUILDERS_CLUB"]))
        .assert_json_path("result.columns.3.schema.max", "2147483647");
    query("SELECT id, category, stack_height FROM furniture LIMIT 1")
        .await
        .assert_ok()
        .assert_json_path("result.columns.0.schema.max", "4294967295")
        .assert_json_path("result.columns.1.schema.allow_null", true)
        .assert_json_path("result.columns.1.schema.max_chars", 64)
        .assert_json_path("result.columns.2.schema.kind", "decimal");
    query("SELECT * FROM items_youtube LIMIT 1")
        .await
        .assert_ok()
        .assert_json_path("result.create_fields.0.schema.kind", "video")
        .assert_json_path("result.create_fields.1.schema.limit", 50)
        .assert_json_path("result.create_fields.3.schema.kind", "flag");
    query("SELECT amount, furniture_id FROM catalog_offer_products LIMIT 1")
        .await
        .assert_ok()
        .assert_json_path("result.columns.0.schema.min", "1")
        .assert_json_path("result.columns.0.schema.max", "1000")
        .assert_json_path("result.columns.1.schema.allow_null", false);
    Ok(())
}

#[laravel::test(app = with_browser)]
#[ignore = "Requires a disposable PlusEMU database with column grants"]
async fn schema_null_is_explicit_and_checks_the_previous_value(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let pool = sqlx::MySqlPool::connect(&std::env::var("TEST_HOTEL_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let read = || sqlx::query_scalar::<_, Option<String>>("SELECT category FROM furniture WHERE id=1").fetch_one(&pool);
    let original = read().await.unwrap().unwrap();
    let save = |change: serde_json::Value| {
        app.put("/database/rows").acting_as(&owner).json(json!({
        "table":"furniture","keys":r#"{"id":"1"}"#,"current_password":"password","confirmation":"furniture","changes":json!([change]).to_string()
    }))
    };
    for change in [
        json!({"column":"category","original":original}),
        json!({"column":"category","original":original,"value":"a".repeat(65)}),
        json!({"column":"stack_height","original":"0","value":null}),
    ] {
        save(change)
            .await
            .assert_ok()
            .assert_json_path_where("error", |message: String| !message.is_empty());
    }
    assert_eq!(read().await.unwrap().as_ref(), Some(&original));
    save(json!({"column":"category","original":original,"value":null}))
        .await
        .assert_ok()
        .assert_json_path("error", json!(null));
    assert_eq!(read().await.unwrap(), None);
    for change in [
        json!({"column":"category","value":"oops"}),
        json!({"column":"category","original":original,"value":"oops"}),
        json!({"column":"category","original":"","value":"oops"}),
    ] {
        save(change)
            .await
            .assert_ok()
            .assert_json_path_where("error", |message: String| !message.is_empty());
    }
    assert_eq!(read().await.unwrap(), None);
    save(json!({"column":"category","original":null,"value":original}))
        .await
        .assert_ok()
        .assert_json_path("error", json!(null));
    assert_eq!(read().await.unwrap(), Some(original));
    Ok(())
}

#[laravel::test(app = with_browser)]
#[ignore = "Requires a disposable PlusEMU database with column grants"]
async fn schema_flags_follow_the_catalogue_and_furniture_editors(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    for (table, fields) in [
        ("catalog_pages", "visible, enabled"),
        ("catalog_offers", "enabled"),
        ("furniture", "allow_trade, allow_gift, tradeable"),
    ] {
        let response = app
            .post("/database/queries")
            .acting_as(&owner)
            .json(json!({"sql":format!("SELECT id, {fields} FROM {table} LIMIT 1"),"page":1}))
            .await
            .assert_ok()
            .json();
        let columns = response["result"]["columns"].as_array().unwrap();
        assert_eq!(columns[0]["schema"]["kind"], "integer");
        for column in &columns[1..] {
            assert_eq!(column["schema"]["kind"], "flag", "{table}.{}", column["name"]);
            assert_eq!(column["schema"]["min"], "0");
            assert_eq!(column["schema"]["max"], "1");
        }
    }
    Ok(())
}

#[laravel::test(app = with_browser)]
#[ignore = "Requires the disposable browser schema and sample offers"]
async fn product_row_edits_switch_targets_and_move_by_original_keys(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let read = || {
        app.post("/database/queries")
            .acting_as(&owner)
            .json(json!({"sql":"SELECT * FROM catalog_offer_products WHERE offer_id=71005 ORDER BY position","page":1}))
    };
    read()
        .await
        .assert_ok()
        .assert_json_count_at("result.columns", 11)
        .assert_json_path("result.columns.0.editable", true)
        .assert_json_path("result.columns.1.editable", true)
        .assert_json_path("result.columns.2.editable", true)
        .assert_json_path("result.columns.3.schema.allow_null", true)
        .assert_json_path("result.columns.4.schema.allow_null", true)
        .assert_json_path("result.columns.10.name", "extra_param")
        .assert_json_path("result.columns.10.editable", true);
    let save = |offer: &str, position: &str, changes: serde_json::Value| {
        let mut body = product_edit(changes);
        body["keys"] = json!(json!({"offer_id":offer,"position":position}).to_string());
        app.put("/database/rows").acting_as(&owner).json(body)
    };
    let effect = json!({"column":"product_type","original":"furni","value":"effect"});
    let clear = json!({"column":"furniture_id","original":"2","value":null});
    let target = json!({"column":"effect_id","original":null,"value":"19"});
    let move_to = json!({"column":"offer_id","original":"71005","value":"71006"});
    let position = json!({"column":"position","original":"1","value":"2"});
    for changes in [
        json!([effect, target]),
        json!([effect, clear]),
        json!([effect, clear, target]),
        json!([{"column":"furniture_id","original":"2","value":"4294967295"}]),
        json!([{"column":"position","original":"1","value":"0"}]),
        json!([{"column":"offer_id","original":"71005","value":"5"}]),
        json!([{"column":"offer_id","original":"71005","value":"1234567890"}]),
    ] {
        save("71005", "1", changes)
            .await
            .assert_ok()
            .assert_json_path_where("error", |e: String| !e.is_empty());
    }
    read().await.assert_json_path("result.rows.1.3", "2");
    save(
        "71005",
        "1",
        json!([move_to, position, {"column":"extra_param","original":"","value":"20"}]),
    )
    .await
    .assert_ok()
    .assert_json_path("error", json!(null));
    read().await.assert_json_count_at("result.rows", 1);
    save(
        "71005",
        "0",
        json!([move_to, {"column":"position","original":"0","value":"1"}]),
    )
    .await
    .assert_json_path_where("error", |e: String| !e.is_empty());
    save(
        "71006",
        "2",
        json!([
            {"column":"offer_id","original":"71006","value":"71005"},
            {"column":"position","original":"2","value":"1"},
            {"column":"extra_param","original":"20","value":""}
        ]),
    )
    .await
    .assert_json_path("error", json!(null));
    read().await.assert_json_path("result.rows.1.10", "");
    save(
        "71006",
        "0",
        json!([effect, {"column":"furniture_id","original":"3","value":null}, target]),
    )
    .await
    .assert_json_path("error", json!(null));
    save(
        "71006",
        "0",
        json!([
            {"column":"product_type","original":"effect","value":"pet"},
            {"column":"effect_id","original":"19","value":null},
            {"column":"pet_type","original":null,"value":"0"}
        ]),
    )
    .await
    .assert_json_path("error", json!(null));
    save(
        "71006",
        "0",
        json!([
            {"column":"product_type","original":"pet","value":"furni"},
            {"column":"pet_type","original":"0","value":null},
            {"column":"furniture_id","original":null,"value":"3"}
        ]),
    )
    .await
    .assert_json_path("error", json!(null));
    Ok(())
}
