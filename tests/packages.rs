//! The safe package rules, shown on the theme and client plugin uploads.

mod support;

use std::fs;
use std::io::Write as _;

use app::support::permissions::Permission;
use laravel::http::client::Attachment;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::*;

const MB: usize = 1024 * 1024;

/// Allowed to upload any theme, so a refusal comes only from the rule under test.
async fn uploader() -> laravel::Result<app::models::User> {
    admin_with(&[
        Permission::ThemesView,
        Permission::ThemesManage,
        Permission::PluginsView,
        Permission::PluginsInstall,
    ])
    .await
}

fn forest_manifest() -> Vec<u8> {
    theme_json("forest", "Forest", "1.0.0")
}

/// A valid theme package `forest` with extra entries.
fn forest(extra: &[(&str, &[u8])]) -> Vec<u8> {
    let manifest = forest_manifest();
    let mut files: Vec<(&str, &[u8])> = vec![("theme.json", &manifest), ("styles/main.css", CSS)];
    files.extend_from_slice(extra);

    zip(&files)
}

/// A theme package with this manifest and the usual files.
fn theme_with(manifest: Value) -> Vec<u8> {
    let manifest = manifest.to_string();

    zip(&[
        ("theme.json", manifest.as_bytes()),
        ("styles/main.css", CSS),
        ("img/button.png", PNG),
        ("theme.js", JS),
    ])
}

fn plugin_with(manifest: Value) -> Vec<u8> {
    let manifest = manifest.to_string();

    zip(&[
        ("plugin.json", manifest.as_bytes()),
        ("index.js", JS),
        ("style.css", CSS),
        ("texts/en.json", b"{}"),
    ])
}

fn theme_id(id: Value) -> Value {
    json!({ "id": id, "contract": "1.1", "name": "Forest", "version": "1.0.0", "styles": ["styles/main.css"] })
}

fn plugin_id(id: Value) -> Value {
    json!({ "id": id, "api": "1.3", "name": "Radio", "version": "1.0.0", "entry": "index.js" })
}

fn many_styles(count: usize) -> Vec<u8> {
    let manifest = forest_manifest();
    let names: Vec<String> = (0..count).map(|number| format!("styles/f{number:04}.css")).collect();
    let mut files: Vec<(&str, &[u8])> = vec![("theme.json", &manifest), ("styles/main.css", CSS)];
    files.extend(names.iter().map(|name| (name.as_str(), b"a{}".as_slice())));

    zip(&files)
}

#[laravel::test]
async fn entries_with_unsafe_paths_are_refused(app: Application) -> laravel::Result<()> {
    let user = uploader().await?;
    let hotel = hotel(&app);
    let deep = "a/b/c/d/e/f/g/h/i/j.css";
    let long = format!("{}/{}.css", "a".repeat(120), "b".repeat(120));

    for (name, message) in [
        ("../evil.css", "../evil.css"),
        ("styles/../../evil.css", "styles/../../evil.css"),
        ("/abs.css", "/abs.css"),
        ("styles\\evil.css", "styles\\evil.css"),
        ("./styles/x.css", "./styles/x.css"),
        ("styles/.hidden.css", ".hidden.css"),
        (".hidden/x.css", ".hidden/x.css"),
        (".htaccess", ".htaccess"),
        ("bad\u{7}.css", ""),
        (deep, deep),
        (long.as_str(), ""),
        ("my file.css", "my file.css"),
        ("café.css", "café.css"),
        ("a:b.css", "a:b.css"),
    ] {
        assert_refused(
            &app,
            &hotel,
            &user,
            THEMES,
            name,
            forest(&[(name, CSS)]),
            "forest.zip",
            message,
        )
        .await;
    }

    Ok(())
}

