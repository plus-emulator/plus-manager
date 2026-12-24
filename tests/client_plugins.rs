mod support;

use std::fs;

use app::services::rcon::Rcon;
use app::support::permissions::Permission;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::*;

const ENABLED_PETSHOP: &str = "\"plugins.enabled\": [\n        \"petshop\"\n    ]";

#[laravel::test]
async fn the_plugins_page_lists_the_client_plugins(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsView]).await?;
    let hotel = hotel(&app);

    app.get("/plugins")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Plugins/Index")
        .has("plugins")
        .has("available")
        .equals("client_configured", true)
        .equals("client_settings_error", Value::Null)
        .has_count("client_plugins", 2)
        .scope("client_plugins.0", |plugin| {
            plugin
                .equals("id", "petshop")
                .equals("name", "Pet shop")
                .equals("version", "1.0.0")
                .equals("authors", json!(["Noah"]))
                .equals("api", "1.3")
                .equals("size", folder_size(&hotel.client_plugins().join("petshop")))
                .satisfies("changed", |changed: u64| changed > 0)
                .equals("enabled", true)
                .equals("problem", Value::Null)
        })
        .scope("client_plugins.1", |plugin| {
            plugin
                .equals("id", "wired")
                .equals("name", "Wired")
                .equals("version", "0.1.0")
                .equals("authors", json!([]))
                .equals("api", "1.3")
                .equals("size", folder_size(&hotel.client_plugins().join("wired")))
                .satisfies("changed", |changed: u64| changed > 0)
                .equals("enabled", false)
                .equals("problem", Value::Null)
        });

    Ok(())
}

#[laravel::test]
async fn a_client_plugin_folder_without_a_manifest_is_listed_with_a_problem(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsView]).await?;
    let hotel = hotel(&app);
    write(&hotel.client_plugins().join("aaa").join("index.js"), JS);

    app.get("/plugins")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("client_plugins", 3)
        .scope("client_plugins.0", |plugin| {
            plugin
                .equals("id", "aaa")
                .satisfies("problem", |problem: String| !problem.is_empty())
                .equals("enabled", false)
                .etc()
        });

    Ok(())
}

#[laravel::test]
async fn the_plugins_page_says_when_no_client_folder_is_set(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsView]).await?;
    let _hotel = hotel_with(&app, |config| {
        config.client_path = None;
        config.emulator_plugins_path = None;
    });

    app.get("/plugins")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Plugins/Index")
        .equals("client_configured", false)
        .equals("server_configured", false)
        .equals("client_plugins", json!([]));

    Ok(())
}

#[laravel::test]
async fn the_plugins_page_shows_why_the_client_settings_cannot_be_read(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsView]).await?;
    let hotel = hotel(&app);
    fs::write(hotel.ui_config(), "{ not json")?;

    app.get("/plugins")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("client_configured", true)
        .has_count("client_plugins", 2)
        .satisfies("client_settings_error", |error: String| error.contains(UNREADABLE));

    Ok(())
}

