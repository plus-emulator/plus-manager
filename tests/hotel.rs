mod support;

use app::config::hotel::ContentConfig;
use app::models::User;
use app::services::habbo_assets::{HabboAssets, validate_hab};
use flate2::{Compression, write::ZlibEncoder};
use laravel::testing::prelude::*;
use std::io::Write;

#[laravel::test]
async fn hotel_sections_require_permissions_and_handle_missing_setup(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let visitor = support::admin_with(&[]).await?;
    for (path, component) in [
        ("/hotel", "Hotel/Index"),
        ("/database", "Database/Index"),
        ("/furniture", "Furniture/Index"),
        ("/catalogue", "Catalogue/Index"),
    ] {
        app.get(path).await.assert_redirect_to("/login");
        app.get(path).acting_as(&visitor).await.assert_forbidden();
        app.get(path)
            .acting_as(&owner)
            .await
            .assert_ok()
            .assert_inertia()
            .component(component)
            .satisfies("problem", |message: String| !message.is_empty());
    }
    Ok(())
}

#[laravel::test]
async fn writes_require_separate_permissions(app: Application) -> laravel::Result<()> {
    let visitor = support::admin_with(&[]).await?;
    for path in [
        "/database/checks",
        "/furniture",
        "/furniture/imports",
        "/catalogue/pages",
        "/catalogue/offers",
    ] {
        app.post(path).acting_as(&visitor).await.assert_forbidden();
    }
    for path in ["/hotel", "/furniture/1", "/catalogue/pages/1", "/catalogue/offers/1"] {
        app.put(path).acting_as(&visitor).await.assert_forbidden();
    }
    Ok(())
}

#[laravel::test]
async fn unsafe_changes_fail_before_contacting_the_hotel(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    app.post("/database/checks")
        .acting_as(&owner)
        .form([("table", "admins"), ("operation", "analyze")])
        .await
        .assert_invalid(&["table"]);
    app.put("/hotel")
        .acting_as(&owner)
        .form([("key", "other"), ("value", "0"), ("previous", "1")])
        .await
        .assert_invalid(&["key"]);
    app.put("/hotel")
        .acting_as(&owner)
        .form([("key", "camera.enabled"), ("value", "2"), ("previous", "1")])
        .await
        .assert_invalid(&["value"]);
    app.post("/furniture/imports")
        .acting_as(&owner)
        .form([("selection", "../bad")])
        .await
        .assert_invalid(&["selection"]);
    app.post("/catalogue/pages")
        .acting_as(&owner)
        .form([("caption", "")])
        .await
        .assert_invalid(&["caption"]);
    app.put("/catalogue/offers/42")
        .acting_as(&owner)
        .form([("credits", "-1")])
        .await
        .assert_invalid(&["credits"]);
    Ok(())
}

#[tokio::test]
async fn asset_provider_refuses_untrusted_locations_and_converter_paths() {
    let provider = HabboAssets::new(ContentConfig::default());
    for url in [
        "http://cdn.habboassets.com/a.nitro",
        "https://cdn.habboassets.com.other.invalid/a.nitro",
        "https://example.invalid/a.nitro",
        "file:///tmp/x",
    ] {
        assert!(provider.download(url).await.unwrap_err().contains("URL"));
    }
    assert!(provider.convert("../bad", b"").await.unwrap_err().contains("name"));
}

#[test]
fn bundles_must_have_a_valid_index_and_payload() {
    let index = json!({"format":"hab","version":1,"name":"lamp","entries":[{"name":"lamp.json","compression":"none","storedLength":2,"originalLength":2,"offset":0}]}).to_string();
    let mut deflater = ZlibEncoder::new(Vec::new(), Compression::default());
    deflater.write_all(index.as_bytes()).unwrap();
    let compressed = deflater.finish().unwrap();
    let mut bytes = b"HAB\0\x01\0\x01\0".to_vec();
    for size in [compressed.len(), index.len(), 2] {
        bytes.extend((size as u32).to_le_bytes());
    }
    bytes.extend(compressed);
    bytes.extend(b"{}");
    validate_hab(&bytes).unwrap();
    bytes.pop();
    assert!(validate_hab(&bytes).is_err());
    assert!(validate_hab(b"HAB\0").is_err());
}

fn with_hotel() -> Application {
    let url = std::env::var("TEST_HOTEL_DATABASE_URL").expect("Set TEST_HOTEL_DATABASE_URL");
    app::testing::configure()
        .with_envs([("HOTEL_DATABASE_URL", url.as_str())])
        .create()
}