#[laravel::test]
async fn files_with_a_type_the_kind_does_not_allow_are_refused(app: Application) -> laravel::Result<()> {
    let user = uploader().await?;
    let hotel = hotel(&app);

    for name in [
        "run.php",
        "page.html",
        "noextension",
        "tool.exe",
        "lib.dll",
        "sound.mp3",
        "x.css.php",
    ] {
        assert_refused(
            &app,
            &hotel,
            &user,
            THEMES,
            name,
            forest(&[(name, b"x")]),
            "forest.zip",
            name,
        )
        .await;
    }

    let manifest = plugin_json("radio", "Radio", "1.0.0");
    for name in ["run.php", "page.html", "server.dll", "tool.exe"] {
        let package = zip(&[
            ("plugin.json", &manifest),
            ("index.js", JS),
            ("style.css", CSS),
            ("texts/en.json", b"{}"),
            (name, b"x"),
        ]);
        assert_refused(&app, &hotel, &user, CLIENT_PLUGINS, name, package, "radio.zip", name).await;
    }

    upload(
        &app,
        "/themes",
        "/themes",
        &user,
        forest(&[("fonts/Pixel.WOFF2", b"wOF2"), ("README.md", b"#")]),
        "forest.zip",
        false,
    )
    .await
    .assert_valid(&["package"]);
    assert!(hotel.themes().join("forest").join("fonts").join("Pixel.WOFF2").exists());

    Ok(())
}