#[laravel::test]
async fn a_new_client_plugin_lands_in_its_folder_and_stays_off(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsView, Permission::PluginsInstall]).await?;
    let hotel = hotel(&app);
    let rcon = app.swap(Rcon::fake());

    upload(
        &app,
        "/client-plugins",
        "/plugins",
        &user,
        plugin_zip("radio", "Radio", "1.0.0"),
        "radio.zip",
        false,
    )
    .await
    .assert_redirect_to("/plugins")
    .assert_valid(&["package"])
    .assert_session_present("status")
    .assert_session_missing("error");

    let radio = hotel.client_plugins().join("radio");
    assert_eq!(
        fs::read(radio.join("plugin.json"))?,
        plugin_json("radio", "Radio", "1.0.0")
    );
    assert_eq!(fs::read(radio.join("index.js"))?, JS);
    assert_eq!(fs::read(radio.join("style.css"))?, CSS);
    assert_eq!(fs::read(radio.join("texts").join("en.json"))?, b"{\"hello\":\"Hello\"}");
    assert_eq!(hotel.read_ui_config(), UI_CONFIG, "a new plugin stays off");
    rcon.assert_nothing_sent();

    app.assert_database_has(
        "audit_logs",
        json!({ "user_id": user.id, "action": "client_plugin.upload", "target": "radio 1.0.0" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn a_client_plugin_may_bring_svg_images_and_sounds(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsInstall]).await?;
    let hotel = hotel(&app);
    let manifest = plugin_json("radio", "Radio", "1.0.0");

    upload(
        &app,
        "/client-plugins",
        "/plugins",
        &user,
        zip(&[
            ("plugin.json", &manifest),
            ("index.js", JS),
            ("index.js.map", b"{}"),
            ("style.css", CSS),
            ("texts/en.json", b"{}"),
            ("img/icon.svg", b"<svg/>"),
            ("sounds/ding.ogg", b"OggS"),
            ("fonts/pixel.woff2", b"wOF2"),
        ]),
        "radio.zip",
        false,
    )
    .await
    .assert_valid(&["package"]);

    assert_eq!(
        fs::read(hotel.client_plugins().join("radio").join("img").join("icon.svg"))?,
        b"<svg/>"
    );

    Ok(())
}

#[laravel::test]
async fn replacing_a_client_plugin_needs_the_flag_and_keeps_its_state(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsInstall]).await?;
    let hotel = hotel(&app);
    let before = hotel.snapshot();

    upload(
        &app,
        "/client-plugins",
        "/plugins",
        &user,
        plugin_zip("petshop", "Pet shop", "1.1.0"),
        "petshop.zip",
        false,
    )
    .await
    .assert_redirect_to("/plugins")
    .assert_invalid_messages(&[("package", ALREADY_INSTALLED)]);
    assert_eq!(hotel.snapshot(), before);
    app.assert_database_empty("audit_logs").await;

    for (id, name) in [("petshop", "Pet shop"), ("wired", "Wired")] {
        upload(
            &app,
            "/client-plugins",
            "/plugins",
            &user,
            plugin_zip(id, name, "9.0.0"),
            &format!("{id}.zip"),
            true,
        )
        .await
        .assert_redirect_to("/plugins")
        .assert_valid(&["package"])
        .assert_session_present("status");

        assert_eq!(
            fs::read(hotel.client_plugins().join(id).join("plugin.json"))?,
            plugin_json(id, name, "9.0.0")
        );
    }

    assert_eq!(
        hotel.read_ui_config(),
        UI_CONFIG,
        "petshop stays on and wired stays off"
    );
    assert!(hotel.backup_holds(
        "client-plugins",
        "petshop",
        "plugin.json",
        &plugin_json("petshop", "Pet shop", "1.0.0")
    ));
    assert!(hotel.backup_holds("client-plugins", "wired", "index.js", JS));
    app.assert_database_has(
        "audit_logs",
        json!({ "action": "client_plugin.upload", "target": "petshop 9.0.0" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn switching_a_client_plugin_on_adds_it_to_the_enabled_list(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsToggle]).await?;
    let hotel = hotel(&app);
    let rcon = app.swap(Rcon::fake());

    app.put("/client-plugins/wired")
        .acting_as(&user)
        .from("/plugins")
        .form([("enabled", "1")])
        .await
        .assert_redirect_to("/plugins")
        .assert_session_present("status")
        .assert_session_missing("error");

    let expected = UI_CONFIG.replace(
        ENABLED_PETSHOP,
        "\"plugins.enabled\": [\n        \"petshop\",\n        \"wired\"\n    ]",
    );
    assert_eq!(hotel.read_ui_config(), expected);
    assert_eq!(hotel.backups_of("ui-config").len(), 1);
    rcon.assert_nothing_sent();

    app.assert_database_has(
        "audit_logs",
        json!({ "user_id": user.id, "action": "client_plugin.enable", "target": "wired 0.1.0" }),
    )
    .await;

    Ok(())
}

#[cfg(unix)]
#[laravel::test]
async fn a_switch_without_write_access_names_the_repair_command(app: Application) -> laravel::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let user = admin_with(&[Permission::PluginsToggle]).await?;
    let hotel = hotel(&app);
    let folder = hotel.ui_config().parent().expect("the settings folder").to_path_buf();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o555))?;

    let response = app
        .put("/client-plugins/wired")
        .acting_as(&user)
        .from("/plugins")
        .form([("enabled", "1")])
        .await;
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755))?;

    response.assert_redirect_to("/plugins").assert_session_has(
        "error",
        "The client settings file could not be saved: Plus Manager has no write access to the hotel files. To repair \
         the access, run this on the server: sudo plusemu-update --update-manager",
    );
    assert_eq!(hotel.read_ui_config(), UI_CONFIG);

    Ok(())
}

