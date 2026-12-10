use app::models::{Role, User};
use app::services::rcon::Rcon;
use app::support::permissions::Permission;
use laravel::testing::prelude::*;

async fn admin_with(permissions: &[Permission]) -> laravel::Result<User> {
    let role = Role::factory().with_permissions(permissions).create().await?;

    User::factory().with_roles(&[role]).create().await
}

#[laravel::test]
async fn the_plugins_page_lists_the_plugins_the_emulator_reports(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsView]).await?;
    let rcon = app.swap(Rcon::fake().returning([
        "petshop  1.2.0  Active  Loaded from petshop.dll",
        "wired  0.3.1  Stopped",
        "broken.dll  Rejected  The manifest is missing",
        "radio  2.0.0  Disabled  Switched off by an admin",
        "games  1.0.0  Failed  It crashed while starting",
        "lotto  0.1.0  Starting  Waiting for the database",
        "trades  3.4.5  Restarting",
    ]));

    app.get("/plugins")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Plugins/Index")
        .equals("available", true)
        .equals(
            "plugins",
            json!([
                {
                    "id": "petshop", "name": "petshop", "version": "1.2.0", "state": "Active",
                    "detail": "Loaded from petshop.dll", "enabled": true, "can_toggle": true, "installed": false,
                },
                {
                    "id": "wired", "name": "wired", "version": "0.3.1", "state": "Stopped",
                    "detail": "", "enabled": false, "can_toggle": true, "installed": false,
                },
                {
                    "id": null, "name": "broken.dll", "version": null, "state": "Rejected",
                    "detail": "The manifest is missing", "enabled": false, "can_toggle": false, "installed": false,
                },
                {
                    "id": "radio", "name": "radio", "version": "2.0.0", "state": "Disabled",
                    "detail": "Switched off by an admin", "enabled": false, "can_toggle": true, "installed": false,
                },
                {
                    "id": "games", "name": "games", "version": "1.0.0", "state": "Failed",
                    "detail": "It crashed while starting", "enabled": true, "can_toggle": true, "installed": false,
                },
                {
                    "id": "lotto", "name": "lotto", "version": "0.1.0", "state": "Starting",
                    "detail": "Waiting for the database", "enabled": true, "can_toggle": true, "installed": false,
                },
                {
                    "id": "trades", "name": "trades", "version": "3.4.5", "state": "Restarting",
                    "detail": "", "enabled": true, "can_toggle": true, "installed": false,
                },
            ]),
        );

    rcon.assert_sent("plugins", &["list"]);

    Ok(())
}

#[laravel::test]
async fn the_no_plugins_line_gives_an_empty_list(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsView]).await?;
    app.swap(Rcon::fake().returning(["There are no plugins in the plugins folder."]));

    app.get("/plugins")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Plugins/Index")
        .equals("available", true)
        .equals("plugins", json!([]));

    Ok(())
}

#[laravel::test]
async fn the_plugins_page_renders_when_the_emulator_does_not_answer(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsView]).await?;
    app.swap(Rcon::fake().unreachable());

    app.get("/plugins")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Plugins/Index")
        .equals("available", false)
        .equals("plugins", json!([]));

    Ok(())
}

#[laravel::test]
async fn the_plugins_page_needs_the_view_permission(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsToggle]).await?;
    let rcon = app.swap(Rcon::fake());

    app.get("/plugins").acting_as(&user).await.assert_forbidden();

    rcon.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn enabling_a_plugin_sends_enable_and_writes_an_audit_row(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsToggle]).await?;
    let rcon = app.swap(Rcon::fake());

    app.put("/plugins/petshop")
        .acting_as(&user)
        .from("/plugins")
        .form([("enabled", "1")])
        .await
        .assert_redirect_to("/plugins")
        .assert_session_present("status")
        .assert_session_missing("error");

    rcon.assert_sent("plugins", &["enable", "petshop"]);
    app.assert_database_has(
        "audit_logs",
        json!({
            "user_id": user.id,
            "username": user.username,
            "action": "plugins.enable",
            "target": "petshop",
            "ip": "127.0.0.1",
        }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn disabling_a_plugin_sends_disable_and_writes_an_audit_row(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsToggle]).await?;
    let rcon = app.swap(Rcon::fake());

    app.put("/plugins/petshop")
        .acting_as(&user)
        .from("/plugins")
        .form([("enabled", "0")])
        .await
        .assert_redirect_to("/plugins")
        .assert_session_present("status");

    rcon.assert_sent("plugins", &["disable", "petshop"]);
    app.assert_database_has(
        "audit_logs",
        json!({ "user_id": user.id, "action": "plugins.disable", "target": "petshop" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn plugin_ids_at_the_length_limits_are_accepted(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsToggle]).await?;
    let rcon = app.swap(Rcon::fake());
    let longest = format!("a{}", "b1".repeat(11) + "c");

    for id in ["abc", "a12", longest.as_str()] {
        app.put(format!("/plugins/{id}"))
            .acting_as(&user)
            .form([("enabled", "1")])
            .await
            .assert_redirect();

        rcon.assert_sent("plugins", &["enable", id]);
    }

    Ok(())
}

#[laravel::test]
async fn a_plugin_id_that_does_not_match_the_pattern_gives_404_and_sends_nothing(
    app: Application,
) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsToggle]).await?;
    let rcon = app.swap(Rcon::fake());
    let too_long = "a".repeat(25);

    for id in [
        "Petshop",
        "ab",
        "1petshop",
        "pet-shop",
        "pet_shop",
        "broken.dll",
        too_long.as_str(),
    ] {
        app.put(format!("/plugins/{id}"))
            .acting_as(&user)
            .form([("enabled", "1")])
            .await
            .assert_not_found();
    }

    rcon.assert_nothing_sent();
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn toggling_needs_the_enabled_field(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsToggle]).await?;
    let rcon = app.swap(Rcon::fake());

    app.put("/plugins/petshop")
        .acting_as(&user)
        .from("/plugins")
        .form([("enabled", "maybe")])
        .await
        .assert_redirect_back_with_errors(&["enabled"]);

    app.put("/plugins/petshop")
        .acting_as(&user)
        .from("/plugins")
        .await
        .assert_redirect_back_with_errors(&["enabled"]);

    rcon.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn toggling_needs_the_toggle_permission(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsView]).await?;
    let rcon = app.swap(Rcon::fake());

    app.put("/plugins/petshop")
        .acting_as(&user)
        .form([("enabled", "1")])
        .await
        .assert_forbidden();

    rcon.assert_nothing_sent();
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn a_rejected_toggle_flashes_the_error_and_writes_no_audit_row(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsToggle]).await?;
    let rcon = app.swap(Rcon::fake().rejecting("Usage: plugins list|enable|disable <id>"));

    app.put("/plugins/petshop")
        .acting_as(&user)
        .from("/plugins")
        .form([("enabled", "1")])
        .await
        .assert_redirect_to("/plugins")
        .assert_session_present("error")
        .assert_session_missing("status");

    rcon.assert_sent("plugins", &["enable", "petshop"]);
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn a_toggle_without_an_answer_flashes_the_error_and_writes_no_audit_row(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::PluginsToggle]).await?;
    app.swap(Rcon::fake().unreachable());

    app.put("/plugins/petshop")
        .acting_as(&user)
        .from("/plugins")
        .form([("enabled", "0")])
        .await
        .assert_redirect_to("/plugins")
        .assert_session_present("error")
        .assert_session_missing("status");

    app.assert_database_empty("audit_logs").await;

    Ok(())
}