#[laravel::test(app = with_hotel)]
#[ignore = "Requires a disposable PlusEMU database with the stock schema"]
async fn database_workflow(app: Application) -> laravel::Result<()> {
    let url = std::env::var("TEST_HOTEL_DATABASE_URL").unwrap();
    let pool = sqlx::MySqlPool::connect(&url).await.unwrap();
    let owner = User::factory().super_admin().create().await?;
    for path in ["/hotel", "/database", "/furniture", "/catalogue"] {
        app.get(path)
            .acting_as(&owner)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("problem", serde_json::Value::Null);
    }
    app.post("/database/checks")
        .acting_as(&owner)
        .form([("table", "furniture"), ("operation", "analyze")])
        .await
        .assert_redirect()
        .assert_session_missing("error");
    let original: String = sqlx::query_scalar("SELECT value FROM server_settings WHERE `key`='camera.enabled'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let changed = if original == "0" { "1" } else { "0" };
    for (before, after) in [(original.as_str(), changed), (changed, original.as_str())] {
        app.put("/hotel")
            .acting_as(&owner)
            .form([("key", "camera.enabled"), ("previous", before), ("value", after)])
            .await
            .assert_redirect()
            .assert_session_missing("error");
        let actual: String = sqlx::query_scalar("SELECT value FROM server_settings WHERE `key`='camera.enabled'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(actual, after);
    }
    let caption = format!("Manager test {}", std::process::id());
    app.post("/catalogue/pages")
        .acting_as(&owner)
        .form([("caption", caption.as_str()), ("position", "0"), ("visible", "1")])
        .await
        .assert_redirect()
        .assert_session_missing("error");
    let page: i32 = sqlx::query_scalar("SELECT id FROM catalog_pages WHERE caption=?")
        .bind(&caption)
        .fetch_one(&pool)
        .await
        .unwrap();
    app.post("/catalogue/offers")
        .acting_as(&owner)
        .form([
            ("page_id", page.to_string()),
            ("furniture_id", "1".into()),
            ("credits", "11".into()),
            ("points", "0".into()),
            ("points_type", "0".into()),
            ("amount", "2".into()),
            ("enabled", "1".into()),
        ])
        .await
        .assert_redirect()
        .assert_session_missing("error");
    let (id,credits,amount):(i32,u32,u32)=sqlx::query_as("SELECT o.id,o.cost_credits,p.amount FROM catalog_offers o JOIN catalog_page_offers a ON o.id=a.offer_id JOIN catalog_offer_products p ON o.id=p.offer_id WHERE a.page_id=? AND p.furniture_id=1").bind(page).fetch_one(&pool).await.unwrap();
    assert_eq!((credits, amount), (11, 2));
    app.put(format!("/catalogue/offers/{id}"))
        .acting_as(&owner)
        .form([
            ("credits", "15"),
            ("points", "0"),
            ("points_type", "0"),
            ("enabled", "0"),
        ])
        .await
        .assert_redirect()
        .assert_session_missing("error");
    assert_eq!(
        sqlx::query_scalar::<_, u32>("SELECT cost_credits FROM catalog_offers WHERE id=? AND enabled=0")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap(),
        15
    );
    sqlx::query("DELETE FROM catalog_offers WHERE id=?")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM catalog_pages WHERE id=?")
        .bind(page)
        .execute(&pool)
        .await
        .unwrap();
    Ok(())
}

#[laravel::test(app = with_hotel)]
#[ignore = "Requires a disposable PlusEMU database with the stock schema"]
async fn furniture_edits_refresh_definitions_and_client_data(app: Application) -> laravel::Result<()> {
    use app::services::rcon::Rcon;
    let owner = User::factory().super_admin().create().await?;
    let rcon = app.swap(Rcon::fake());
    let pool = sqlx::MySqlPool::connect(&std::env::var("TEST_HOTEL_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let id = sqlx::query(
        "INSERT INTO furniture (item_name,public_name,name,type) VALUES ('manager_shelf','Shelf','Shelf','s')",
    )
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_id();
    let path = format!("/furniture/{id}");
    let form = [
        ("name", "Wooden shelf"),
        ("description", "Books"),
        ("allow_trade", "1"),
        ("allow_gift", "0"),
    ];
    let response = app.put(&path).acting_as(&owner).form(form).await;
    app.swap(Rcon::fake().unreachable());
    let fallback = app.put(&path).acting_as(&owner).form(form).await;
    sqlx::query("DELETE FROM furniture WHERE id=?")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    response.assert_session_missing("error");
    assert_eq!(
        rcon.sent()
            .into_iter()
            .map(|command| command.command)
            .collect::<Vec<_>>(),
        ["reload_items", "reload_catalog"]
    );
    fallback.assert_session_where("status", |message: String| {
        message.contains("Furniture") && message.contains("Catalog")
    });
    Ok(())
}

#[laravel::test(app = with_hotel)]
#[ignore = "Requires a disposable PlusEMU database with the stock schema"]
async fn empty_setting_can_be_corrected(app: Application) -> laravel::Result<()> {
    let pool = sqlx::MySqlPool::connect(&std::env::var("TEST_HOTEL_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let owner = User::factory().super_admin().create().await?;
    let key = "camera.price.credits";
    let original: String = sqlx::query_scalar("SELECT value FROM server_settings WHERE `key`=?")
        .bind(key)
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE server_settings SET value='' WHERE `key`=?")
        .bind(key)
        .execute(&pool)
        .await
        .unwrap();
    let response = app
        .put("/hotel")
        .acting_as(&owner)
        .form([("key", key), ("value", "3"), ("previous", "")])
        .await;
    let saved: String = sqlx::query_scalar("SELECT value FROM server_settings WHERE `key`=?")
        .bind(key)
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE server_settings SET value=? WHERE `key`=?")
        .bind(original)
        .bind(key)
        .execute(&pool)
        .await
        .unwrap();
    response.assert_session_missing("error");
    assert_eq!(saved, "3");
    Ok(())
}

#[laravel::test(app = with_hotel)]
#[ignore = "Requires a disposable PlusEMU database with the stock schema"]
async fn missing_catalogue_page_has_an_actionable_message(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    app.post("/catalogue/pages")
        .acting_as(&owner)
        .form([
            ("caption", "Test"),
            ("parent_id", "2147483647"),
            ("position", "0"),
            ("visible", "1"),
        ])
        .await
        .assert_session_where("error", |message: String| message.contains("catalogue page"));
    Ok(())
}

#[laravel::test(app = with_hotel)]
#[ignore = "Requires a disposable PlusEMU database with the stock schema"]
async fn importing_a_bundle_publishes_the_file_and_furniture_row(app: Application) -> laravel::Result<()> {
    use laravel::http::client::Attachment;
    let owner = User::factory().super_admin().create().await?;
    let dir = tempfile::tempdir()?;
    let folder = dir.path().join("assets/furniture");
    std::fs::create_dir_all(&folder)?;
    app.swap(HabboAssets::new(ContentConfig {
        hotel_files: Some(dir.path().to_string_lossy().into_owned()),
        ..Default::default()
    }));
    let name = format!("manager_lamp_{}", std::process::id());
    let filename = format!("{name}.hab");
    let payload = json!({"name": name}).to_string();
    let index = json!({
        "format":"hab", "version":1, "name": name,
        "entries":[{"name": format!("{name}.json"), "compression":"none",
            "storedLength":payload.len(), "originalLength":payload.len(), "offset":0}]
    })
    .to_string();
    let mut deflater = ZlibEncoder::new(Vec::new(), Compression::default());
    deflater.write_all(index.as_bytes())?;
    let compressed = deflater.finish()?;
    let mut bytes = b"HAB\0\x01\0\x01\0".to_vec();
    for size in [compressed.len(), index.len(), payload.len()] {
        bytes.extend((size as u32).to_le_bytes());
    }
    bytes.extend(compressed);
    bytes.extend(payload.as_bytes());
    app.post("/furniture")
        .acting_as(&owner)
        .attach("bundle", Attachment::from_data(bytes.clone(), filename.clone()))
        .form([("name", "Test Lamp"), ("wall", "0")])
        .await
        .assert_session_missing("error")
        .assert_session_present("status");
    let pool = sqlx::MySqlPool::connect(&std::env::var("TEST_HOTEL_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let sprite: i32 =
        sqlx::query_scalar("SELECT sprite_id FROM furniture WHERE item_name=? AND has_furnidata=1 AND type='s'")
            .bind(&name)
            .fetch_one(&pool)
            .await
            .unwrap();
    sqlx::query("DELETE FROM furniture WHERE item_name=?")
        .bind(&name)
        .execute(&pool)
        .await
        .unwrap();
    assert!(sprite > 0);
    assert_eq!(std::fs::read(folder.join(filename))?, bytes);
    Ok(())
}
