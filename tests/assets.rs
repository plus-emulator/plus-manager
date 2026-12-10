use std::fs;
use std::path::{Path, PathBuf};

use app::config::server::AssetsConfig;
use app::models::{Role, User};
use app::services::assets::Assets;
use app::support::permissions::Permission;
use laravel::http::client::Attachment;
use laravel::testing::prelude::*;
use serde_json::Value;
use tempfile::TempDir;

const GIF: &[u8] = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff!\xf9\x04\x01\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;";

async fn admin_with(permissions: &[Permission]) -> laravel::Result<User> {
    let role = Role::factory().with_permissions(permissions).create().await?;

    User::factory().with_roles(&[role]).create().await
}

struct Roots {
    dir: TempDir,
}

impl Roots {
    fn badges(&self) -> PathBuf {
        self.dir.path().join("badges")
    }

    fn furniture(&self) -> PathBuf {
        self.dir.path().join("furni")
    }
}

fn assets(app: &Application) -> Roots {
    let dir = TempDir::new().expect("temp dir");
    let roots = Roots { dir };
    let badges = roots.badges();
    fs::create_dir_all(badges.join("sub")).expect("folders");
    fs::create_dir_all(roots.furniture()).expect("folders");
    fs::create_dir_all(roots.dir.path().join("outside")).expect("folders");
    fs::write(badges.join("ADM.gif"), GIF).expect("file");
    fs::write(badges.join("vip.png"), GIF).expect("file");
    fs::write(badges.join("notes.txt"), "hello").expect("file");
    fs::write(badges.join("sub").join("inner.gif"), GIF).expect("file");
    fs::write(roots.dir.path().join("outside").join("secret.txt"), "secret").expect("file");
    std::os::unix::fs::symlink(roots.dir.path().join("outside"), badges.join("escape")).expect("symlink");

    app.swap(Assets::new(AssetsConfig {
        roots: format!("Badges={}, Furniture={}", text(&badges), text(&roots.furniture())),
        max_upload_mb: 64,
    }));

    roots
}

fn text(path: &Path) -> String {
    path.to_str().expect("utf-8 path").to_owned()
}

#[laravel::test]
async fn the_asset_pages_need_the_view_permission(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ServerView]).await?;
    let _roots = assets(&app);

    app.get("/assets").acting_as(&user).await.assert_forbidden();
    app.get("/assets/badges").acting_as(&user).await.assert_forbidden();
    app.get("/assets/badges/file?path=ADM.gif")
        .acting_as(&user)
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn the_assets_page_lists_the_folders_from_the_settings(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AssetsView]).await?;
    let _roots = assets(&app);

    app.get("/assets")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Assets/Index")
        .equals(
            "roots",
            json!([
                { "key": "badges", "label": "Badges" },
                { "key": "furniture", "label": "Furniture" },
            ]),
        );

    Ok(())
}

#[laravel::test]
async fn a_folder_lists_folders_first_then_files_by_name(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AssetsView]).await?;
    let _roots = assets(&app);

    let response = app.get("/assets/badges").acting_as(&user).await;
    let page = response.assert_ok().assert_inertia();
    page.component("Assets/Show")
        .equals("root", json!({ "key": "badges", "label": "Badges" }))
        .equals("path", "")
        .equals("entries.total", 5)
        .equals("entries.page", 1)
        .equals("entries.last_page", 1)
        .equals("entries.data.0.name", "escape")
        .equals("entries.data.0.kind", "folder")
        .equals("entries.data.1.name", "sub")
        .equals("entries.data.1.path", "sub")
        .equals("entries.data.1.size", Value::Null)
        .equals("entries.data.2.name", "ADM.gif")
        .equals("entries.data.2.kind", "file")
        .equals("entries.data.2.size", GIF.len())
        .equals("entries.data.2.preview", true)
        .equals("entries.data.3.name", "notes.txt")
        .equals("entries.data.3.preview", false)
        .equals("entries.data.4.name", "vip.png")
        .has("entries.data.2.modified");

    app.get("/assets/badges?path=sub")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("path", "sub")
        .equals("entries.total", 1)
        .equals("entries.data.0.path", "sub/inner.gif");

    Ok(())
}