#[laravel::test]
async fn links_special_files_and_encrypted_entries_are_refused(app: Application) -> laravel::Result<()> {
    let user = uploader().await?;
    let hotel = hotel(&app);
    let manifest = forest_manifest();
    let base: [(&str, &[u8]); 2] = [("theme.json", &manifest), ("styles/main.css", CSS)];

    assert_refused(
        &app,
        &hotel,
        &user,
        THEMES,
        "symlink",
        zip_with_symlink(&base, "styles/link.css", "/etc/passwd"),
        "forest.zip",
        "styles/link.css",
    )
    .await;
    assert_refused(
        &app,
        &hotel,
        &user,
        THEMES,
        "fifo",
        with_unix_mode(forest(&[("styles/pipe.css", CSS)]), "styles/pipe.css", 0o010644),
        "forest.zip",
        "styles/pipe.css",
    )
    .await;
    assert_refused(
        &app,
        &hotel,
        &user,
        THEMES,
        "encrypted",
        with_encrypted_flag(forest(&[("styles/secret.css", CSS)]), "styles/secret.css"),
        "forest.zip",
        "",
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn duplicate_paths_that_differ_only_in_case_are_refused(app: Application) -> laravel::Result<()> {
    let user = uploader().await?;
    let hotel = hotel(&app);

    assert_refused(
        &app,
        &hotel,
        &user,
        THEMES,
        "case duplicate",
        forest(&[("styles/MAIN.css", CSS)]),
        "forest.zip",
        "",
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn a_package_may_have_2000_entries_but_not_more(app: Application) -> laravel::Result<()> {
    let user = uploader().await?;
    let hotel = hotel(&app);

    assert_refused(
        &app,
        &hotel,
        &user,
        THEMES,
        "2001 entries",
        many_styles(1999),
        "forest.zip",
        "",
    )
    .await;

    upload(
        &app,
        "/themes",
        "/themes",
        &user,
        many_styles(1998),
        "forest.zip",
        false,
    )
    .await
    .assert_valid(&["package"]);
    assert!(hotel.themes().join("forest").join("styles").join("f1997.css").exists());

    Ok(())
}

#[laravel::test]
async fn an_upload_larger_than_the_upload_limit_is_refused(app: Application) -> laravel::Result<()> {
    let user = uploader().await?;
    let hotel = hotel_with(&app, |config| config.max_upload_mb = 1);
    let manifest = forest_manifest();
    let padding = vec![7u8; MB + 64 * 1024];
    let stored = |size: usize| {
        zip_with(|zip| {
            zip.start_file("theme.json", options()).expect("entry");
            zip.write_all(&manifest).expect("bytes");
            zip.start_file("styles/main.css", options()).expect("entry");
            zip.write_all(CSS).expect("bytes");
            zip.start_file(
                "img/pad.png",
                options().compression_method(zip::CompressionMethod::Stored),
            )
            .expect("entry");
            zip.write_all(&padding[..size]).expect("bytes");
        })
    };

    assert_refused(
        &app,
        &hotel,
        &user,
        THEMES,
        "upload limit",
        stored(padding.len()),
        "forest.zip",
        "",
    )
    .await;

    upload(&app, "/themes", "/themes", &user, stored(MB / 2), "forest.zip", false)
        .await
        .assert_valid(&["package"]);

    Ok(())
}

#[laravel::test]
async fn a_file_larger_than_the_file_limit_is_refused_by_its_real_bytes(app: Application) -> laravel::Result<()> {
    let user = uploader().await?;
    let hotel = hotel_with(&app, |config| config.max_file_mb = 1);
    let zeros = vec![0u8; 2 * MB];

    assert_refused(
        &app,
        &hotel,
        &user,
        THEMES,
        "one byte over",
        forest(&[("img/big.png", &zeros[..MB + 1])]),
        "forest.zip",
        "img/big.png",
    )
    .await;
    assert_refused(
        &app,
        &hotel,
        &user,
        THEMES,
        "declared size is false",
        with_declared_size(forest(&[("img/big.png", &zeros)]), "img/big.png", 10),
        "forest.zip",
        "",
    )
    .await;

    upload(
        &app,
        "/themes",
        "/themes",
        &user,
        forest(&[("img/big.png", &zeros[..MB])]),
        "forest.zip",
        false,
    )
    .await
    .assert_valid(&["package"]);
    assert_eq!(
        fs::metadata(hotel.themes().join("forest").join("img").join("big.png"))?.len(),
        MB as u64
    );

    Ok(())
}

#[laravel::test]
async fn a_package_larger_than_the_unpacked_limit_is_refused(app: Application) -> laravel::Result<()> {
    let user = uploader().await?;
    let hotel = hotel_with(&app, |config| config.max_unpacked_mb = 1);
    let zeros = vec![0u8; 600 * 1024];

    assert_refused(
        &app,
        &hotel,
        &user,
        THEMES,
        "total",
        forest(&[("img/one.png", &zeros), ("img/two.png", &zeros)]),
        "forest.zip",
        "",
    )
    .await;

    upload(
        &app,
        "/themes",
        "/themes",
        &user,
        forest(&[("img/one.png", &zeros)]),
        "forest.zip",
        false,
    )
    .await
    .assert_valid(&["package"]);

    Ok(())
}

#[laravel::test]
async fn a_missing_or_invalid_manifest_is_refused(app: Application) -> laravel::Result<()> {
    let user = uploader().await?;
    let hotel = hotel(&app);
    let huge = json!({ "id": "forest", "contract": "1.1", "values": { "--habbo-blue": "a".repeat(MB) } }).to_string();

    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("no manifest", zip(&[("styles/main.css", CSS)])),
        (
            "manifest in a sub folder",
            zip(&[("a/theme.json", &forest_manifest()), ("b/main.css", CSS)]),
        ),
        (
            "plugin manifest in a theme",
            zip(&[
                ("plugin.json", &plugin_json("radio", "Radio", "1.0.0")),
                ("index.js", JS),
            ]),
        ),
        (
            "not json",
            zip(&[("theme.json", b"{ not json"), ("styles/main.css", CSS)]),
        ),
        ("not an object", zip(&[("theme.json", b"[]"), ("styles/main.css", CSS)])),
        (
            "larger than 1 MB",
            zip(&[("theme.json", huge.as_bytes()), ("styles/main.css", CSS)]),
        ),
    ];
    for (case, package) in cases {
        assert_refused(&app, &hotel, &user, THEMES, case, package, "forest.zip", "theme.json").await;
    }

    assert_refused(
        &app,
        &hotel,
        &user,
        CLIENT_PLUGINS,
        "no plugin manifest",
        zip(&[("index.js", JS), ("theme.json", &forest_manifest())]),
        "radio.zip",
        "plugin.json",
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn a_manifest_with_a_bad_or_reserved_id_is_refused(app: Application) -> laravel::Result<()> {
    let user = uploader().await?;
    let hotel = hotel(&app);
    let too_long = "a".repeat(25);

    for id in [
        json!("Forest"),
        json!("forest_x"),
        json!("-forest"),
        json!("forest-"),
        json!("for--est"),
        json!("1forest"),
        json!("../forest"),
        json!(too_long),
        json!(""),
        json!(42),
        Value::Null,
        json!("admin"),
        json!("core"),
        json!("plus"),
        json!("system"),
        json!("volt"),
    ] {
        let case = format!("theme id {id}");
        assert_refused(
            &app,
            &hotel,
            &user,
            THEMES,
            &case,
            theme_with(theme_id(id)),
            "forest.zip",
            "",
        )
        .await;
    }

    for id in [
        json!("pet-shop"),
        json!("Petshop"),
        json!("ab"),
        json!("1radio"),
        json!(too_long),
        json!("admin"),
        json!("core"),
        json!("plus"),
        json!("system"),
        json!("volt"),
    ] {
        let case = format!("plugin id {id}");
        assert_refused(
            &app,
            &hotel,
            &user,
            CLIENT_PLUGINS,
            &case,
            plugin_with(plugin_id(id)),
            "radio.zip",
            "",
        )
        .await;
    }

    upload(
        &app,
        "/themes",
        "/themes",
        &user,
        theme_with(theme_id(json!("deep-forest-2"))),
        "forest.zip",
        false,
    )
    .await
    .assert_valid(&["package"]);
    assert!(hotel.themes().join("deep-forest-2").join("theme.json").exists());

    Ok(())
}

#[laravel::test]
async fn a_manifest_with_a_long_name_or_version_is_refused(app: Application) -> laravel::Result<()> {
    let user = uploader().await?;
    let hotel = hotel(&app);

    for (case, manifest) in [
        (
            "name",
            json!({ "id": "forest", "contract": "1.1", "name": "n".repeat(65) }),
        ),
        (
            "version",
            json!({ "id": "forest", "contract": "1.1", "version": "1".repeat(33) }),
        ),
    ] {
        assert_refused(
            &app,
            &hotel,
            &user,
            THEMES,
            case,
            theme_with(manifest),
            "forest.zip",
            "",
        )
        .await;
    }

    upload(
        &app,
        "/themes",
        "/themes",
        &user,
        theme_with(json!({ "id": "forest", "contract": "1.1", "name": "n".repeat(64), "version": "1".repeat(32) })),
        "forest.zip",
        false,
    )
    .await
    .assert_valid(&["package"]);

    Ok(())
}

#[laravel::test]
async fn manifest_paths_must_name_files_in_the_package(app: Application) -> laravel::Result<()> {
    let user = uploader().await?;
    let hotel = hotel(&app);
    let theme = |extra: Value| {
        let mut manifest = json!({ "id": "forest", "contract": "1.1" });
        manifest
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        theme_with(manifest)
    };

    for (case, package, message) in [
        ("entry leaves", theme(json!({ "entry": "../evil.js" })), "../evil.js"),
        ("entry missing", theme(json!({ "entry": "missing.js" })), "missing.js"),
        (
            "entry absolute",
            theme(json!({ "entry": "/etc/passwd" })),
            "/etc/passwd",
        ),
        (
            "style leaves",
            theme(json!({ "styles": ["../../evil.css"] })),
            "../../evil.css",
        ),
        (
            "style missing",
            theme(json!({ "styles": ["styles/missing.css"] })),
            "styles/missing.css",
        ),
        (
            "style backslash",
            theme(json!({ "styles": ["styles\\main.css"] })),
            "styles\\main.css",
        ),
        (
            "image missing",
            theme(json!({ "images": { "button": "img/missing.png" } })),
            "img/missing.png",
        ),
        (
            "image leaves",
            theme(json!({ "images": { "button": { "file": "../x.png" } } })),
            "../x.png",
        ),
    ] {
        assert_refused(&app, &hotel, &user, THEMES, case, package, "forest.zip", message).await;
    }

    let plugin = |extra: Value| {
        let mut manifest = json!({ "id": "radio", "api": "1.3", "entry": "index.js" });
        manifest
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        plugin_with(manifest)
    };
    for (case, package, message) in [
        (
            "text leaves",
            plugin(json!({ "texts": { "en": "../en.json" } })),
            "../en.json",
        ),
        (
            "text missing",
            plugin(json!({ "texts": { "en": "texts/nl.json" } })),
            "texts/nl.json",
        ),
        ("plugin entry missing", plugin(json!({ "entry": "main.js" })), "main.js"),
        (
            "plugin style leaves",
            plugin(json!({ "styles": ["/style.css"] })),
            "/style.css",
        ),
    ] {
        assert_refused(&app, &hotel, &user, CLIENT_PLUGINS, case, package, "radio.zip", message).await;
    }

    upload(
        &app,
        "/themes",
        "/themes",
        &user,
        theme(json!({
            "entry": "theme.js",
            "styles": ["styles/main.css"],
            "images": { "button": "img/button.png", "button.black": { "file": "img/button.png", "slice": [3, 3, 3, 3] } },
        })),
        "forest.zip",
        false,
    )
    .await
    .assert_valid(&["package"]);

    Ok(())
}

#[laravel::test]
async fn a_package_in_one_top_folder_is_unpacked_without_that_folder(app: Application) -> laravel::Result<()> {
    let user = uploader().await?;
    let hotel = hotel(&app);
    let manifest = forest_manifest();

    upload(
        &app,
        "/themes",
        "/themes",
        &user,
        zip(&[
            ("forest-main/theme.json", &manifest),
            ("forest-main/styles/main.css", CSS),
        ]),
        "forest-main.zip",
        false,
    )
    .await
    .assert_redirect_to("/themes")
    .assert_valid(&["package"]);

    let forest = hotel.themes().join("forest");
    assert_eq!(fs::read(forest.join("theme.json"))?, manifest);
    assert_eq!(fs::read(forest.join("styles").join("main.css"))?, CSS);
    assert!(!forest.join("forest-main").exists());

    Ok(())
}

#[laravel::test]
async fn mac_and_windows_extra_files_are_skipped(app: Application) -> laravel::Result<()> {
    let user = uploader().await?;
    let hotel = hotel(&app);
    let manifest = forest_manifest();

    upload(
        &app,
        "/themes",
        "/themes",
        &user,
        zip(&[
            ("forest/theme.json", &manifest),
            ("forest/styles/main.css", CSS),
            ("forest/.DS_Store", b"mac"),
            ("forest/styles/Thumbs.db", b"windows"),
            ("__MACOSX/forest/._theme.json", b"mac"),
            ("__MACOSX/forest/styles/._main.css", b"mac"),
        ]),
        "forest.zip",
        false,
    )
    .await
    .assert_redirect_to("/themes")
    .assert_valid(&["package"]);

    let forest = hotel.themes().join("forest");
    assert_eq!(fs::read(forest.join("theme.json"))?, manifest);
    assert!(!forest.join(".DS_Store").exists());
    assert!(!forest.join("styles").join("Thumbs.db").exists());
    assert!(!forest.join("__MACOSX").exists());
    assert!(!hotel.themes().join("__MACOSX").exists());

    Ok(())
}

#[laravel::test]
async fn something_that_is_not_a_zip_is_refused(app: Application) -> laravel::Result<()> {
    let user = uploader().await?;
    let hotel = hotel(&app);

    assert_refused(&app, &hotel, &user, THEMES, "text", b"hello".to_vec(), "forest.zip", "").await;
    assert_refused(&app, &hotel, &user, THEMES, "dll", DLL.to_vec(), "forest.dll", "").await;
    assert_refused(
        &app,
        &hotel,
        &user,
        CLIENT_PLUGINS,
        "text",
        b"hello".to_vec(),
        "radio.zip",
        "",
    )
    .await;

    app.post("/themes")
        .acting_as(&user)
        .from("/themes")
        .form([("replace", "0")])
        .await
        .assert_redirect_back_with_errors(&["package"]);
    app.post("/client-plugins")
        .acting_as(&user)
        .from("/plugins")
        .attach("other", Attachment::from_data(forest(&[]), "forest.zip"))
        .form([("replace", "0")])
        .await
        .assert_redirect_back_with_errors(&["package"]);

    Ok(())
}

#[laravel::test]
async fn every_package_route_needs_a_login(app: Application) -> laravel::Result<()> {
    let _hotel = hotel(&app);

    app.get("/themes").await.assert_redirect_to("/login");
    app.post("/themes").await.assert_redirect_to("/login");
    app.put("/themes/settings").await.assert_redirect_to("/login");
    app.delete("/themes/ocean").await.assert_redirect_to("/login");
    app.post("/client-plugins").await.assert_redirect_to("/login");
    app.put("/client-plugins/petshop")
        .form([("enabled", "1")])
        .await
        .assert_redirect_to("/login");
    app.delete("/client-plugins/petshop").await.assert_redirect_to("/login");
    app.post("/plugins").await.assert_redirect_to("/login");
    app.delete("/plugins/wired").await.assert_redirect_to("/login");

    Ok(())
}
