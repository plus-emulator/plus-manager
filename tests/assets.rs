mod support;

use std::fs;
use std::path::{Path, PathBuf};
use support::admin_with;

use app::config::server::AssetsConfig;
use app::services::assets::Assets;
use app::support::permissions::Permission;
use laravel::http::client::Attachment;
use laravel::testing::prelude::*;
use serde_json::Value;
use tempfile::TempDir;

const GIF: &[u8] = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff!\xf9\x04\x01\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;";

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
        .equals("entries.total", 4)
        .equals("entries.page", 1)
        .equals("entries.last_page", 1)
        .equals("entries.data.0.kind", "folder")
        .equals("entries.data.0.name", "sub")
        .equals("entries.data.0.path", "sub")
        .equals("entries.data.0.size", Value::Null)
        .equals("entries.data.1.name", "ADM.gif")
        .equals("entries.data.1.kind", "file")
        .equals("entries.data.1.size", GIF.len())
        .equals("entries.data.1.preview", true)
        .equals("entries.data.2.name", "notes.txt")
        .equals("entries.data.2.preview", false)
        .equals("entries.data.3.name", "vip.png")
        .has("entries.data.1.modified");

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

#[laravel::test]
async fn hidden_files_and_folders_give_404(app: Application) -> laravel::Result<()> {
    let viewer = admin_with(&[Permission::AssetsView]).await?;
    let manager = admin_with(&[Permission::AssetsManage]).await?;
    let roots = assets(&app);
    let badges = roots.badges();
    fs::write(badges.join(".env"), "APP_KEY=secret")?;
    fs::create_dir_all(badges.join(".git"))?;
    fs::write(badges.join(".git").join("config"), "[core]")?;
    fs::write(badges.join(".ADM.gif.upload"), GIF)?;
    fs::write(badges.join("sub").join(".secret.gif"), GIF)?;

    for url in [
        "/assets/badges?path=.git",
        "/assets/badges/file?path=.env",
        "/assets/badges/file?path=.%2F.env",
        "/assets/badges/file?path=.git%2Fconfig",
        "/assets/badges/file?path=.ADM.gif.upload",
        "/assets/badges/file?path=sub%2F.secret.gif",
    ] {
        app.get(url).acting_as(&viewer).await.assert_not_found();
    }

    for path in [".env", ".git/config", ".ADM.gif.upload", "sub/.secret.gif"] {
        app.delete("/assets/badges/files")
            .acting_as(&manager)
            .form([("path", path)])
            .await
            .assert_not_found();
    }

    app.post("/assets/badges/files")
        .acting_as(&manager)
        .attach("files[]", Attachment::from_data(GIF.to_vec(), "X.gif"))
        .form([("path", ".git")])
        .await
        .assert_not_found();

    assert!(badges.join(".env").exists());
    assert!(badges.join(".git").join("config").exists());
    assert!(badges.join(".ADM.gif.upload").exists());
    assert!(badges.join("sub").join(".secret.gif").exists());
    assert!(!badges.join(".git").join("X.gif").exists());
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn an_upload_does_not_write_through_a_leftover_partial_link(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AssetsManage]).await?;
    let roots = assets(&app);
    let secret = roots.dir.path().join("outside").join("secret.txt");
    std::os::unix::fs::symlink(&secret, roots.badges().join(".NEW.gif.upload"))?;

    app.post("/assets/badges/files")
        .acting_as(&user)
        .from("/assets/badges")
        .attach("files[]", Attachment::from_data(GIF.to_vec(), "NEW.gif"))
        .form([("path", "")])
        .await
        .assert_redirect_to("/assets/badges")
        .assert_session_present("status");

    assert_eq!(fs::read(&secret)?, b"secret", "the file behind the link is unchanged");
    let stored = roots.badges().join("NEW.gif");
    assert!(
        !fs::symlink_metadata(&stored)?.file_type().is_symlink(),
        "the upload is a plain file"
    );
    assert_eq!(fs::read(&stored)?, GIF);

    Ok(())
}

