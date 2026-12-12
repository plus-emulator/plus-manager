mod support;

use std::fs;
use std::time::{Duration, SystemTime};

use app::support::permissions::Permission;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::*;

fn manager() -> [Permission; 2] {
    [Permission::ThemesView, Permission::ThemesManage]
}

#[laravel::test]
async fn the_themes_page_lists_each_theme_folder(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ThemesView]).await?;
    let hotel = hotel(&app);

    let response = app.get("/themes").acting_as(&user).await;
    response
        .assert_ok()
        .assert_inertia()
        .component("Themes/Index")
        .equals("configured", true)
        .equals("standard", true)
        .equals("settings_error", Value::Null)
        .has_count("themes", 3)
        .scope("themes.0", |theme| {
            theme
                .equals("id", "broken")
                .satisfies("problem", |problem: String| !problem.is_empty())
                .equals("active", false)
                .equals("choice", false)
                .etc()
        })
        .scope("themes.1", |theme| {
            theme
                .equals("id", "lagoon")
                .equals("name", "Lagoon")
                .equals("version", "2.0.0")
                .equals("authors", json!([]))
                .equals("size", folder_size(&hotel.themes().join("lagoon")))
                .equals("has_code", true)
                .satisfies("changed", |changed: u64| changed > 0)
                .equals("active", false)
                .equals("choice", false)
                .equals("problem", Value::Null)
        })
        .scope("themes.2", |theme| {
            theme
                .equals("id", "ocean")
                .equals("name", "Ocean")
                .equals("version", "1.0.0")
                .equals("authors", json!(["Mia"]))
                .equals("size", folder_size(&hotel.themes().join("ocean")))
                .equals("has_code", false)
                .satisfies("changed", |changed: u64| changed > 0)
                .equals("active", true)
                .equals("choice", true)
                .equals("problem", Value::Null)
        });

    Ok(())
}

#[laravel::test]
async fn the_themes_page_shows_the_standard_flag_from_the_settings(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ThemesView]).await?;
    let hotel = hotel(&app);
    fs::write(
        hotel.ui_config(),
        UI_CONFIG.replace("\"theme.standard\": true", "\"theme.standard\": false"),
    )?;

    app.get("/themes")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("standard", false);

    Ok(())
}

#[laravel::test]
async fn the_themes_page_says_when_no_client_folder_is_set(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ThemesView]).await?;
    let _hotel = hotel_with(&app, |config| config.client_path = None);

    app.get("/themes")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Themes/Index")
        .equals("configured", false)
        .equals("themes", json!([]));

    Ok(())
}

#[laravel::test]
async fn the_themes_page_shows_why_the_settings_cannot_be_read(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ThemesView]).await?;
    let hotel = hotel(&app);

    for broken in [None, Some("{ not json"), Some("[]")] {
        match broken {
            Some(content) => fs::write(hotel.ui_config(), content)?,
            None => fs::remove_file(hotel.ui_config())?,
        }

        app.get("/themes")
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("configured", true)
            .has_count("themes", 3)
            .satisfies("settings_error", |error: String| error.contains(UNREADABLE));
    }

    Ok(())
}