#[laravel::test]
async fn switching_a_client_plugin_off_takes_it_out_of_the_enabled_list(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsToggle]).await?;
    let hotel = hotel(&app);

    app.put("/client-plugins/petshop")
        .acting_as(&user)
        .from("/plugins")
        .form([("enabled", "0")])
        .await
        .assert_redirect_to("/plugins")
        .assert_session_present("status");

    assert_eq!(
        hotel.read_ui_config(),
        UI_CONFIG.replace(ENABLED_PETSHOP, "\"plugins.enabled\": []")
    );
    assert!(hotel.client_plugins().join("petshop").join("plugin.json").exists());

    app.assert_database_has(
        "audit_logs",
        json!({ "user_id": user.id, "action": "client_plugin.disable", "target": "petshop 1.0.0" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn switching_on_a_client_plugin_that_is_on_keeps_one_entry(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsToggle]).await?;
    let hotel = hotel(&app);

    app.put("/client-plugins/petshop")
        .acting_as(&user)
        .from("/plugins")
        .form([("enabled", "1")])
        .await
        .assert_redirect_to("/plugins")
        .assert_session_present("status");

    assert_eq!(hotel.read_ui_config(), UI_CONFIG);

    Ok(())
}

#[laravel::test]
async fn switching_a_client_plugin_needs_the_enabled_field(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsToggle]).await?;
    let hotel = hotel(&app);

    app.put("/client-plugins/wired")
        .acting_as(&user)
        .from("/plugins")
        .form([("enabled", "maybe")])
        .await
        .assert_redirect_back_with_errors(&["enabled"]);

    assert_eq!(hotel.read_ui_config(), UI_CONFIG);
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn client_plugin_changes_are_refused_when_the_settings_file_cannot_be_read(
    app: Application,
) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsToggle, Permission::PluginsInstall]).await?;
    let hotel = hotel(&app);

    for broken in [None, Some("{ \"plugins.enabled\": ["), Some("\"plugins\"")] {
        match broken {
            Some(content) => fs::write(hotel.ui_config(), content)?,
            None => fs::remove_file(hotel.ui_config())?,
        }
        let before = hotel.snapshot();

        app.put("/client-plugins/wired")
            .acting_as(&user)
            .from("/plugins")
            .form([("enabled", "1")])
            .await
            .assert_redirect_to("/plugins")
            .assert_session_where("error", |error: String| error.contains(UNREADABLE))
            .assert_session_missing("status");

        app.delete("/client-plugins/petshop")
            .acting_as(&user)
            .from("/plugins")
            .await
            .assert_redirect_to("/plugins")
            .assert_session_where("error", |error: String| error.contains(UNREADABLE));

        assert_eq!(hotel.snapshot(), before, "nothing changes");
    }

    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn deleting_a_client_plugin_cleans_the_enabled_list_and_keeps_a_backup(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsInstall]).await?;
    let hotel = hotel(&app);

    app.delete("/client-plugins/petshop")
        .acting_as(&user)
        .from("/plugins")
        .await
        .assert_redirect_to("/plugins")
        .assert_session_present("status")
        .assert_session_missing("error");

    assert!(!hotel.client_plugins().join("petshop").exists());
    assert!(hotel.backup_holds(
        "client-plugins",
        "petshop",
        "plugin.json",
        &plugin_json("petshop", "Pet shop", "1.0.0")
    ));
    assert_eq!(
        hotel.read_ui_config(),
        UI_CONFIG.replace(ENABLED_PETSHOP, "\"plugins.enabled\": []")
    );
    assert_eq!(hotel.backups_of("ui-config").len(), 1);

    app.assert_database_has(
        "audit_logs",
        json!({ "user_id": user.id, "action": "client_plugin.delete", "target": "petshop 1.0.0" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn a_failed_settings_save_keeps_the_plugin_and_existing_backups(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsInstall]).await?;
    let hotel = hotel(&app);
    write(&hotel.backups().join("ui-config"), b"not a directory");
    for day in 1..=5 {
        let backup = format!("client-plugins/petshop-2026120{day}T000000.000000/petshop/plugin.json");
        write(&hotel.backups().join(backup), b"previous version");
    }
    let before = hotel.snapshot();

    app.delete("/client-plugins/petshop")
        .acting_as(&user)
        .from("/plugins")
        .await
        .assert_redirect_to("/plugins")
        .assert_session_present("error")
        .assert_session_missing("status");

    assert_eq!(hotel.snapshot(), before);
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn a_client_plugin_id_that_is_not_a_real_folder_gives_404(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsToggle, Permission::PluginsInstall]).await?;
    let hotel = hotel(&app);
    add_traps(&hotel);
    let before = hotel.snapshot();

    for id in ["Petshop", "pet-shop", "ab", "%2E%2E", "linked", "notes", "missing"] {
        println!("case: {id}");
        app.put(format!("/client-plugins/{id}"))
            .acting_as(&user)
            .form([("enabled", "1")])
            .await
            .assert_not_found();
        app.delete(format!("/client-plugins/{id}"))
            .acting_as(&user)
            .await
            .assert_not_found();
    }

    assert_eq!(hotel.snapshot(), before);
    app.assert_database_empty("audit_logs").await;

    app.put("/client-plugins/wired")
        .acting_as(&user)
        .from("/plugins")
        .form([("enabled", "1")])
        .await
        .assert_redirect_to("/plugins");
    app.delete("/client-plugins/wired")
        .acting_as(&user)
        .from("/plugins")
        .await
        .assert_redirect_to("/plugins");
    assert!(
        !hotel.client_plugins().join("wired").exists(),
        "a real plugin folder can be deleted"
    );

    Ok(())
}