#[laravel::test]
async fn a_page_past_the_end_is_an_empty_list(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AssetsView]).await?;
    let _roots = assets(&app);

    for url in ["/assets/badges?page=9", "/assets/badges?page=18446744073709551615"] {
        app.get(url)
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("entries.total", 4)
            .has_count("entries.data", 0);
    }

    Ok(())
}

#[laravel::test]
async fn links_inside_the_root_list_as_what_they_point_to(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AssetsView]).await?;
    let roots = assets(&app);
    let badges = roots.badges();
    std::os::unix::fs::symlink(badges.join("sub"), badges.join("linked"))?;
    std::os::unix::fs::symlink(badges.join("ADM.gif"), badges.join("alias.gif"))?;
    std::os::unix::fs::symlink(badges.join("missing.gif"), badges.join("broken.gif"))?;

    let response = app.get("/assets/badges").acting_as(&user).await;
    let page = response.assert_ok().assert_inertia();
    page.equals("entries.total", 6)
        .equals("entries.data.0.name", "linked")
        .equals("entries.data.0.path", "linked")
        .equals("entries.data.0.kind", "folder")
        .equals("entries.data.0.size", Value::Null)
        .equals("entries.data.0.preview", false)
        .equals("entries.data.1.name", "sub")
        .equals("entries.data.2.name", "ADM.gif")
        .equals("entries.data.3.name", "alias.gif")
        .equals("entries.data.3.kind", "file")
        .equals("entries.data.3.size", GIF.len())
        .equals("entries.data.3.preview", true)
        .has("entries.data.3.modified")
        .equals("entries.data.4.name", "notes.txt")
        .equals("entries.data.4.size", 5)
        .equals("entries.data.5.name", "vip.png");

    let modified = page
        .prop("entries.data.0.modified")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    assert!(modified > 0, "a linked folder has a modified time");

    Ok(())
}

#[laravel::test]
async fn duplicate_upload_names_reject_the_whole_batch(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AssetsManage]).await?;
    let roots = assets(&app);

    app.post("/assets/furniture/files")
        .acting_as(&user)
        .from("/assets/furniture")
        .attach("files[]", Attachment::from_data(b"first".to_vec(), "chair.nitro"))
        .attach("files[]", Attachment::from_data(b"second".to_vec(), "chair.nitro"))
        .form([("path", "")])
        .await
        .assert_redirect_to("/assets/furniture")
        .assert_session_where("error", |error: String| error.contains("chair.nitro"));

    assert_eq!(fs::read_dir(roots.furniture())?.count(), 0);
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn an_upload_preserves_another_writers_partial_file(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AssetsManage]).await?;
    let roots = assets(&app);
    let partial = roots.furniture().join(".chair.nitro.upload");
    fs::write(&partial, "in progress")?;

    app.post("/assets/furniture/files")
        .acting_as(&user)
        .from("/assets/furniture")
        .attach("files[]", Attachment::from_data(b"new".to_vec(), "chair.nitro"))
        .form([("path", "")])
        .await
        .assert_session_present("status");

    assert_eq!(fs::read(roots.furniture().join("chair.nitro"))?, b"new");
    assert_eq!(fs::read(partial)?, b"in progress");
    assert_eq!(fs::read_dir(roots.furniture())?.count(), 2);

    Ok(())
}

