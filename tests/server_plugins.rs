mod support;

use std::fs;

use app::services::rcon::Rcon;
use app::support::permissions::Permission;
use laravel::testing::prelude::*;
use support::*;

async fn installer() -> laravel::Result<app::models::User> {
    admin_with(&[Permission::PluginsView, Permission::PluginsInstall]).await
}

fn emulator_state(hotel: &Hotel) -> Vec<(String, String)> {
    hotel
        .snapshot()
        .into_iter()
        .filter(|(path, _)| {
            [".data", ".staging", "state.json"]
                .iter()
                .any(|own| path.starts_with(&format!("emulator/plugins/{own}")))
        })
        .collect()
}

#[laravel::test]
async fn the_plugin_list_says_which_plugins_are_installed(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsView]).await?;
    let _hotel = hotel(&app);
    app.swap(Rcon::fake().returning([
        "wired  1.0.0  Active",
        "lotto  0.2.0  Stopped",
        "radio  1.0.0  Active",
        "broken.dll  Rejected  The manifest is missing",
    ]));

    app.get("/plugins")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Plugins/Index")
        .equals("server_configured", true)
        .equals("plugins.0.id", "wired")
        .equals("plugins.0.installed", true)
        .equals("plugins.1.id", "lotto")
        .equals("plugins.1.installed", true)
        .equals("plugins.2.id", "radio")
        .equals("plugins.2.installed", false)
        .equals("plugins.3.installed", false);

    Ok(())
}