#[laravel::test]
async fn the_client_plugin_routes_need_their_permissions(app: Application) -> laravel::Result<()> {
    let toggler = admin_with(&[Permission::PluginsView, Permission::PluginsToggle]).await?;
    let installer = admin_with(&[Permission::PluginsView, Permission::PluginsInstall]).await?;
    let hotel = hotel(&app);
    let before = hotel.snapshot();

    upload(
        &app,
        "/client-plugins",
        "/plugins",
        &toggler,
        plugin_zip("radio", "Radio", "1.0.0"),
        "radio.zip",
        false,
    )
    .await
    .assert_forbidden();
    app.delete("/client-plugins/petshop")
        .acting_as(&toggler)
        .await
        .assert_forbidden();
    app.put("/client-plugins/wired")
        .acting_as(&installer)
        .form([("enabled", "1")])
        .await
        .assert_forbidden();

    assert_eq!(hotel.snapshot(), before);
    app.assert_database_empty("audit_logs").await;

    app.put("/client-plugins/wired")
        .acting_as(&toggler)
        .from("/plugins")
        .form([("enabled", "1")])
        .await
        .assert_redirect_to("/plugins")
        .assert_session_present("status");
    app.delete("/client-plugins/petshop")
        .acting_as(&installer)
        .from("/plugins")
        .await
        .assert_redirect_to("/plugins")
        .assert_session_present("status");

    Ok(())
}

#[laravel::test]
async fn client_plugin_actions_need_a_client_folder(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsToggle, Permission::PluginsInstall]).await?;
    let _hotel = hotel_with(&app, |config| config.client_path = None);

    upload(
        &app,
        "/client-plugins",
        "/plugins",
        &user,
        plugin_zip("radio", "Radio", "1.0.0"),
        "radio.zip",
        false,
    )
    .await
    .assert_redirect_to("/plugins")
    .assert_invalid(&["package"]);
    app.put("/client-plugins/petshop")
        .acting_as(&user)
        .form([("enabled", "0")])
        .await
        .assert_not_found();
    app.delete("/client-plugins/petshop")
        .acting_as(&user)
        .await
        .assert_not_found();

    app.assert_database_empty("audit_logs").await;

    Ok(())
}
