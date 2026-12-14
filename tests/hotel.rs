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

#[laravel::test]
async fn visual_catalogue_requires_manage_access(app: Application) -> laravel::Result<()> {
    let viewer = support::admin_with(&[app::support::permissions::Permission::CatalogueView]).await?;
    for path in ["page-moves", "moves", "removals", "prices", "bundles"] {
        app.post(format!("/catalogue/{path}"))
            .acting_as(&viewer)
            .await
            .assert_forbidden();
    }
    app.delete("/catalogue/pages/1")
        .acting_as(&viewer)
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test(app = with_hotel)]
#[ignore = "Requires a disposable PlusEMU database with the stock schema"]
async fn visual_catalogue_keeps_tree_and_shared_offers_consistent(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let pool = sqlx::MySqlPool::connect(&std::env::var("TEST_HOTEL_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let mut ids = Vec::new();
    for caption in ["Test branch", "Test sibling", "Test leaf"] {
        ids.push(
            sqlx::query("INSERT INTO catalog_pages (caption,position) VALUES (?,7)")
                .bind(caption)
                .execute(&pool)
                .await
                .unwrap()
                .last_insert_id() as i32,
        );
    }
    let [a, b, c] = ids[..] else { unreachable!() };
    sqlx::query("UPDATE catalog_pages SET parent_id=? WHERE id=?")
        .bind(b)
        .bind(c)
        .execute(&pool)
        .await
        .unwrap();
    let tree = |id: i32| {
        sqlx::query_as::<_, (Option<i32>, i32)>("SELECT parent_id,position FROM catalog_pages WHERE id=?")
            .bind(id)
            .fetch_one(&pool)
    };
    let place = |id: i32, old: Option<i32>, pos: i32, parent: Option<i32>, before: Option<i32>| {
        app.post("/catalogue/page-moves").acting_as(&owner).json(json!({"page_id":id,"previous_parent_id":old,"previous_position":pos,"parent_id":parent,"before_id":before}))
    };
    place(a, None, 7, Some(b), Some(c))
        .await
        .assert_redirect()
        .assert_session_missing("error");
    let (parent, position) = tree(a).await.unwrap();
    assert_eq!(parent, Some(b));
    assert!(position < tree(c).await.unwrap().1);
    place(b, None, tree(b).await.unwrap().1, Some(a), None)
        .await
        .assert_session_where("error", |message: String| !message.is_empty());
    place(a, None, 7, None, None)
        .await
        .assert_session_where("error", |message: String| !message.is_empty());
    assert_eq!(tree(a).await.unwrap().0, Some(b));
    place(a, Some(b), position, None, Some(b))
        .await
        .assert_redirect()
        .assert_session_missing("error");
    assert_eq!(tree(a).await.unwrap().0, None);
    app.delete(format!("/catalogue/pages/{b}"))
        .acting_as(&owner)
        .await
        .assert_session_where("error", |message: String| !message.is_empty());
    let bundle = |items: serde_json::Value| {
        app.post("/catalogue/bundles").acting_as(&owner).json(json!({"page_id":a,"name":"Test package","products":items.to_string(),"credits":8,"points":0,"points_type":0,"enabled":true}))
    };
    let count = || {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM catalog_page_offers WHERE page_id=?")
            .bind(a)
            .fetch_one(&pool)
    };
    bundle(json!([{"furniture_id":1,"amount":1},{"furniture_id":4294967294u32,"amount":1}]))
        .await
        .assert_session_where("error", |message: String| !message.is_empty());
    assert_eq!(count().await.unwrap(), 0);
    bundle(json!([{"furniture_id":1,"amount":3},{"furniture_id":2,"amount":1}]))
        .await
        .assert_redirect()
        .assert_session_missing("error");
    let offer = sqlx::query_scalar::<_, i32>("SELECT offer_id FROM catalog_page_offers WHERE page_id=?")
        .bind(a)
        .fetch_one(&pool)
        .await
        .unwrap();
    let contents = sqlx::query_as::<_, (u32, u32)>(
        "SELECT furniture_id,amount FROM catalog_offer_products WHERE offer_id=? ORDER BY position",
    )
    .bind(offer)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(contents, vec![(1, 3), (2, 1)]);
    app.get(format!("/catalogue?page_id={a}"))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("catalogue.offers.0.products.0.amount", 3);
    let move_to = |list: Vec<i32>, target: i32| {
        app.post("/catalogue/moves")
            .acting_as(&owner)
            .json(json!({"page_id":a,"target_id":target,"offer_ids":json!(list).to_string(),"before_id":null}))
    };
    move_to(vec![offer, i32::MAX], b)
        .await
        .assert_session_where("error", |message: String| !message.is_empty());
    assert_eq!(count().await.unwrap(), 1);
    move_to(vec![offer], b)
        .await
        .assert_redirect()
        .assert_session_missing("error");
    assert_eq!(count().await.unwrap(), 0);
    sqlx::query("INSERT INTO catalog_page_offers (page_id,offer_id,position) VALUES (?,?,0)")
        .bind(c)
        .bind(offer)
        .execute(&pool)
        .await
        .unwrap();
    let price = |list: Vec<i32>| {
        app.post("/catalogue/prices").acting_as(&owner).json(json!({"page_id":b,"offer_ids":json!(list).to_string(),"credits":15,"points":0,"points_type":0,"enabled":false}))
    };
    price(vec![offer, i32::MAX])
        .await
        .assert_session_where("error", |message: String| !message.is_empty());
    let cost = || {
        sqlx::query_scalar::<_, u32>("SELECT cost_credits FROM catalog_offers WHERE id=?")
            .bind(offer)
            .fetch_one(&pool)
    };
    assert_eq!(cost().await.unwrap(), 8);
    price(vec![offer])
        .await
        .assert_redirect()
        .assert_session_missing("error");
    assert_eq!(cost().await.unwrap(), 15);
    app.post("/catalogue/removals")
        .acting_as(&owner)
        .json(json!({"page_id":b,"offer_ids":json!([offer]).to_string()}))
        .await
        .assert_redirect()
        .assert_session_missing("error");
    assert_eq!(
        sqlx::query_scalar::<_, i32>("SELECT page_id FROM catalog_page_offers WHERE offer_id=?")
            .bind(offer)
            .fetch_all(&pool)
            .await
            .unwrap(),
        vec![c]
    );
    app.delete(format!("/catalogue/pages/{a}"))
        .acting_as(&owner)
        .await
        .assert_redirect()
        .assert_session_missing("error");
    assert!(tree(a).await.is_err());
    sqlx::query("DELETE FROM catalog_offers WHERE id=?")
        .bind(offer)
        .execute(&pool)
        .await
        .unwrap();
    for id in [c, b] {
        sqlx::query("DELETE FROM catalog_pages WHERE id=?")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
    }
    Ok(())
}

#[laravel::test(app = with_hotel)]
#[ignore = "Requires a disposable PlusEMU database with the stock schema"]
async fn visual_catalogue_reorders_in_display_order_and_rejects_collisions(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let pool = sqlx::MySqlPool::connect(&std::env::var("TEST_HOTEL_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let new_page = || sqlx::query("INSERT INTO catalog_pages (caption) VALUES ('Test order')").execute(&pool);
    let source = new_page().await.unwrap().last_insert_id() as i32;
    let target = new_page().await.unwrap().last_insert_id() as i32;
    sqlx::query("INSERT INTO catalog_page_offers (page_id,offer_id,position) SELECT ?,id,7 FROM catalog_offers ORDER BY id LIMIT 41")
        .bind(source)
        .execute(&pool)
        .await
        .unwrap();
    let order = |page: i32| {
        sqlx::query_scalar::<_, i32>(
            "SELECT offer_id FROM catalog_page_offers WHERE page_id=? ORDER BY position,offer_id",
        )
        .bind(page)
        .fetch_all(&pool)
    };
    let mut ids = order(source).await.unwrap();
    assert_eq!(ids.len(), 41);
    let selected = json!([ids[3], ids[2]]).to_string();
    app.post("/catalogue/moves")
        .acting_as(&owner)
        .json(json!({"page_id":source,"target_id":source,"offer_ids":selected,"before_id":ids[0]}))
        .await
        .assert_redirect()
        .assert_session_missing("error");
    ids[..4].rotate_left(2);
    assert_eq!(order(source).await.unwrap(), ids);
    sqlx::query("INSERT INTO catalog_page_offers (page_id,offer_id) VALUES (?,?)")
        .bind(target)
        .bind(ids[1])
        .execute(&pool)
        .await
        .unwrap();
    app.post("/catalogue/moves")
        .acting_as(&owner)
        .json(json!({"page_id":source,"target_id":target,"offer_ids":selected,"before_id":null}))
        .await
        .assert_session_where("error", |message: String| !message.is_empty());
    assert_eq!(order(source).await.unwrap(), ids);
    assert_eq!(order(target).await.unwrap(), vec![ids[1]]);
    let response = app.get(format!("/catalogue?page_id={source}")).acting_as(&owner).await;
    sqlx::query("DELETE FROM catalog_pages WHERE id IN (?,?)")
        .bind(source)
        .bind(target)
        .execute(&pool)
        .await
        .unwrap();
    response
        .assert_ok()
        .assert_inertia()
        .equals("catalogue.next_offer_id", ids[40]);
    Ok(())
}

#[laravel::test(app = with_hotel)]
#[ignore = "Requires a disposable PlusEMU database with the stock schema"]
async fn visual_catalogue_protects_pages_with_only_text_or_images(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let pool = sqlx::MySqlPool::connect(&std::env::var("TEST_HOTEL_DATABASE_URL").unwrap())
        .await
        .unwrap();
    for insert in [
        "INSERT INTO catalog_page_images(page_id,slot,image) VALUES (?,0,'image')",
        "INSERT INTO catalog_page_texts(page_id,slot,text) VALUES (?,0,'description')",
    ] {
        let id = sqlx::query("INSERT INTO catalog_pages (caption) VALUES ('Test content')")
            .execute(&pool)
            .await
            .unwrap()
            .last_insert_id();
        sqlx::query(insert).bind(id).execute(&pool).await.unwrap();
        app.delete(format!("/catalogue/pages/{id}"))
            .acting_as(&owner)
            .await
            .assert_session_where("error", |message: String| !message.is_empty());
        let cleanup = sqlx::query("DELETE FROM catalog_pages WHERE id=?")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(cleanup.rows_affected(), 1);
    }
    Ok(())
}

#[laravel::test(app = with_hotel)]
#[ignore = "Requires a disposable PlusEMU database with the stock schema"]
async fn page_artwork_can_be_picked_changed_and_cleared_independently(app: Application) -> laravel::Result<()> {
    use app::{config::server::AssetsConfig, services::assets::Assets};
    let owner = User::factory().super_admin().create().await?;
    let viewer = support::admin_with(&[app::support::permissions::Permission::CatalogueView]).await?;
    let pool = sqlx::MySqlPool::connect(&std::env::var("TEST_HOTEL_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let dir = tempfile::tempdir()?;
    let extra = dir.path().join("extra");
    std::fs::create_dir(&extra)?;
    for name in [
        "icon_47.png",
        "top_banner.gif",
        "teaser.gif",
        "other.png",
        "extra/icon_12.png",
        "extra/banner.gif",
        "extra/teaser.gif",
    ] {
        std::fs::write(dir.path().join(name), b"image")?;
    }
    std::os::unix::fs::symlink(dir.path().join("other.png"), dir.path().join("icon_13.png"))?;
    app.swap(Assets::new(AssetsConfig {
        roots: format!(
            "Catalogue images={},Catalogue icons={}",
            dir.path().display(),
            extra.display()
        ),
        max_upload_mb: 64,
    }));
    app.get("/catalogue/artwork")
        .acting_as(&viewer)
        .await
        .assert_forbidden();
    app.get("/catalogue/artwork")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_json_path("icons", json!([12, 47]))
        .assert_json_path("images", json!(["banner", "teaser", "top_banner"]));
    let caption = format!("Art {}", std::process::id());
    app.post("/catalogue/pages").acting_as(&owner).json(json!({"caption":caption,"position":1,"visible":false,"icon":47,"enabled":false,"image_changes":r#"{"0":"banner","1":"teaser"}"#}))
       .await.assert_redirect().assert_session_missing("error");
    let (id, icon, enabled): (i32, i32, bool) =
        sqlx::query_as("SELECT id,icon,enabled FROM catalog_pages WHERE caption=? ORDER BY id DESC LIMIT 1")
            .bind(&caption)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((icon, enabled), (47, false));
    let path = format!("/catalogue/pages/{id}");
    let images = || {
        sqlx::query_as::<_, (u8, String)>("SELECT slot,image FROM catalog_page_images WHERE page_id=? ORDER BY slot")
            .bind(id)
            .fetch_all(&pool)
    };
    assert_eq!(
        images().await.unwrap(),
        vec![(0, "banner".into()), (1, "teaser".into())]
    );
    for invalid in ["../banner", "missing", "https://example.com/banner"] {
        app.put(&path).acting_as(&owner).json(json!({"caption":"Broken","position":2,"visible":true,"icon":12,"image_changes":json!({"0":invalid}).to_string()})).await;
        assert_eq!(
            sqlx::query_scalar::<_, String>("SELECT caption FROM catalog_pages WHERE id=?")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap(),
            caption
        );
    }
    app.put(&path).acting_as(&owner).json(json!({"caption":caption,"position":1,"visible":false,"icon":12,"enabled":true,"image_changes":r#"{"0":"top_banner","2":"banner"}"#})).await.assert_session_missing("error");
    assert_eq!(
        images().await.unwrap(),
        vec![(0, "top_banner".into()), (1, "teaser".into()), (2, "banner".into())]
    );
    app.put(&path)
        .acting_as(&owner)
        .json(json!({"caption":caption,"position":1,"visible":false,"image_changes":r#"{"0":""}"#}))
        .await
        .assert_session_missing("error");
    assert_eq!(
        images().await.unwrap(),
        vec![(1, "teaser".into()), (2, "banner".into())]
    );
    assert_eq!(
        sqlx::query_as::<_, (i32, bool)>("SELECT icon,enabled FROM catalog_pages WHERE id=?")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap(),
        (12, true)
    );
    sqlx::query("DELETE FROM catalog_pages WHERE id=?")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    Ok(())
}

#[laravel::test(app = with_hotel)]
#[ignore = "Requires a disposable PlusEMU database with the stock schema"]
async fn catalogue_page_access_and_child_order(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let viewer = support::admin_with(&[app::support::permissions::Permission::CatalogueView]).await?;
    let pool = sqlx::MySqlPool::connect(&std::env::var("TEST_HOTEL_DATABASE_URL").unwrap())
        .await
        .unwrap();
    app.post("/catalogue/page-sorts")
        .acting_as(&viewer)
        .await
        .assert_forbidden();
    app.get("/catalogue/roles").acting_as(&viewer).await.assert_forbidden();
    app.get("/catalogue/roles")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_json_path_where("roles", |roles: Vec<serde_json::Value>| {
            roles
                .iter()
                .any(|r| r["key"] == "catalog.pages.administrator" && r["name"] == "Administrator")
        });
    let caption = format!("Role test {}", std::process::id());
    app.post("/catalogue/pages")
        .acting_as(&owner)
        .json(json!({"caption":caption,"position":1,"visible":true,"minimum_role":"catalog.pages.administrator"}))
        .await
        .assert_session_missing("error");
    let id = sqlx::query_scalar::<_, i32>("SELECT id FROM catalog_pages WHERE caption=? ORDER BY id DESC LIMIT 1")
        .bind(&caption)
        .fetch_one(&pool)
        .await
        .unwrap();
    let access = || {
        sqlx::query_scalar::<_, Option<String>>("SELECT required_permission FROM catalog_pages WHERE id=?")
            .bind(id)
            .fetch_one(&pool)
    };
    assert_eq!(access().await.unwrap().as_deref(), Some("catalog.pages.administrator"));
    let path = format!("/catalogue/pages/{id}");
    for key in [
        "staff",
        "catalog.pages.fake_role",
        "catalog.pages.trial_moderator",
        "everyone",
    ] {
        app.put(&path)
            .acting_as(&owner)
            .json(json!({"caption":caption,"position":1,"visible":true,"minimum_role":key}))
            .await;
        let expected = match key {
            "everyone" => None,
            "catalog.pages.trial_moderator" => Some(key),
            _ => Some("catalog.pages.administrator"),
        };
        assert_eq!(access().await.unwrap().as_deref(), expected);
    }
    sqlx::query(
        "INSERT INTO catalog_pages (parent_id,caption,position) VALUES (?,'Zebra',0),(?,'avocado',1),(?,'Bee',5)",
    )
    .bind(id)
    .bind(id)
    .bind(id)
    .execute(&pool)
    .await
    .unwrap();
    app.post("/catalogue/page-sorts")
        .acting_as(&owner)
        .json(json!({"page_id":id}))
        .await
        .assert_redirect()
        .assert_session_missing("error");
    let names =
        sqlx::query_scalar::<_, String>("SELECT caption FROM catalog_pages WHERE parent_id=? ORDER BY position,id")
            .bind(id)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(names, ["avocado", "Bee", "Zebra"]);
    sqlx::query("DELETE FROM catalog_pages WHERE parent_id=?")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM catalog_pages WHERE id=?")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    Ok(())
}

#[laravel::test]
async fn preview_images_are_allowed_only_from_the_imaging_path_on_the_site(app: Application) {
    let response = app.get("/login").await;
    let policy = response.header("content-security-policy").unwrap();
    let images = policy
        .split("; ")
        .find(|directive| directive.starts_with("img-src "))
        .unwrap();
    assert!(
        images
            .split_whitespace()
            .any(|source| source == "https://www.habboassets.com/imaging/")
    );
    assert!(
        !images
            .split_whitespace()
            .any(|source| source == "https://www.habboassets.com")
    );
}

#[laravel::test(app = with_hotel)]
#[ignore = "Requires a disposable PlusEMU database with the stock schema"]
async fn preview_uses_only_regular_local_furniture_icons(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let dir = tempfile::tempdir()?;
    let folder = dir.path().join("c_images/hof_furni/icons");
    std::fs::create_dir_all(&folder)?;
    let icon = folder.join("bc_block_1_1_icon.png");
    let png = b"\x89PNG\r\n\x1a\n";
    std::fs::write(&icon, png)?;
    app.swap(HabboAssets::new(ContentConfig {
        hotel_files: Some(dir.path().to_string_lossy().into_owned()),
        ..Default::default()
    }));
    app.get("/furniture?search=bc_block_1%2A1")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .satisfies("items", |rows: Vec<serde_json::Value>| {
            rows.iter()
                .any(|row| row["item_name"] == "bc_block_1*1" && row["icon"] == "data:image/png;base64,iVBORw0KGgo=")
        });
    std::fs::remove_file(&icon)?;
    let outside = dir.path().join("other.png");
    std::fs::write(&outside, png)?;
    std::os::unix::fs::symlink(outside, icon)?;
    app.get("/furniture?search=bc_block_1%2A1")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .satisfies("items", |rows: Vec<serde_json::Value>| {
            rows.iter().any(|row| {
                row["item_name"] == "bc_block_1*1"
                    && row["icon"]
                        == "https://cdn.habboassets.com/images.habbo.com/dcr/hof_furni/59601/bc_block_1_1_icon.png"
            })
        });
    Ok(())
}

#[laravel::test(app = with_hotel)]
#[ignore = "Requires a disposable PlusEMU database with the stock schema"]
async fn catalogue_badge_previews_keep_the_product_code_in_bundles(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    app.get("/catalogue?page_id=2124007&q=WP010")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("catalogue.offers.0.id", 34014)
        .equals("catalogue.offers.0.products.0.badge_code", "WP010")
        .equals("catalogue.offers.0.products.1.furniture_id", 1000012089)
        .equals("catalogue.offers.0.products.2.furniture_id", 1000012088);
    app.get("/catalogue?page_id=2124021&q=RADZZ")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("catalogue.offers.0.products.0.badge_code", "RADZZ");
    Ok(())
}