#[laravel::test]
async fn an_uploaded_dll_lands_in_its_folder_and_is_loaded(app: Application) -> laravel::Result<()> {
    let user = installer().await?;
    let hotel = hotel(&app);
    let rcon = app.swap(Rcon::fake());
    let state = emulator_state(&hotel);

    upload(&app, "/plugins", "/plugins", &user, DLL.to_vec(), "petshop.dll", false)
        .await
        .assert_redirect_to("/plugins")
        .assert_valid(&["package"])
        .assert_session_present("status")
        .assert_session_missing("error");

    let petshop = hotel.emulator_plugins().join("petshop");
    assert_eq!(fs::read(petshop.join("petshop.dll"))?, DLL);
    assert_eq!(mode(&petshop.join("petshop.dll")), 0o644);
    assert_eq!(
        emulator_state(&hotel),
        state,
        ".data, .staging and state.json stay as they are"
    );
    assert!(
        sent_plugins_command(&rcon, "reload", "petshop"),
        "a reload of petshop was sent: {:?}",
        rcon.sent()
    );
    assert!(rcon.sent().iter().all(|sent| sent.command == "plugins"));

    app.assert_database_has(
        "audit_logs",
        json!({ "user_id": user.id, "action": "plugins.upload", "target": "petshop" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn an_uploaded_zip_lands_in_the_folder_named_after_the_zip(app: Application) -> laravel::Result<()> {
    let user = installer().await?;
    let hotel = hotel(&app);
    let rcon = app.swap(Rcon::fake());
    let state = emulator_state(&hotel);

    upload(
        &app,
        "/plugins",
        "/plugins",
        &user,
        zip(&[
            ("petshop.dll", DLL),
            ("Petshop.Helper.dll", DLL),
            ("petshop.pdb", b"pdb"),
            ("petshop.xml", b"<doc/>"),
            ("config.json", b"{}"),
            ("README.md", b"# Pet shop"),
        ]),
        "petshop.zip",
        false,
    )
    .await
    .assert_redirect_to("/plugins")
    .assert_valid(&["package"])
    .assert_session_present("status");

    let petshop = hotel.emulator_plugins().join("petshop");
    assert_eq!(fs::read(petshop.join("petshop.dll"))?, DLL);
    assert_eq!(fs::read(petshop.join("Petshop.Helper.dll"))?, DLL);
    assert_eq!(fs::read(petshop.join("README.md"))?, b"# Pet shop");
    assert_eq!(emulator_state(&hotel), state);
    assert!(
        sent_plugins_command(&rcon, "reload", "petshop"),
        "sent: {:?}",
        rcon.sent()
    );

    app.assert_database_has(
        "audit_logs",
        json!({ "user_id": user.id, "action": "plugins.upload", "target": "petshop" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn a_zip_with_one_top_folder_takes_the_id_from_that_folder(app: Application) -> laravel::Result<()> {
    let user = installer().await?;
    let hotel = hotel(&app);
    let rcon = app.swap(Rcon::fake());

    upload(
        &app,
        "/plugins",
        "/plugins",
        &user,
        zip(&[("petshop/petshop.dll", DLL), ("petshop/config.json", b"{}")]),
        "petshop-v1.2.zip",
        false,
    )
    .await
    .assert_valid(&["package"]);

    assert_eq!(
        fs::read(hotel.emulator_plugins().join("petshop").join("petshop.dll"))?,
        DLL
    );
    assert!(!hotel.emulator_plugins().join("petshop").join("petshop").exists());
    assert!(
        sent_plugins_command(&rcon, "reload", "petshop"),
        "sent: {:?}",
        rcon.sent()
    );

    Ok(())
}

#[laravel::test]
async fn a_release_zip_takes_the_id_from_the_dll_that_its_name_begins_with(app: Application) -> laravel::Result<()> {
    let user = installer().await?;
    let hotel = hotel(&app);
    app.swap(Rcon::fake());

    let cases: [(&str, &str, &[&str]); 5] = [
        ("battlepass", "battlepass-server-2.2.0.zip", &["battlepass.dll"]),
        ("fishing", "fishing-server-1.1.0 (1).zip", &["fishing.dll"]),
        (
            "lottery",
            "lottery-server-1.0.0.zip",
            &["Lottery.Helper.dll", "lottery.dll"],
        ),
        ("buildtool", "download.zip", &["buildtool-server-1.1.0/buildtool.dll"]),
        ("stress", "stress_2.zip", &["stress.dll"]),
    ];
    for (id, file_name, files) in cases {
        let files: Vec<(&str, &[u8])> = files.iter().map(|file| (*file, DLL)).collect();
        upload(&app, "/plugins", "/plugins", &user, zip(&files), file_name, false)
            .await
            .assert_valid(&["package"]);

        assert_eq!(
            fs::read(hotel.emulator_plugins().join(id).join(format!("{id}.dll")))?,
            DLL
        );
    }

    Ok(())
}

#[laravel::test]
async fn replacing_a_server_plugin_needs_the_flag_and_keeps_a_backup(app: Application) -> laravel::Result<()> {
    let user = installer().await?;
    let hotel = hotel(&app);
    let rcon = app.swap(Rcon::fake());
    let before = hotel.snapshot();

    upload(&app, "/plugins", "/plugins", &user, DLL.to_vec(), "wired.dll", false)
        .await
        .assert_redirect_to("/plugins")
        .assert_invalid_messages(&[("package", ALREADY_INSTALLED)]);
    assert_eq!(hotel.snapshot(), before);
    rcon.assert_nothing_sent();
    app.assert_database_empty("audit_logs").await;

    upload(&app, "/plugins", "/plugins", &user, DLL.to_vec(), "wired.dll", true)
        .await
        .assert_redirect_to("/plugins")
        .assert_valid(&["package"])
        .assert_session_present("status");

    let wired = hotel.emulator_plugins().join("wired");
    assert_eq!(fs::read(wired.join("wired.dll"))?, DLL);
    assert!(!wired.join("Wired.Helper.dll").exists(), "the old files are gone");
    assert!(hotel.backup_holds("server-plugins", "wired", "wired.dll", OLD_DLL));
    assert!(hotel.backup_holds("server-plugins", "wired", "Wired.Helper.dll", OLD_DLL));
    assert!(
        sent_plugins_command(&rcon, "reload", "wired"),
        "sent: {:?}",
        rcon.sent()
    );

    Ok(())
}

#[laravel::test]
async fn an_upload_moves_a_loose_dll_of_the_same_plugin_to_the_backups(app: Application) -> laravel::Result<()> {
    let user = installer().await?;
    let hotel = hotel(&app);
    let state = emulator_state(&hotel);

    upload(&app, "/plugins", "/plugins", &user, DLL.to_vec(), "lotto.dll", true)
        .await
        .assert_redirect_to("/plugins")
        .assert_valid(&["package"]);

    assert_eq!(fs::read(hotel.emulator_plugins().join("lotto").join("lotto.dll"))?, DLL);
    assert!(
        !hotel.emulator_plugins().join("lotto.dll").exists(),
        "the plugin does not exist twice"
    );
    assert!(hotel.backup_holds("server-plugins", "lotto", "lotto.dll", OLD_DLL));
    assert_eq!(emulator_state(&hotel), state);

    Ok(())
}

#[laravel::test]
async fn an_upload_still_counts_when_the_emulator_does_not_answer(app: Application) -> laravel::Result<()> {
    let user = installer().await?;
    let hotel = hotel(&app);
    app.swap(Rcon::fake().unreachable());

    upload(&app, "/plugins", "/plugins", &user, DLL.to_vec(), "petshop.dll", false)
        .await
        .assert_redirect_to("/plugins")
        .assert_valid(&["package"])
        .assert_session_where("status", |status: String| status.contains("did not answer"));

    assert_eq!(
        fs::read(hotel.emulator_plugins().join("petshop").join("petshop.dll"))?,
        DLL
    );
    app.assert_database_has("audit_logs", json!({ "action": "plugins.upload", "target": "petshop" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn server_plugin_packages_are_refused_when_a_rule_fails(app: Application) -> laravel::Result<()> {
    let user = installer().await?;
    let hotel = hotel(&app);
    let rcon = app.swap(Rcon::fake());
    let readme: &[u8] = b"# read me";

    let cases: Vec<(&str, Vec<u8>, &str, &str)> = vec![
        ("dll without MZ", b"PE not a dll".to_vec(), "petshop.dll", "petshop.dll"),
        (
            "helper dll without MZ",
            zip(&[("petshop.dll", DLL), ("Helper.dll", b"ZM")]),
            "petshop.zip",
            "Helper.dll",
        ),
        (
            "script",
            zip(&[("petshop.dll", DLL), ("install.sh", b"rm -rf /")]),
            "petshop.zip",
            "install.sh",
        ),
        (
            "javascript",
            zip(&[("petshop.dll", DLL), ("client.js", JS)]),
            "petshop.zip",
            "client.js",
        ),
        (
            "no dll named after the id at the top",
            zip(&[("other.dll", DLL), ("README.md", readme)]),
            "petshop.zip",
            "petshop.dll",
        ),
        (
            "dll only in a sub folder",
            zip(&[("lib/petshop.dll", DLL), ("README.md", readme)]),
            "petshop.zip",
            "petshop.dll",
        ),
        (
            "dll name that only begins like the zip name",
            zip(&[("pet.dll", DLL), ("README.md", readme)]),
            "petshop-1.0.zip",
            "petshop-1.0.dll",
        ),
        ("not a dll or zip", DLL.to_vec(), "petshop.exe", "petshop.exe"),
        ("not a zip at all", b"hello".to_vec(), "petshop.zip", "petshop.zip"),
    ];
    for (case, bytes, file_name, message) in cases {
        assert_refused(&app, &hotel, &user, SERVER_PLUGINS, case, bytes, file_name, message).await;
    }

    for id in [
        "plus", "admin", "core", "volt", "system", "Petshop", "pet-shop", "ab", "1petshop",
    ] {
        let file_name = format!("{id}.dll");
        assert_refused(&app, &hotel, &user, SERVER_PLUGINS, id, DLL.to_vec(), &file_name, "").await;
    }
    for id in [".data", ".staging"] {
        assert_refused(
            &app,
            &hotel,
            &user,
            SERVER_PLUGINS,
            id,
            zip(&[(&format!("{id}.dll"), DLL)]),
            &format!("{id}.zip"),
            "",
        )
        .await;
    }

    rcon.assert_nothing_sent();

    upload(&app, "/plugins", "/plugins", &user, DLL.to_vec(), "petshop.dll", false)
        .await
        .assert_valid(&["package"]);
    assert!(hotel.emulator_plugins().join("petshop").join("petshop.dll").exists());

    Ok(())
}

#[laravel::test]
async fn deleting_a_server_plugin_stops_it_and_keeps_a_backup(app: Application) -> laravel::Result<()> {
    let user = installer().await?;
    let hotel = hotel(&app);
    let rcon = app.swap(Rcon::fake().returning(["wired  1.0.0  Active"]));
    let state = emulator_state(&hotel);

    app.delete("/plugins/wired")
        .acting_as(&user)
        .from("/plugins")
        .await
        .assert_redirect_to("/plugins")
        .assert_session_present("status")
        .assert_session_missing("error");

    assert!(!hotel.emulator_plugins().join("wired").exists());
    assert!(hotel.backup_holds("server-plugins", "wired", "wired.dll", OLD_DLL));
    assert_eq!(emulator_state(&hotel), state);
    assert!(
        rcon.sent()
            .iter()
            .any(|sent| sent.command == "plugins" && sent.parameters.iter().any(|parameter| parameter == "wired")),
        "the emulator was asked about wired: {:?}",
        rcon.sent()
    );
    assert!(rcon.sent().iter().all(|sent| sent.command == "plugins"));

    app.assert_database_has(
        "audit_logs",
        json!({ "user_id": user.id, "action": "plugins.delete", "target": "wired" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn deleting_a_loose_dll_moves_it_to_the_backups(app: Application) -> laravel::Result<()> {
    let user = installer().await?;
    let hotel = hotel(&app);
    app.swap(Rcon::fake().returning(["lotto  0.2.0  Active"]));

    app.delete("/plugins/lotto")
        .acting_as(&user)
        .from("/plugins")
        .await
        .assert_redirect_to("/plugins")
        .assert_session_present("status");

    assert!(!hotel.emulator_plugins().join("lotto.dll").exists());
    assert!(hotel.backup_holds("server-plugins", "lotto", "lotto.dll", OLD_DLL));
    app.assert_database_has("audit_logs", json!({ "action": "plugins.delete", "target": "lotto" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn deleting_a_server_plugin_is_refused_when_the_emulator_does_not_answer(
    app: Application,
) -> laravel::Result<()> {
    let user = installer().await?;
    let hotel = hotel(&app);
    app.swap(Rcon::fake().unreachable());
    let before = hotel.snapshot();

    app.delete("/plugins/wired")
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
async fn deleting_a_server_plugin_that_is_not_installed_gives_404(app: Application) -> laravel::Result<()> {
    let user = installer().await?;
    let hotel = hotel(&app);
    add_traps(&hotel);
    let rcon = app.swap(Rcon::fake());
    let before = hotel.snapshot();

    for id in [
        "Wired", "%2Edata", "%2E%2E", "state", "linked", "linkdll", "notes", "missing",
    ] {
        println!("case: {id}");
        app.delete(format!("/plugins/{id}"))
            .acting_as(&user)
            .await
            .assert_not_found();
    }

    assert_eq!(hotel.snapshot(), before);
    rcon.assert_nothing_sent();
    app.assert_database_empty("audit_logs").await;

    app.delete("/plugins/wired")
        .acting_as(&user)
        .from("/plugins")
        .await
        .assert_redirect_to("/plugins");
    assert!(
        !hotel.emulator_plugins().join("wired").exists(),
        "an installed plugin can be deleted"
    );

    Ok(())
}

#[laravel::test]
async fn the_server_plugin_routes_need_the_install_permission(app: Application) -> laravel::Result<()> {
    let toggler = admin_with(&[Permission::PluginsView, Permission::PluginsToggle]).await?;
    let user = installer().await?;
    let hotel = hotel(&app);
    let rcon = app.swap(Rcon::fake());
    let before = hotel.snapshot();

    upload(
        &app,
        "/plugins",
        "/plugins",
        &toggler,
        DLL.to_vec(),
        "petshop.dll",
        false,
    )
    .await
    .assert_forbidden();
    app.delete("/plugins/wired")
        .acting_as(&toggler)
        .await
        .assert_forbidden();

    assert_eq!(hotel.snapshot(), before);
    rcon.assert_nothing_sent();
    app.assert_database_empty("audit_logs").await;

    upload(&app, "/plugins", "/plugins", &user, DLL.to_vec(), "petshop.dll", false)
        .await
        .assert_redirect_to("/plugins")
        .assert_session_present("status");

    Ok(())
}

#[laravel::test]
async fn server_plugin_actions_need_the_plugins_folder(app: Application) -> laravel::Result<()> {
    let user = installer().await?;
    let _hotel = hotel_with(&app, |config| config.emulator_plugins_path = None);
    let rcon = app.swap(Rcon::fake());

    upload(&app, "/plugins", "/plugins", &user, DLL.to_vec(), "petshop.dll", false)
        .await
        .assert_redirect_to("/plugins")
        .assert_invalid(&["package"]);
    app.delete("/plugins/wired").acting_as(&user).await.assert_not_found();

    rcon.assert_nothing_sent();
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn plugin_files_the_emulator_lists_under_no_id_are_shown(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsView]).await?;
    let hotel = hotel(&app);
    add_traps(&hotel);
    write(
        &hotel.emulator_plugins().join("petshop").join("petshop.dll"),
        b"not a plugin",
    );
    app.swap(Rcon::fake().returning([
        "wired  1.0.0  Active",
        "petshop  Rejected  The file could not be read as a plugin.",
    ]));

    app.get("/plugins")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("available", true)
        .equals("unlisted_server_plugins", json!(["lotto", "petshop"]));

    Ok(())
}

#[laravel::test]
async fn no_unlisted_plugin_files_are_shown_without_an_answer_or_a_folder(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsView]).await?;
    let _hotel = hotel(&app);
    app.swap(Rcon::fake().unreachable());

    app.get("/plugins")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("available", false)
        .equals("unlisted_server_plugins", json!([]));

    let _hotel = hotel_with(&app, |config| config.emulator_plugins_path = None);
    app.swap(Rcon::fake().returning(["wired  1.0.0  Active"]));

    app.get("/plugins")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("unlisted_server_plugins", json!([]));

    Ok(())
}

#[laravel::test]
async fn an_upload_says_when_the_emulator_finds_no_plugin_with_the_id(app: Application) -> laravel::Result<()> {
    let user = installer().await?;
    let hotel = hotel(&app);
    app.swap(Rcon::fake().returning(["The plugin 'petshop' was not found in the plugins folder."]));

    upload(&app, "/plugins", "/plugins", &user, DLL.to_vec(), "petshop.dll", false)
        .await
        .assert_redirect_to("/plugins")
        .assert_valid(&["package"])
        .assert_session_where("status", |status: String| {
            status.contains("did not load") && !status.contains("is uploaded and loaded")
        });

    assert!(hotel.emulator_plugins().join("petshop").join("petshop.dll").exists());

    Ok(())
}

#[laravel::test]
async fn rejected_reload_does_not_claim_a_removed_plugin_stopped(app: Application) -> laravel::Result<()> {
    let user = installer().await?;
    let hotel = hotel(&app);
    app.swap(Rcon::fake().rejecting("Reload unavailable"));

    app.delete("/plugins/wired")
        .acting_as(&user)
        .from("/plugins")
        .await
        .assert_redirect_to("/plugins")
        .assert_session_where("status", |status: String| {
            status.contains("may still be running") && !status.contains("removed and stopped")
        });

    assert!(hotel.backup_holds("server-plugins", "wired", "wired.dll", OLD_DLL));
    Ok(())
}
