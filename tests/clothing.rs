mod support;

use std::fs;
use std::io::Write;
use std::os::unix::fs::symlink;
use std::path::Path;

use app::models::User;
use app::services::clothing::Clothing;
use app::support::permissions::Permission::{ClothingManage, ClothingView};
use flate2::{Compression, write::ZlibEncoder};
use laravel::http::client::Attachment;
use laravel::testing::{TestResponse, prelude::*};
use serde_json::Value;
use support::admin_with;
use tempfile::TempDir;

const XML: &str = r#"<figuredata><colors/><sets><settype type="ha" paletteid="3"><set id="21" gender="U" club="0" colorable="0" selectable="1" preselectable="0"><part id="50" type="ha" colorable="0" index="0" colorindex="0"/></set></settype></sets></figuredata>"#;
const DATA: &str = r#"{"custom":42,"setTypes":[{"type":"ha","paletteId":3,"sets":[{"id":21,"gender":"U","club":0,"selectable":true,"parts":[{"id":50,"type":"ha"}]}]}]}"#;
const MAP: &str = r#"{"libraries":[{"id":"hat_day","revision":"123","parts":[{"type":"ha","id":50}]}]}"#;

fn wardrobe(app: &Application) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("gamedata")).unwrap();
    fs::create_dir_all(root.join("assets/figure")).unwrap();
    fs::write(root.join("gamedata/FigureData.json"), DATA).unwrap();
    fs::write(root.join("gamedata/FigureMap.json"), MAP).unwrap();
    fs::write(root.join("figuredata.xml"), XML).unwrap();
    app.swap(Clothing::new(
        Some(root.to_owned()),
        Some(root.join("figuredata.xml")),
        root.join("backups"),
    ));
    dir
}

fn read(root: &Path, file: &str) -> Value {
    serde_json::from_slice(&fs::read(root.join("gamedata").join(file)).unwrap()).unwrap()
}

fn hab() -> Vec<u8> {
    let index = br#"{"format":"hab","version":1,"name":"hat_night","entries":[{"name":"hat_night.json","mimeType":"application/json","offset":0,"storedLength":2,"originalLength":2,"compression":"none"}]}"#;
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(index).unwrap();
    let compressed = encoder.finish().unwrap();
    let mut bundle = b"HAB\0\x01\0\x01\0".to_vec();
    for size in [compressed.len(), index.len(), 2] {
        bundle.extend_from_slice(&(size as u32).to_le_bytes());
    }
    bundle.extend(compressed);
    bundle.extend(b"{}");
    bundle
}