#[laravel::test]
async fn a_search_filters_the_folder_by_name(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AssetsView]).await?;
    let _roots = assets(&app);

    app.get("/assets/badges?search=adm")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("search", "adm")
        .equals("entries.total", 1)
        .equals("entries.data.0.name", "ADM.gif");

    Ok(())
}

#[laravel::test]
async fn a_large_folder_is_split_into_pages(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AssetsView]).await?;
    let roots = assets(&app);
    for number in 0..120 {
        fs::write(roots.furniture().join(format!("chair_{number:03}.nitro")), "x")?;
    }

    app.get("/assets/furniture")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("entries.total", 120)
        .equals("entries.last_page", 2)
        .has_count("entries.data", 100)
        .equals("entries.data.0.name", "chair_000.nitro");

    app.get("/assets/furniture?page=2")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("entries.page", 2)
        .has_count("entries.data", 20)
        .equals("entries.data.0.name", "chair_100.nitro");

    Ok(())
}

#[laravel::test]
async fn paths_outside_a_folder_give_404(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AssetsView]).await?;
    let _roots = assets(&app);

    for url in [
        "/assets/unknown",
        "/assets/badges?path=..",
        "/assets/badges?path=sub%2F..%2F..",
        "/assets/badges?path=%2Fetc",
        "/assets/badges?path=escape",
        "/assets/badges?path=ADM.gif",
        "/assets/badges?path=missing",
        "/assets/badges/file?path=..%2Foutside%2Fsecret.txt",
        "/assets/badges/file?path=escape%2Fsecret.txt",
        "/assets/badges/file?path=%2Fetc%2Fpasswd",
        "/assets/badges/file?path=sub",
        "/assets/badges/file?path=missing.gif",
    ] {
        app.get(url).acting_as(&user).await.assert_not_found();
    }

    Ok(())
}

#[laravel::test]
async fn images_show_in_the_browser_and_other_files_download(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AssetsView]).await?;
    let _roots = assets(&app);

    app.get("/assets/badges/file?path=ADM.gif")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_header("content-type", "image/gif")
        .assert_header("x-content-type-options", "nosniff");

    app.get("/assets/badges/file?path=notes.txt")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_download("notes.txt");

    Ok(())
}