#[laravel::test]
async fn an_upload_without_overwrite_preserves_a_dangling_link(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AssetsManage]).await?;
    let roots = assets(&app);
    let link = roots.furniture().join("chair.nitro");
    std::os::unix::fs::symlink("missing.nitro", &link)?;

    app.post("/assets/furniture/files")
        .acting_as(&user)
        .from("/assets/furniture")
        .attach("files[]", Attachment::from_data(b"new".to_vec(), "chair.nitro"))
        .form([("path", "")])
        .await
        .assert_session_where("error", |error: String| error.contains("chair.nitro"));

    assert_eq!(fs::read_link(link)?, Path::new("missing.nitro"));
    assert_eq!(fs::read_dir(roots.furniture())?.count(), 1);
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn deleting_an_asset_alias_removes_only_the_selected_link(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AssetsView, Permission::AssetsManage]).await?;
    let roots = assets(&app);
    let badges = roots.badges();
    let alias = badges.join("sub/alias.gif");
    std::os::unix::fs::symlink("../ADM.gif", &alias)?;
    std::os::unix::fs::symlink("sub", badges.join("linked"))?;

    app.get("/assets/badges/file?path=linked%2Falias.gif")
        .acting_as(&user)
        .await
        .assert_ok();
    app.delete("/assets/badges/files")
        .acting_as(&user)
        .from("/assets/badges")
        .form([("path", "linked/alias.gif")])
        .await
        .assert_session_present("status");

    assert_eq!(fs::read(badges.join("ADM.gif"))?, GIF);
    assert_eq!(
        alias.symlink_metadata().unwrap_err().kind(),
        std::io::ErrorKind::NotFound
    );
    assert!(badges.join("linked").is_symlink());
    app.assert_database_has(
        "audit_logs",
        json!({ "action": "asset.delete", "target": "badges/linked/alias.gif" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn asset_aliases_cannot_expose_hidden_or_external_targets(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AssetsView, Permission::AssetsManage]).await?;
    let roots = assets(&app);
    let dir = roots.furniture();
    fs::create_dir(dir.join(".private"))?;
    fs::write(dir.join(".private/file.txt"), "hidden")?;
    fs::write(dir.join(".hidden.txt"), "hidden")?;
    std::os::unix::fs::symlink(".hidden.txt", dir.join("alias.txt"))?;
    std::os::unix::fs::symlink(".private", dir.join("linked"))?;
    std::os::unix::fs::symlink("../outside/secret.txt", dir.join("outside.txt"))?;

    app.get("/assets/furniture")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("entries.total", 0);
    app.get("/assets/furniture?path=linked")
        .acting_as(&user)
        .await
        .assert_not_found();

    for path in ["alias.txt", "linked/file.txt", "outside.txt"] {
        app.get(format!("/assets/furniture/file?path={path}"))
            .acting_as(&user)
            .await
            .assert_not_found();
        app.delete("/assets/furniture/files")
            .acting_as(&user)
            .form([("path", path)])
            .await
            .assert_not_found();
    }

    app.assert_database_empty("audit_logs").await;
    Ok(())
}

#[laravel::test]
async fn published_assets_are_not_group_or_world_writable(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AssetsManage]).await?;
    let roots = assets(&app);
    app.post("/assets/badges/files")
        .acting_as(&user)
        .attach("files[]", Attachment::from_data(GIF.to_vec(), "NEW.gif"))
        .form([("path", "")])
        .await
        .assert_session_present("status");
    assert_eq!(support::mode(&roots.badges().join("NEW.gif")) & 0o022, 0);
    Ok(())
}