fn metadata() -> Value {
    json!({
        "library":"hat_night","latest":"76229",
        "figuremap":r#"<lib id="hat_night" revision="76229"><part id="51" type="ha"/></lib>"#,
        "figuredata":[{"xml":r#"<settype type="ha" paletteid="3"><set id="22" gender="F" club="2" colorable="1" selectable="1" preselectable="0" sellable="1"><part id="51" type="ha" colorable="1" index="0" colorindex="1"/><hiddenlayers><layer parttype="hrb"/></hiddenlayers></set></settype>"#}]
    })
}

async fn upload(app: &Application, user: &User, info: Value, bytes: Vec<u8>) -> TestResponse {
    app.post("/clothing")
        .acting_as(user)
        .from("/clothing")
        .attach("metadata", Attachment::from_data(info.to_string(), "hat_night.json"))
        .attach("bundle", Attachment::from_data(bytes, "hat_night.hab"))
        .await
}

#[laravel::test]
async fn clothing_browses_installed_sets_with_their_libraries(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[ClothingView]).await?;
    let _dir = wardrobe(&app);
    app.get("/clothing?search=day")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Clothing/Index")
        .equals("problem", Value::Null)
        .has_count("sets", 1)
        .equals("sets.0.id", 21)
        .equals("sets.0.libraries", json!(["hat_day"]))
        .equals("sets.0.selectable", true)
        .equals("sets.0.sellable", false);
    app.get("/clothing?search=night")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("sets", 0);
    Ok(())
}

#[laravel::test]
async fn clothing_requires_separate_read_and_write_permissions(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[]).await?;
    app.get("/clothing").acting_as(&user).await.assert_forbidden();
    let viewer = admin_with(&[ClothingView]).await?;
    app.put("/clothing/ha/21").acting_as(&viewer).await.assert_forbidden();
    app.post("/clothing").acting_as(&viewer).await.assert_forbidden();
    app.post("/clothing/sync").acting_as(&viewer).await.assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn clothing_edits_wardrobe_rules_in_both_clients_and_emulator(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[ClothingView, ClothingManage]).await?;
    let dir = wardrobe(&app);
    app.put("/clothing/ha/21")
        .acting_as(&user)
        .from("/clothing")
        .form([("club", "2"), ("selectable", "0"), ("sellable", "1")])
        .await
        .assert_redirect_to("/clothing")
        .assert_session_present("status");
    let data = read(dir.path(), "FigureData.json");
    let set = &data["setTypes"][0]["sets"][0];
    assert_eq!(set["club"], 2);
    assert_eq!(set["selectable"], false);
    assert_eq!(set["sellable"], true);
    assert_eq!(data["custom"], 42);
    let xml = fs::read_to_string(dir.path().join("figuredata.xml"))?;
    let document = roxmltree::Document::parse(&xml).unwrap();
    let set = document.descendants().find(|n| n.has_tag_name("set")).unwrap();
    assert_eq!(set.attribute("club"), Some("2"));
    assert_eq!(set.attribute("selectable"), Some("0"));
    assert_eq!(set.attribute("sellable"), Some("1"));
    assert_eq!(fs::read_to_string(dir.path().join("gamedata/FigureMap.json"))?, MAP);
    app.assert_database_has("audit_logs", json!({"action":"clothing.update","target":"ha-21"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn clothing_upload_merges_a_library_and_keeps_a_private_backup(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[ClothingView, ClothingManage]).await?;
    let dir = wardrobe(&app);
    let root = dir.path();
    upload(&app, &user, metadata(), hab())
        .await
        .assert_redirect_to("/clothing")
        .assert_session_present("status");
    let data = read(root, "FigureData.json");
    let set = &data["setTypes"][0]["sets"][1];
    assert_eq!(set["id"], 22);
    assert_eq!(set["parts"][0]["colorable"], true);
    assert_eq!(set["hiddenLayers"][0]["partType"], "hrb");
    assert_eq!(data["custom"], 42);
    let map = read(root, "FigureMap.json");
    assert_eq!(map["libraries"][1]["id"], "hat_night");
    assert_eq!(map["libraries"][1]["parts"][0]["id"], 51);
    assert_eq!(fs::read(root.join("assets/figure/hat_night.hab"))?, hab());
    let xml = fs::read_to_string(root.join("figuredata.xml"))?;
    let document = roxmltree::Document::parse(&xml).unwrap();
    assert_eq!(document.descendants().filter(|n| n.has_tag_name("set")).count(), 2);
    assert!(
        document
            .descendants()
            .any(|n| n.has_tag_name("set") && n.attribute("id") == Some("22"))
    );
    let backup = fs::read_dir(root.join("backups/clothing"))?.next().unwrap()?.path();
    assert_eq!(fs::read_to_string(backup.join("FigureData.json"))?, DATA);
    assert_eq!(fs::read_to_string(backup.join("FigureMap.json"))?, MAP);
    assert_eq!(fs::read_to_string(backup.join("figuredata.xml"))?, XML);
    app.assert_database_has("audit_logs", json!({"action":"clothing.upload","target":"hat_night"}))
        .await;
    upload(&app, &user, metadata(), hab()).await.assert_invalid(&["bundle"]);
    assert_eq!(fs::read_to_string(root.join("figuredata.xml"))?, xml);
    Ok(())
}

#[laravel::test]
async fn clothing_rejects_bad_bundles_collisions_injected_attributes_and_missing_parts(
    app: Application,
) -> laravel::Result<()> {
    let user = admin_with(&[ClothingManage]).await?;
    let dir = wardrobe(&app);
    let root = dir.path();
    upload(&app, &user, metadata(), b"invalid".to_vec())
        .await
        .assert_invalid(&["bundle"]);
    for (before, after) in [
        ("hat_night", "../escape"),
        ("22", "21"),
        ("51", "50"),
        ("51", "-1"),
        ("hrb", "x&amp;evil"),
        ("ha", "bad/part"),
        ("paletteid=\\\"3", "paletteid=\\\"4"),
    ] {
        let metadata: Value = serde_json::from_str(&metadata().to_string().replace(before, after)).unwrap();
        upload(&app, &user, metadata, hab()).await.assert_invalid(&["bundle"]);
    }
    let mut missing = metadata();
    missing["figuredata"] = json!([]);
    upload(&app, &user, missing, hab()).await.assert_invalid(&["bundle"]);
    let mut mismatch = metadata();
    mismatch["figuremap"] = json!(r#"<lib id="hat_night" revision="76229"><part id="52" type="ha"/></lib>"#);
    upload(&app, &user, mismatch, hab()).await.assert_invalid(&["bundle"]);
    assert_eq!(fs::read_to_string(root.join("figuredata.xml"))?, XML);
    assert_eq!(fs::read_to_string(root.join("gamedata/FigureData.json"))?, DATA);
    assert_eq!(fs::read_to_string(root.join("gamedata/FigureMap.json"))?, MAP);
    assert!(!root.join("assets/figure/hat_night.hab").exists());
    app.assert_database_empty("audit_logs").await;
    Ok(())
}

#[laravel::test]
async fn clothing_never_writes_through_links_or_overwrites_existing_files(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[ClothingManage]).await?;
    let dir = wardrobe(&app);
    let root = dir.path();
    let destination = root.join("assets/figure/hat_night.hab");
    fs::write(&destination, b"keep")?;
    upload(&app, &user, metadata(), hab()).await.assert_invalid(&["bundle"]);
    assert_eq!(fs::read(&destination)?, b"keep");
    fs::remove_file(&destination)?;
    fs::rename(root.join("gamedata/FigureData.json"), root.join("other.json"))?;
    symlink(root.join("other.json"), root.join("gamedata/FigureData.json"))?;
    upload(&app, &user, metadata(), hab()).await.assert_invalid(&["bundle"]);
    assert_eq!(fs::read_to_string(root.join("other.json"))?, DATA);
    assert!(!destination.exists());
    Ok(())
}

#[laravel::test]
async fn clothing_rejects_invalid_sync_selections_before_contacting_the_provider(
    app: Application,
) -> laravel::Result<()> {
    let user = admin_with(&[ClothingManage]).await?;
    let _dir = wardrobe(&app);
    for selection in ["../bad:42", "hat:../../../1", "https://example.com", "hat:", "hat:1:2"] {
        app.post("/clothing/sync")
            .acting_as(&user)
            .from("/clothing")
            .form([("libraries[]", selection)])
            .await
            .assert_invalid(&["libraries"]);
    }
    Ok(())
}

#[laravel::test]
async fn maintenance_lock_returns_a_clothing_notice_without_waiting(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[ClothingView, ClothingManage]).await?;
    let dir = wardrobe(&app);
    let lock = fs::File::open(dir.path())?;
    lock.lock()?;
    let result = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        app.get("/clothing")
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .satisfies("problem", |message: String| message.contains("in use"));
        app.put("/clothing/ha/21")
            .acting_as(&user)
            .form([("club", "2"), ("selectable", "0"), ("sellable", "1")])
            .await
            .assert_invalid(&["club"]);
    })
    .await;
    drop(lock);
    result.expect("Clothing should respond while maintenance holds the lock");
    assert_eq!(fs::read_to_string(dir.path().join("gamedata/FigureData.json"))?, DATA);
    Ok(())
}