#[laravel::test]
async fn an_uploaded_theme_lands_in_its_folder_and_is_not_offered_yet(app: Application) -> laravel::Result<()> {
    let user = admin_with(&manager()).await?;
    let hotel = hotel(&app);
    let package = zip_with(|zip| {
        zip.add_directory("styles/", options()).expect("folder");
        zip.start_file("theme.json", options()).expect("entry");
        std::io::Write::write_all(zip, &theme_json("forest", "Forest", "1.2.0")).expect("bytes");
        zip.start_file("styles/main.css", options().unix_permissions(0o755))
            .expect("entry");
        std::io::Write::write_all(zip, CSS).expect("bytes");
        zip.start_file("img/button.png", options()).expect("entry");
        std::io::Write::write_all(zip, PNG).expect("bytes");
    });

    upload(&app, "/themes", "/themes", &user, package, "forest.zip", false)
        .await
        .assert_redirect_to("/themes")
        .assert_valid(&["package"])
        .assert_session_present("status")
        .assert_session_missing("error");

    let forest = hotel.themes().join("forest");
    assert_eq!(
        fs::read(forest.join("theme.json"))?,
        theme_json("forest", "Forest", "1.2.0")
    );
    assert_eq!(fs::read(forest.join("styles").join("main.css"))?, CSS);
    assert_eq!(fs::read(forest.join("img").join("button.png"))?, PNG);
    assert_eq!(mode(&forest), 0o755);
    assert_eq!(mode(&forest.join("styles")), 0o755);
    assert_eq!(mode(&forest.join("styles").join("main.css")), 0o644);
    assert_eq!(mode(&forest.join("theme.json")), 0o644);

    assert_eq!(
        hotel.read_ui_config(),
        UI_CONFIG,
        "a new theme is not put into theme.choices"
    );
    assert!(hotel.backups_of("themes").is_empty());
    assert!(
        !fs::read_dir(hotel.themes())?.any(|entry| entry
            .map(|entry| entry.file_name().to_string_lossy().starts_with(".incoming-"))
            .unwrap_or(false)),
        "no .incoming- folder is left"
    );

    app.assert_database_has(
        "audit_logs",
        json!({ "user_id": user.id, "action": "theme.upload", "target": "forest 1.2.0" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn replacing_a_theme_needs_the_replace_flag(app: Application) -> laravel::Result<()> {
    let user = admin_with(&manager()).await?;
    let hotel = hotel(&app);
    let before = hotel.snapshot();

    upload(
        &app,
        "/themes",
        "/themes",
        &user,
        theme_zip("ocean", "Ocean", "1.1.0"),
        "ocean.zip",
        false,
    )
    .await
    .assert_redirect_to("/themes")
    .assert_invalid_messages(&[("package", ALREADY_INSTALLED)]);

    assert_eq!(hotel.snapshot(), before, "nothing changes");
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn a_replaced_theme_keeps_a_backup_and_its_settings(app: Application) -> laravel::Result<()> {
    let user = admin_with(&manager()).await?;
    let hotel = hotel(&app);

    upload(
        &app,
        "/themes",
        "/themes",
        &user,
        theme_zip("ocean", "Ocean", "1.1.0"),
        "ocean.zip",
        true,
    )
    .await
    .assert_redirect_to("/themes")
    .assert_valid(&["package"])
    .assert_session_present("status");

    let ocean = hotel.themes().join("ocean");
    assert_eq!(
        fs::read(ocean.join("theme.json"))?,
        theme_json("ocean", "Ocean", "1.1.0")
    );
    assert!(!ocean.join("old-only.css").exists(), "the old files are gone");
    assert_eq!(hotel.read_ui_config(), UI_CONFIG, "the settings stay as they are");

    assert_eq!(hotel.backups_of("themes").len(), 1);
    assert!(hotel.backup_holds("themes", "ocean", "theme.json", &theme_json("ocean", "Ocean", "1.0.0")));
    assert!(hotel.backup_holds("themes", "ocean", "old-only.css", CSS));

    app.assert_database_has(
        "audit_logs",
        json!({ "user_id": user.id, "action": "theme.upload", "target": "ocean 1.1.0" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn only_the_five_newest_backups_of_a_theme_are_kept(app: Application) -> laravel::Result<()> {
    let user = admin_with(&manager()).await?;
    let hotel = hotel(&app);

    for minor in 1..=6 {
        let version = format!("1.{minor}.0");
        upload(
            &app,
            "/themes",
            "/themes",
            &user,
            theme_zip("ocean", "Ocean", &version),
            "ocean.zip",
            true,
        )
        .await
        .assert_valid(&["package"]);
    }

    assert_eq!(hotel.backups_of("themes").len(), 5);
    assert!(
        !hotel.backup_holds("themes", "ocean", "theme.json", &theme_json("ocean", "Ocean", "1.0.0")),
        "the oldest backup is gone"
    );
    assert!(hotel.backup_holds("themes", "ocean", "theme.json", &theme_json("ocean", "Ocean", "1.5.0")));

    Ok(())
}

#[laravel::test]
async fn a_theme_with_code_or_svg_needs_the_plugin_install_permission(app: Application) -> laravel::Result<()> {
    let themes_only = admin_with(&manager()).await?;
    let installer = admin_with(&[Permission::ThemesManage, Permission::PluginsInstall]).await?;
    let hotel = hotel(&app);
    let manifest = theme_json("forest", "Forest", "1.0.0");

    let files = ["code.js", "code.mjs", "code.js.map", "icon.svg", "ICON.SVG"];
    let package = |file: &str| zip(&[("theme.json", &manifest), ("styles/main.css", CSS), (file, b"x")]);

    for file in files {
        assert_refused(
            &app,
            &hotel,
            &themes_only,
            THEMES,
            file,
            package(file),
            "forest.zip",
            THEME_HAS_CODE,
        )
        .await;
    }

    for file in files {
        upload(
            &app,
            "/themes",
            "/themes",
            &installer,
            package(file),
            "forest.zip",
            true,
        )
        .await
        .assert_valid(&["package"])
        .assert_session_present("status");
        assert_eq!(fs::read(hotel.themes().join("forest").join(file))?, b"x");
    }

    Ok(())
}

#[laravel::test]
async fn a_theme_with_an_entry_needs_the_plugin_install_permission(app: Application) -> laravel::Result<()> {
    let themes_only = admin_with(&manager()).await?;
    let hotel = hotel(&app);
    let manifest = json!({ "id": "forest", "contract": "1.1", "entry": "theme.css" }).to_string();

    assert_refused(
        &app,
        &hotel,
        &themes_only,
        THEMES,
        "entry",
        zip(&[("theme.json", manifest.as_bytes()), ("theme.css", CSS)]),
        "forest.zip",
        THEME_HAS_CODE,
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn old_incoming_folders_are_removed_when_an_upload_starts(app: Application) -> laravel::Result<()> {
    let user = admin_with(&manager()).await?;
    let hotel = hotel(&app);
    let old = hotel.themes().join(".incoming-old");
    let fresh = hotel.themes().join(".incoming-fresh");
    write(&old.join("theme.json"), b"{}");
    write(&fresh.join("theme.json"), b"{}");
    fs::File::open(&old)?.set_modified(SystemTime::now() - Duration::from_secs(2 * 60 * 60))?;

    upload(
        &app,
        "/themes",
        "/themes",
        &user,
        theme_zip("forest", "Forest", "1.0.0"),
        "forest.zip",
        false,
    )
    .await
    .assert_valid(&["package"]);

    assert!(!old.exists(), "a folder older than one hour is removed");
    assert!(fresh.exists(), "a folder of a running upload stays");

    Ok(())
}

#[laravel::test]
async fn saving_the_theme_settings_changes_only_the_theme_keys(app: Application) -> laravel::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let user = admin_with(&manager()).await?;
    let hotel = hotel(&app);
    fs::set_permissions(hotel.ui_config(), fs::Permissions::from_mode(0o640))?;

    app.put("/themes/settings")
        .acting_as(&user)
        .from("/themes")
        .form([
            ("active", "lagoon"),
            ("choices[]", "lagoon"),
            ("choices[]", "ocean"),
            ("standard", "0"),
        ])
        .await
        .assert_redirect_to("/themes")
        .assert_valid(&["active", "choices", "standard"])
        .assert_session_present("status")
        .assert_session_missing("error");

    let expected = UI_CONFIG
        .replace("\"theme.active\": \"ocean\"", "\"theme.active\": \"lagoon\"")
        .replace(
            "\"theme.choices\": [\n        \"ocean\"\n    ]",
            "\"theme.choices\": [\n        \"lagoon\",\n        \"ocean\"\n    ]",
        )
        .replace("\"theme.standard\": true", "\"theme.standard\": false");
    assert_eq!(hotel.read_ui_config(), expected);
    assert_eq!(mode(&hotel.ui_config()), 0o640, "the file mode is kept");

    let backups = hotel.backups_of("ui-config");
    assert_eq!(backups.len(), 1);
    assert!(backups[0].starts_with("ui-config-") && backups[0].ends_with(".json"));
    assert_eq!(
        fs::read_to_string(hotel.backups().join("ui-config").join(&backups[0]))?,
        UI_CONFIG
    );

    app.assert_database_has("audit_logs", json!({ "user_id": user.id, "action": "theme.settings" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn the_theme_settings_can_go_back_to_the_standard_look(app: Application) -> laravel::Result<()> {
    let user = admin_with(&manager()).await?;
    let hotel = hotel(&app);

    app.put("/themes/settings")
        .acting_as(&user)
        .from("/themes")
        .form([("active", ""), ("standard", "1")])
        .await
        .assert_redirect_to("/themes")
        .assert_valid(&["active", "choices", "standard"]);

    let expected = UI_CONFIG
        .replace("\"theme.active\": \"ocean\"", "\"theme.active\": \"\"")
        .replace(
            "\"theme.choices\": [\n        \"ocean\"\n    ]",
            "\"theme.choices\": []",
        );
    assert_eq!(hotel.read_ui_config(), expected);

    Ok(())
}

#[laravel::test]
async fn a_missing_theme_key_is_added_at_the_end(app: Application) -> laravel::Result<()> {
    let user = admin_with(&manager()).await?;
    let hotel = hotel(&app);
    let without = UI_CONFIG.replace("    \"theme.standard\": true,\n", "");
    fs::write(hotel.ui_config(), &without)?;

    app.put("/themes/settings")
        .acting_as(&user)
        .from("/themes")
        .form([("active", "ocean"), ("choices[]", "ocean"), ("standard", "0")])
        .await
        .assert_valid(&["active", "choices", "standard"]);

    let expected = without.replace(
        "    \"zz.last\": 7\n}",
        "    \"zz.last\": 7,\n    \"theme.standard\": false\n}",
    );
    assert_eq!(hotel.read_ui_config(), expected);

    Ok(())
}

#[laravel::test]
async fn the_settings_file_from_the_settings_is_used(app: Application) -> laravel::Result<()> {
    let user = admin_with(&manager()).await?;
    let mut custom = None;
    let hotel = hotel_with(&app, |config| {
        let path = std::path::Path::new(config.client_path.as_deref().unwrap())
            .parent()
            .unwrap()
            .join("served")
            .join("ui.json");
        config.client_ui_config = Some(text(&path));
        custom = Some(path);
    });
    let custom = custom.unwrap();
    write(&custom, UI_CONFIG.as_bytes());
    fs::remove_file(hotel.ui_config())?;

    app.put("/themes/settings")
        .acting_as(&user)
        .from("/themes")
        .form([("active", ""), ("choices[]", "ocean"), ("standard", "1")])
        .await
        .assert_valid(&["active", "choices", "standard"]);

    assert!(fs::read_to_string(&custom)?.contains("\"theme.active\": \"\""));
    assert!(!hotel.ui_config().exists());

    Ok(())
}

#[laravel::test]
async fn theme_settings_must_name_installed_valid_themes(app: Application) -> laravel::Result<()> {
    let user = admin_with(&manager()).await?;
    let hotel = hotel(&app);

    let cases: [(&[(&str, &str)], &str); 7] = [
        (&[("active", "missing"), ("standard", "1")], "active"),
        (&[("active", "broken"), ("standard", "1")], "active"),
        (&[("active", "../ocean"), ("standard", "1")], "active"),
        (
            &[("active", ""), ("choices[]", "missing"), ("standard", "1")],
            "choices",
        ),
        (
            &[
                ("active", ""),
                ("choices[]", "ocean"),
                ("choices[]", "broken"),
                ("standard", "1"),
            ],
            "choices",
        ),
        (&[("active", ""), ("standard", "0")], "choices"),
        (&[("active", ""), ("choices[]", "ocean")], "standard"),
    ];
    for (form, field) in cases {
        println!("case: {form:?}");
        app.put("/themes/settings")
            .acting_as(&user)
            .from("/themes")
            .form(form.to_vec())
            .await
            .assert_redirect_back_with_errors(&[field]);
    }

    assert_eq!(hotel.read_ui_config(), UI_CONFIG);
    assert!(hotel.backups_of("ui-config").is_empty());
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn theme_settings_are_refused_when_the_settings_file_cannot_be_read(app: Application) -> laravel::Result<()> {
    let user = admin_with(&manager()).await?;
    let hotel = hotel(&app);

    for broken in [None, Some("{ \"theme.active\": "), Some("[\"theme.active\"]")] {
        match broken {
            Some(content) => fs::write(hotel.ui_config(), content)?,
            None => fs::remove_file(hotel.ui_config())?,
        }

        app.put("/themes/settings")
            .acting_as(&user)
            .from("/themes")
            .form([("active", "ocean"), ("choices[]", "ocean"), ("standard", "1")])
            .await
            .assert_redirect_to("/themes")
            .assert_session_where("error", |error: String| error.contains(UNREADABLE))
            .assert_session_missing("status");

        match broken {
            Some(content) => assert_eq!(fs::read_to_string(hotel.ui_config())?, content),
            None => assert!(!hotel.ui_config().exists()),
        }
    }

    assert!(hotel.backups_of("ui-config").is_empty());
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn deleting_a_theme_cleans_the_settings_and_keeps_a_backup(app: Application) -> laravel::Result<()> {
    let user = admin_with(&manager()).await?;
    let hotel = hotel(&app);

    app.delete("/themes/ocean")
        .acting_as(&user)
        .from("/themes")
        .await
        .assert_redirect_to("/themes")
        .assert_session_present("status")
        .assert_session_missing("error");

    assert!(!hotel.themes().join("ocean").exists());
    assert!(hotel.backup_holds("themes", "ocean", "theme.json", &theme_json("ocean", "Ocean", "1.0.0")));

    let expected = UI_CONFIG
        .replace("\"theme.active\": \"ocean\"", "\"theme.active\": \"\"")
        .replace(
            "\"theme.choices\": [\n        \"ocean\"\n    ]",
            "\"theme.choices\": []",
        );
    assert_eq!(hotel.read_ui_config(), expected);
    assert_eq!(hotel.backups_of("ui-config").len(), 1);

    app.assert_database_has(
        "audit_logs",
        json!({ "user_id": user.id, "action": "theme.delete", "target": "ocean 1.0.0" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn deleting_the_last_theme_choice_requires_the_standard_look(app: Application) -> laravel::Result<()> {
    let user = admin_with(&manager()).await?;
    let hotel = hotel(&app);
    let settings = UI_CONFIG.replace("\"theme.standard\": true", "\"theme.standard\": false");
    fs::write(hotel.ui_config(), &settings)?;
    let before = hotel.snapshot();

    app.delete("/themes/ocean")
        .acting_as(&user)
        .from("/themes")
        .await
        .assert_redirect_to("/themes")
        .assert_session_present("error")
        .assert_session_missing("status");

    assert_eq!(hotel.snapshot(), before);
    app.assert_database_empty("audit_logs").await;

    let settings = settings.replace("\"ocean\"\n    ]", "\"ocean\", \"lagoon\"\n    ]");
    fs::write(hotel.ui_config(), settings)?;
    app.delete("/themes/ocean")
        .acting_as(&user)
        .from("/themes")
        .await
        .assert_redirect_to("/themes")
        .assert_session_present("status");

    let saved: Value = serde_json::from_str(&hotel.read_ui_config())?;
    assert_eq!(saved["theme.choices"], json!(["lagoon"]));
    assert_eq!(saved["theme.standard"], false);
    assert!(!hotel.themes().join("ocean").exists());

    Ok(())
}

#[laravel::test]
async fn a_failed_theme_backup_keeps_the_theme_and_its_settings(app: Application) -> laravel::Result<()> {
    let user = admin_with(&manager()).await?;
    let hotel = hotel(&app);
    write(&hotel.backups().join("themes"), b"not a directory");

    app.delete("/themes/ocean")
        .acting_as(&user)
        .from("/themes")
        .await
        .assert_redirect_to("/themes")
        .assert_session_present("error")
        .assert_session_missing("status");

    assert_eq!(hotel.read_ui_config(), UI_CONFIG);
    assert!(hotel.themes().join("ocean/theme.json").is_file());
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn a_theme_folder_without_a_manifest_can_be_deleted(app: Application) -> laravel::Result<()> {
    let user = admin_with(&manager()).await?;
    let hotel = hotel(&app);

    app.delete("/themes/broken")
        .acting_as(&user)
        .from("/themes")
        .await
        .assert_redirect_to("/themes")
        .assert_session_present("status");

    assert!(!hotel.themes().join("broken").exists());
    assert!(hotel.backup_holds("themes", "broken", "style.css", CSS));
    app.assert_database_has("audit_logs", json!({ "action": "theme.delete", "target": "broken" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn deleting_a_theme_is_refused_when_the_settings_file_cannot_be_read(app: Application) -> laravel::Result<()> {
    let user = admin_with(&manager()).await?;
    let hotel = hotel(&app);
    fs::write(hotel.ui_config(), "{ not json")?;
    let before = hotel.snapshot();

    app.delete("/themes/ocean")
        .acting_as(&user)
        .from("/themes")
        .await
        .assert_redirect_to("/themes")
        .assert_session_where("error", |error: String| error.contains(UNREADABLE));

    assert_eq!(hotel.snapshot(), before);
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn deleting_a_theme_that_is_not_a_real_folder_gives_404(app: Application) -> laravel::Result<()> {
    let user = admin_with(&manager()).await?;
    let hotel = hotel(&app);
    add_traps(&hotel);
    let before = hotel.snapshot();

    for id in ["Ocean", "oc_ean", "-ocean", "%2E%2E", "linked", "notes", "missing"] {
        println!("case: {id}");
        app.delete(format!("/themes/{id}"))
            .acting_as(&user)
            .await
            .assert_not_found();
    }

    assert_eq!(hotel.snapshot(), before);
    app.assert_database_empty("audit_logs").await;

    app.delete("/themes/lagoon")
        .acting_as(&user)
        .from("/themes")
        .await
        .assert_redirect_to("/themes");
    assert!(
        !hotel.themes().join("lagoon").exists(),
        "a real theme folder can be deleted"
    );

    Ok(())
}

#[laravel::test]
async fn the_theme_routes_need_their_permissions(app: Application) -> laravel::Result<()> {
    let outsider = admin_with(&[Permission::PluginsView, Permission::PluginsInstall]).await?;
    let viewer = admin_with(&[Permission::ThemesView]).await?;
    let hotel = hotel(&app);
    let before = hotel.snapshot();

    app.get("/themes").acting_as(&outsider).await.assert_forbidden();
    upload(
        &app,
        "/themes",
        "/themes",
        &viewer,
        theme_zip("forest", "Forest", "1.0.0"),
        "forest.zip",
        false,
    )
    .await
    .assert_forbidden();
    app.put("/themes/settings")
        .acting_as(&viewer)
        .form([("active", ""), ("standard", "1")])
        .await
        .assert_forbidden();
    app.delete("/themes/ocean").acting_as(&viewer).await.assert_forbidden();

    assert_eq!(hotel.snapshot(), before);
    app.assert_database_empty("audit_logs").await;

    app.get("/themes").acting_as(&viewer).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn theme_actions_need_a_client_folder(app: Application) -> laravel::Result<()> {
    let user = admin_with(&manager()).await?;
    let _hotel = hotel_with(&app, |config| config.client_path = None);

    upload(
        &app,
        "/themes",
        "/themes",
        &user,
        theme_zip("forest", "Forest", "1.0.0"),
        "forest.zip",
        false,
    )
    .await
    .assert_redirect_to("/themes")
    .assert_invalid(&["package"]);
    app.delete("/themes/ocean").acting_as(&user).await.assert_not_found();

    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn client_config_backups_are_private(app: Application) -> laravel::Result<()> {
    let user = admin_with(&manager()).await?;
    let hotel = hotel(&app);

    app.put("/themes/settings")
        .acting_as(&user)
        .from("/themes")
        .form([("active", "lagoon"), ("choices[]", "lagoon"), ("standard", "0")])
        .await
        .assert_session_present("status");

    let folder = hotel.backups().join("ui-config");
    assert_eq!(mode(&folder.join(&hotel.backups_of("ui-config")[0])), 0o600);
    assert_eq!(mode(&folder), 0o700);
    Ok(())
}

#[laravel::test]
async fn theme_metadata_is_displayed_without_control_characters(app: Application) -> laravel::Result<()> {
    let viewer = admin_with(&manager()).await?;
    let hotel = hotel(&app);
    let mut manifest: Value = serde_json::from_slice(&theme_json("ocean", "Day\nNight", "1\t2"))?;
    manifest["authors"] = json!(["A\rB"]);
    fs::write(hotel.themes().join("ocean/theme.json"), serde_json::to_vec(&manifest)?)?;
    let listing = app.get("/themes").acting_as(&viewer).await;
    let page = listing.assert_inertia();
    let themes = page.prop("themes").and_then(Value::as_array).unwrap();
    let ocean = themes.iter().find(|row| row["id"] == "ocean").unwrap();
    assert_eq!(ocean["name"], "Day�Night");
    assert_eq!(ocean["version"], "1�2");
    assert_eq!(ocean["authors"], json!(["A�B"]));
    Ok(())
}