#[laravel::test]
async fn catalogue_icons_only_serve_supported_artwork(app: Application) -> laravel::Result<()> {
    let viewer = admin_with(&[Permission::CatalogueView]).await?;
    let other = admin_with(&[]).await?;
    let roots = assets(&app);
    let icons = roots.furniture().join("icons");
    fs::create_dir(&icons)?;
    fs::write(icons.join("chair_icon.png"), GIF)?;
    let previews = roots.furniture().join("previews");
    fs::create_dir(&previews)?;
    fs::write(previews.join("block_2_icon.png"), GIF)?;
    fs::write(previews.join("icon_11.png"), GIF)?;
    fs::write(previews.join("banner.gif"), GIF)?;
    std::os::unix::fs::symlink(icons.join("chair_icon.png"), previews.join("link_icon.png"))?;
    fs::write(roots.badges().join("icon_5.png"), GIF)?;
    std::os::unix::fs::symlink(roots.badges().join("notes.txt"), icons.join("secret_icon.png"))?;
    app.swap(Assets::new(AssetsConfig {
        roots: format!(
            "Catalogue images={},Catalogue icons={},Furniture={}",
            text(&roots.badges()),
            text(&previews),
            text(&roots.furniture())
        ),
        max_upload_mb: 64,
    }));
    for (query, kind) in [
        ("kind=furni&name=chair", "image/png"),
        ("kind=furni&name=block*2", "image/png"),
        ("kind=page&name=11", "image/png"),
        ("kind=header&name=banner", "image/gif"),
        ("kind=page&name=5", "image/png"),
        ("kind=header&name=ADM", "image/gif"),
    ] {
        let path = format!("/catalogue/icons?{query}");
        app.get(&path).acting_as(&other).await.assert_forbidden();
        app.get(&path)
            .acting_as(&viewer)
            .await
            .assert_ok()
            .assert_header("content-type", kind);
    }
    for query in [
        "kind=furni&name=secret",
        "kind=furni&name=link",
        "kind=page&name=vip",
        "kind=header&name=..%2Fnotes",
        "kind=other&name=chair",
    ] {
        app.get(format!("/catalogue/icons?{query}"))
            .acting_as(&viewer)
            .await
            .assert_not_found();
    }
    Ok(())
}

#[laravel::test]
async fn bundle_previews_use_only_mapped_hotel_folders_and_authorized_icons(app: Application) -> laravel::Result<()> {
    use app::config::hotel::ContentConfig;
    use app::services::habbo_assets::HabboAssets;

    let user = admin_with(&[Permission::AssetsView]).await?;
    let dir = TempDir::new()?;
    let hotel = dir.path();
    let furniture = hotel.join("assets/furniture");
    let clothing = hotel.join("assets/figure");
    let icons = hotel.join("c_images/hof_furni/icons");
    let unrelated = hotel.join("other");
    for folder in [&furniture, &clothing, &icons, &unrelated] {
        fs::create_dir_all(folder)?;
    }
    fs::write(furniture.join("chair.hab"), "chair")?;
    fs::write(clothing.join("hat.nitro"), "hat")?;
    fs::write(unrelated.join("private.hab"), "private")?;
    app.swap(HabboAssets::new(ContentConfig {
        hotel_files: Some(text(hotel).to_owned()),
        ..Default::default()
    }));
    let roots = format!("Bundles={},Furniture={}", text(&hotel.join("assets")), text(&unrelated));
    app.swap(Assets::new(AssetsConfig {
        roots: roots.clone(),
        max_upload_mb: 64,
    }));
    app.get("/assets/furniture")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("game_folder", Value::Null);
    app.get("/assets/bundles?path=figure")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("game_folder.kind", "clothing");
    let path = "/assets/bundles?path=furniture";
    app.get(path)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("game_folder", json!({"kind":"furniture","icons":null}));
    app.swap(Assets::new(AssetsConfig {
        roots: format!("{roots},Images={}", text(&hotel.join("c_images"))),
        max_upload_mb: 64,
    }));
    app.get(path)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals(
            "game_folder",
            json!({"kind":"furniture","icons":{"root":"images","path":"hof_furni/icons"}}),
        );
    Ok(())
}