async fn stage_clothing(app: &Application, user: &User, info: Value) -> TestResponse {
    app.post("/clothing")
        .acting_as(user)
        .from("/clothing")
        .attach("metadata", Attachment::from_data(info.to_string(), "hat_night.json"))
        .attach("bundle", Attachment::from_data(hab(), "hat_night.hab"))
        .form([("keep_pending", "1")])
        .await
}

async fn activate(app: &Application, user: &User, info: Value) -> TestResponse {
    app.post("/clothing/activation")
        .acting_as(user)
        .from("/clothing")
        .attach("metadata", Attachment::from_data(info.to_string(), "hat_night.json"))
        .form([("library", "hat_night")])
        .await
}

#[laravel::test]
async fn clothing_can_store_an_unpublished_library_then_activate_the_verified_set(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let dir = wardrobe(&app);
    let root = dir.path();
    let mut pending = metadata();
    pending["figuredata"] = json!([]);
    stage_clothing(&app, &owner, pending.clone())
        .await
        .assert_redirect_to("/clothing")
        .assert_session_present("status");
    assert_eq!(fs::read(root.join("assets/figure/hat_night.hab"))?, hab());
    assert_eq!(fs::read_to_string(root.join("figuredata.xml"))?, XML);
    assert_eq!(fs::read_to_string(root.join("gamedata/FigureData.json"))?, DATA);
    assert_eq!(fs::read_to_string(root.join("gamedata/FigureMap.json"))?, MAP);
    app.get("/clothing")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("sets", 1)
        .has_count("pending", 1)
        .equals("pending.0.name", "hat_night")
        .equals("pending.0.revision", "76229");
    stage_clothing(&app, &owner, pending).await.assert_invalid(&["bundle"]);
    let viewer = admin_with(&[ClothingView]).await?;
    activate(&app, &viewer, metadata()).await.assert_forbidden();
    for (from, to) in [("76229", "76230"), ("51", "52"), ("22", "21")] {
        let wrong: Value = serde_json::from_str(&metadata().to_string().replace(from, to)).unwrap();
        activate(&app, &owner, wrong).await.assert_invalid(&["metadata"]);
    }
    assert_eq!(fs::read_to_string(root.join("figuredata.xml"))?, XML);
    activate(&app, &owner, metadata())
        .await
        .assert_redirect_to("/clothing")
        .assert_session_present("status");
    assert_eq!(read(root, "FigureData.json")["setTypes"][0]["sets"][1]["id"], 22);
    assert_eq!(read(root, "FigureMap.json")["libraries"][1]["id"], "hat_night");
    assert!(fs::read_to_string(root.join("figuredata.xml"))?.contains(r#"id="22""#));
    app.get("/clothing")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("sets", 2)
        .has_count("pending", 0);
    activate(&app, &owner, metadata()).await.assert_invalid(&["metadata"]);
    Ok(())
}

#[laravel::test]
async fn clothing_pending_bundles_cannot_replace_or_activate_changed_files(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let dir = wardrobe(&app);
    let root = dir.path();
    let mut info = metadata();
    info["figuremap"] = Value::Null;
    info["figuredata"] = json!([]);
    stage_clothing(&app, &owner, info)
        .await
        .assert_redirect_to("/clothing")
        .assert_session_present("status");
    let path = root.join("assets/figure/hat_night.hab");
    assert_eq!(fs::read(&path)?, hab());
    fs::write(&path, b"replaced")?;
    activate(&app, &owner, metadata()).await.assert_invalid(&["metadata"]);
    assert_eq!(fs::read_to_string(root.join("figuredata.xml"))?, XML);
    assert_eq!(fs::read_to_string(root.join("gamedata/FigureMap.json"))?, MAP);
    assert_eq!(fs::read(&path)?, b"replaced");
    Ok(())
}

#[laravel::test]
async fn clothing_preserves_authored_companion_layers_within_a_mapped_part_group(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let dir = wardrobe(&app);
    let mut info = metadata();
    info["figuremap"] = json!(
        r#"<lib id="hat_night" revision="76229"><part id="51" type="ha"/><part id="51" type="hrb"/><part id="52" type="ha"/></lib>"#
    );
    info["figuredata"][0]["xml"]=json!(info["figuredata"][0]["xml"].as_str().unwrap().replace("<hiddenlayers>",r#"<part id="51" type="hrb" colorable="1" index="0" colorindex="1"/><part id="52" type="ha" colorable="1" index="1" colorindex="2"/><part id="52" type="hrb" colorable="1" index="1" colorindex="2"/><hiddenlayers>"#));
    let mut wrong = info.clone();
    wrong["figuredata"][0]["xml"] = json!(
        info["figuredata"][0]["xml"]
            .as_str()
            .unwrap()
            .replace(r#"id="52" type="hrb""#, r#"id="52" type="missing""#)
    );
    upload(&app, &owner, wrong, hab()).await.assert_invalid(&["bundle"]);
    upload(&app, &owner, info, hab())
        .await
        .assert_redirect_to("/clothing")
        .assert_session_present("status");
    let data = read(dir.path(), "FigureData.json");
    assert_eq!(data["setTypes"][0]["sets"][1]["parts"][3]["type"], "hrb");
    assert_eq!(
        read(dir.path(), "FigureMap.json")["libraries"][1]["parts"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    Ok(())
}

#[laravel::test]
async fn clothing_publishes_client_readable_bundles_and_a_private_pending_list(
    app: Application,
) -> laravel::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let owner = User::factory().super_admin().create().await?;
    let dir = wardrobe(&app);
    let mut info = metadata();
    info["figuredata"] = json!([]);
    stage_clothing(&app, &owner, info).await.assert_redirect_to("/clothing");
    let mode = |path| fs::metadata(dir.path().join(path)).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode("assets/figure/hat_night.hab"), 0o644);
    assert_eq!(mode("gamedata/ClothingPending.json"), 0o600);
    Ok(())
}

#[laravel::test]
async fn clothing_recovers_only_valid_sprite_parts_for_a_custom_set(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let dir = wardrobe(&app);
    let asset = br#"{"assets":{"h_std_ha_51_0_0":{},"h_wlk_ha_51_1_2":{},"other_std_ha_90_0_0":{},"h_std_ha_0_0_0":{},"h_std_??_92_0_0":{},"h_std_ha_53_any_1":{}}}"#;
    let index = json!({"format":"hab","version":1,"entries":[{"name":"hat_night.json","offset":0,"storedLength":asset.len(),"originalLength":asset.len(),"compression":"none"}]}).to_string();
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(index.as_bytes())?;
    let compressed = encoder.finish()?;
    let mut bytes = b"HAB\0\x01\0\x01\0".to_vec();
    for size in [compressed.len(), index.len(), asset.len()] {
        bytes.extend_from_slice(&(size as u32).to_le_bytes());
    }
    bytes.extend(compressed);
    bytes.extend(asset);
    let info = json!({"library":"hat_night","latest":"76229","figuremap":null,"figuredata":[]});
    app.post("/clothing")
        .acting_as(&owner)
        .from("/clothing")
        .attach("metadata", Attachment::from_data(info.to_string(), "hat_night.json"))
        .attach("bundle", Attachment::from_data(bytes, "hat_night.hab"))
        .form([("keep_pending", "1")])
        .await
        .assert_session_present("status");
    let stored = read(dir.path(), "ClothingPending.json");
    assert_eq!(stored[0]["parts"], json!([{"id":51,"type":"ha"}]));
    let wrong: Value = serde_json::from_str(&metadata().to_string().replace("51", "52"))?;
    activate(&app, &owner, wrong).await.assert_invalid(&["metadata"]);
    activate(&app, &owner, metadata())
        .await
        .assert_session_present("status");
    assert_eq!(read(dir.path(), "FigureMap.json")["libraries"][1]["id"], "hat_night");
    Ok(())
}

#[laravel::test]
async fn clothing_placeholder_revision_can_be_saved_but_never_published(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let dir = wardrobe(&app);
    for rev in ["../other", "%2f", "%%BAD%%"] {
        stage_clothing(
            &app,
            &owner,
            json!({"library":"hat_night","latest":rev,"figuremap":null,"figuredata":[]}),
        )
        .await
        .assert_invalid(&["bundle"]);
    }
    stage_clothing(
        &app,
        &owner,
        json!({"library":"hat_night","latest":"%%REVISION%%","figuremap":null,"figuredata":[]}),
    )
    .await
    .assert_session_present("status");
    assert_eq!(read(dir.path(), "ClothingPending.json")[0]["revision"], "%%REVISION%%");
    let wrong: Value = serde_json::from_str(&metadata().to_string().replace("76229", "%%REVISION%%"))?;
    activate(&app, &owner, wrong).await.assert_invalid(&["metadata"]);
    assert_eq!(fs::read_to_string(dir.path().join("gamedata/FigureMap.json"))?, MAP);
    Ok(())
}