#[laravel::test]
async fn files_upload_into_the_chosen_folder(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AssetsManage]).await?;
    let roots = assets(&app);

    app.post("/assets/badges/files")
        .acting_as(&user)
        .from("/assets/badges?path=sub")
        .attach("files[]", Attachment::from_data(GIF.to_vec(), "NEW.gif"))
        .attach("files[]", Attachment::from_data(b"{}".to_vec(), "furnidata.json"))
        .form([("path", "sub")])
        .await
        .assert_redirect_to("/assets/badges?path=sub")
        .assert_session_present("status")
        .assert_session_missing("error");

    assert_eq!(fs::read(roots.badges().join("sub").join("NEW.gif"))?, GIF);
    assert_eq!(fs::read(roots.badges().join("sub").join("furnidata.json"))?, b"{}");

    app.assert_database_has(
        "audit_logs",
        json!({ "user_id": user.id, "action": "asset.upload", "target": "badges/sub/NEW.gif" }),
    )
    .await;
    app.assert_database_has(
        "audit_logs",
        json!({ "action": "asset.upload", "target": "badges/sub/furnidata.json" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn an_upload_keeps_an_existing_file_unless_overwrite_is_on(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AssetsManage]).await?;
    let roots = assets(&app);

    app.post("/assets/badges/files")
        .acting_as(&user)
        .from("/assets/badges")
        .attach("files[]", Attachment::from_data(b"new".to_vec(), "ADM.gif"))
        .form([("path", "")])
        .await
        .assert_redirect_to("/assets/badges")
        .assert_session_where("error", |error: String| error.contains("ADM.gif"));

    assert_eq!(fs::read(roots.badges().join("ADM.gif"))?, GIF);
    app.assert_database_empty("audit_logs").await;

    app.post("/assets/badges/files")
        .acting_as(&user)
        .from("/assets/badges")
        .attach("files[]", Attachment::from_data(b"new".to_vec(), "ADM.gif"))
        .form([("path", ""), ("overwrite", "1")])
        .await
        .assert_session_present("status");

    assert_eq!(fs::read(roots.badges().join("ADM.gif"))?, b"new");

    Ok(())
}

#[laravel::test]
async fn an_upload_refuses_unsafe_names_and_types(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AssetsManage]).await?;
    let roots = assets(&app);

    for name in [
        "evil.php",
        ".htaccess",
        "page.html",
        "image.svg",
        "a b.gif",
        "noextension",
    ] {
        app.post("/assets/badges/files")
            .acting_as(&user)
            .from("/assets/badges")
            .attach("files[]", Attachment::from_data(GIF.to_vec(), name))
            .form([("path", "")])
            .await
            .assert_redirect_to("/assets/badges")
            .assert_session_present("error");

        assert!(!roots.badges().join(name).exists(), "{name} is not stored");
    }

    app.post("/assets/badges/files")
        .acting_as(&user)
        .from("/assets/badges")
        .form([("path", "")])
        .await
        .assert_redirect_back_with_errors(&["files"]);

    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn an_upload_into_a_folder_outside_the_root_gives_404(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AssetsManage]).await?;
    let roots = assets(&app);

    for path in ["..", "escape", "missing", "/tmp"] {
        app.post("/assets/badges/files")
            .acting_as(&user)
            .attach("files[]", Attachment::from_data(GIF.to_vec(), "X.gif"))
            .form([("path", path)])
            .await
            .assert_not_found();
    }

    assert!(!roots.dir.path().join("outside").join("X.gif").exists());

    Ok(())
}

#[laravel::test]
async fn a_file_can_be_deleted(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AssetsManage]).await?;
    let roots = assets(&app);

    app.delete("/assets/badges/files")
        .acting_as(&user)
        .from("/assets/badges")
        .form([("path", "ADM.gif")])
        .await
        .assert_redirect_to("/assets/badges")
        .assert_session_present("status");

    assert!(!roots.badges().join("ADM.gif").exists());
    app.assert_database_has(
        "audit_logs",
        json!({ "action": "asset.delete", "target": "badges/ADM.gif" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn deleting_refuses_folders_and_paths_outside_the_root(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AssetsManage]).await?;
    let roots = assets(&app);

    app.delete("/assets/badges/files")
        .acting_as(&user)
        .from("/assets/badges")
        .form([("path", "sub")])
        .await
        .assert_not_found();

    for path in ["../outside/secret.txt", "escape/secret.txt", "missing.gif"] {
        app.delete("/assets/badges/files")
            .acting_as(&user)
            .form([("path", path)])
            .await
            .assert_not_found();
    }

    assert!(roots.badges().join("sub").join("inner.gif").exists());
    assert!(roots.dir.path().join("outside").join("secret.txt").exists());
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn changes_need_the_manage_permission(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AssetsView]).await?;
    let roots = assets(&app);

    app.post("/assets/badges/files")
        .acting_as(&user)
        .attach("files[]", Attachment::from_data(GIF.to_vec(), "X.gif"))
        .form([("path", "")])
        .await
        .assert_forbidden();
    app.delete("/assets/badges/files")
        .acting_as(&user)
        .form([("path", "ADM.gif")])
        .await
        .assert_forbidden();

    assert!(!roots.badges().join("X.gif").exists());
    assert!(roots.badges().join("ADM.gif").exists());

    Ok(())
}