#[laravel::test]
async fn catalogue_badge_previews_only_read_badge_files(app: Application) -> laravel::Result<()> {
    let viewer = admin_with(&[Permission::CatalogueView]).await?;
    let other = admin_with(&[Permission::AssetsView]).await?;
    let roots = assets(&app);
    let previews = roots.furniture();
    fs::create_dir(previews.join("badges"))?;
    fs::write(previews.join("badges/WP010.gif"), GIF)?;
    fs::write(previews.join("badges/vip.gif"), GIF)?;
    fs::write(previews.join("badges/Football_PT.png"), GIF)?;
    fs::write(previews.join("header.gif"), GIF)?;
    std::os::unix::fs::symlink(roots.badges().join("notes.txt"), roots.badges().join("alias.gif"))?;
    std::os::unix::fs::symlink(previews.join("header.gif"), previews.join("badges/banner.gif"))?;
    app.swap(Assets::new(AssetsConfig {
        roots: format!("Badges={},Catalogue icons={}", text(&roots.badges()), text(&previews)),
        max_upload_mb: 64,
    }));
    for (code, mime) in [
        ("ADM", "image/gif"),
        ("vip", "image/png"),
        ("WP010", "image/gif"),
        ("Football_PT", "image/png"),
    ] {
        let path = format!("/catalogue/icons?kind=badge&name={code}");
        app.get(&path).acting_as(&other).await.assert_forbidden();
        app.get(&path)
            .acting_as(&viewer)
            .await
            .assert_ok()
            .assert_header("content-type", mime);
    }
    for name in [
        "alias",
        "banner",
        "header",
        "ADM.gif",
        "sub%2Finner",
        "..%2FADM",
        "not_found",
    ] {
        app.get(format!("/catalogue/icons?kind=badge&name={name}"))
            .acting_as(&viewer)
            .await
            .assert_not_found();
    }
    Ok(())
}

#[laravel::test]
async fn page_redirects_after_offer_edits_ignore_catalogue_images(app: Application) -> laravel::Result<()> {
    let owner = app::models::User::factory().super_admin().create().await?;
    let _roots = assets(&app);
    let image = app.get("/catalogue/icons?kind=badge&name=ADM").acting_as(&owner).await;
    image.assert_ok();

    let price = [
        ("credits", "1"),
        ("points", "0"),
        ("points_type", "5"),
        ("enabled", "1"),
    ];
    app.put("/catalogue/offers/18629")
        .with_cookies_from(&image)
        .acting_as(&owner)
        .from("https://alternate.example/catalogue?page_id=7")
        .header("X-Inertia", "true")
        .form(price)
        .await
        .assert_redirect_to("/catalogue")
        .assert_session_present("error");
    app.put("/catalogue/offers/18629")
        .with_cookies_from(&image)
        .acting_as(&owner)
        .from("/catalogue?page_id=7&page=2")
        .form(price)
        .await
        .assert_redirect_to("/catalogue?page_id=7&page=2");
    Ok(())
}

#[laravel::test]
async fn page_redirects_after_import_validation_ignore_background_requests(app: Application) -> laravel::Result<()> {
    let owner = app::models::User::factory().super_admin().create().await?;
    let _roots = assets(&app);
    for url in [
        "/catalogue/icons?kind=badge&name=ADM",
        "/catalogue/roles",
        "/catalogue/artwork",
        "/catalogue/furniture?q=chair",
    ] {
        let background = app.get(url).acting_as(&owner).await;
        app.post("/furniture/imports")
            .with_cookies_from(&background)
            .acting_as(&owner)
            .form([("selection", "../bad")])
            .await
            .assert_redirect_to("/furniture")
            .assert_invalid(&["selection"]);
    }
    Ok(())
}

#[laravel::test]
async fn page_redirects_after_uploads_ignore_file_previews(app: Application) -> laravel::Result<()> {
    let owner = app::models::User::factory().super_admin().create().await?;
    let roots = assets(&app);
    let file = app.get("/assets/badges/file?path=ADM.gif").acting_as(&owner).await;
    file.assert_ok();
    app.post("/assets/badges/files")
        .acting_as(&owner)
        .with_cookies_from(&file)
        .attach("files[]", Attachment::from_data(GIF.to_vec(), "NEW.gif"))
        .form([("path", "")])
        .await
        .assert_redirect_to("/assets/badges")
        .assert_session_present("status");
    assert_eq!(fs::read(roots.badges().join("NEW.gif"))?, GIF);
    Ok(())
}
