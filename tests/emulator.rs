mod support;

use std::io;
use support::admin_with;

use app::config::emulator::EmulatorConfig;
use app::config::server::ServicesConfig;
use app::services::rcon::Rcon;
use app::services::system::ServiceManager;
use app::support::permissions::Permission;
use laravel::process;
use laravel::testing::prelude::*;
use serde_json::Value;

const RELOADS: [(&str, &str, &str); 9] = [
    ("catalog", "reload_catalog", "Catalog"),
    ("items", "reload_items", "Furniture"),
    ("navigator", "reload_navigator", "Navigator"),
    ("ranks", "reload_ranks", "Ranks and permissions"),
    ("server_settings", "reload_server_settings", "Server settings"),
    ("filter", "reload_filter", "Word filter"),
    ("bans", "reload_bans", "Bans"),
    ("quests", "reload_quests", "Quests"),
    ("vouchers", "reload_vouchers", "Vouchers"),
];

#[laravel::test]
async fn the_dashboard_shows_the_emulator_status_to_viewers(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorView]).await?;
    let processes = process::fake().with("systemctl is-active plusemu", "active\n");

    app.get("/")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("emulator", json!({ "service": "running", "rcon": true }));

    processes.assert_ran("systemctl is-active plusemu");

    Ok(())
}

#[laravel::test]
async fn the_dashboard_hides_the_emulator_status_without_permission(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AuditView]).await?;
    let _processes = process::fake().with("systemctl is-active plusemu", "active\n");

    app.get("/")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("emulator", Value::Null);

    Ok(())
}

#[laravel::test]
async fn the_emulator_page_shows_the_status_and_the_reloads(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorView]).await?;
    let _processes = process::fake().with("systemctl is-active plusemu", "active\n");
    let reloads: Vec<Value> = RELOADS
        .iter()
        .map(|(key, _, label)| json!({ "key": key, "label": label }))
        .collect();

    app.get("/emulator")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Emulator/Show")
        .equals("emulator", json!({ "service": "running", "rcon": true }))
        .equals("reloads", Value::Array(reloads));

    Ok(())
}

#[laravel::test]
async fn the_emulator_page_needs_the_view_permission(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorPower, Permission::EmulatorReload]).await?;

    app.get("/emulator").acting_as(&user).await.assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn service_states_map_from_systemctl_is_active(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorView]).await?;
    let cases = [
        ("active\n", 0, "running"),
        ("activating\n", 0, "running"),
        ("inactive\n", 3, "stopped"),
        ("failed\n", 3, "stopped"),
        ("deactivating\n", 0, "stopped"),
        ("reloading\n", 0, "unknown"),
        ("", 4, "unknown"),
    ];

    for (output, exit_code, service) in cases {
        let _processes = process::fake().with(
            "systemctl is-active plusemu",
            process::result().output(output).exit_code(exit_code),
        );

        app.get("/emulator")
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("emulator.service", service);
    }

    Ok(())
}

#[laravel::test]
async fn a_missing_systemctl_gives_an_unknown_service(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorView]).await?;
    let _processes = process::fake().with(
        "systemctl *",
        process::result().failed_to_start(io::ErrorKind::NotFound),
    );

    app.get("/emulator")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("emulator", json!({ "service": "unknown", "rcon": true }));

    Ok(())
}

#[laravel::test]
async fn the_emulator_page_renders_when_rcon_does_not_answer(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorView]).await?;
    let _processes = process::fake().with("systemctl is-active plusemu", "inactive\n");
    app.swap(Rcon::fake().unreachable());

    app.get("/emulator")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Emulator/Show")
        .equals("emulator", json!({ "service": "stopped", "rcon": false }));

    Ok(())
}

#[laravel::test]
async fn power_actions_run_systemctl_and_write_an_audit_row(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorPower]).await?;

    for action in ["start", "stop", "restart"] {
        let processes = process::fake();

        app.post("/emulator/power")
            .acting_as(&user)
            .from("/emulator")
            .form([("action", action)])
            .await
            .assert_redirect_to("/emulator")
            .assert_session_present("status")
            .assert_session_missing("error");

        processes.assert_ran(&format!("systemctl {action} plusemu"));

        app.assert_database_has(
            "audit_logs",
            json!({
                "user_id": user.id,
                "username": user.username,
                "action": format!("emulator.{action}"),
                "ip": "127.0.0.1",
            }),
        )
        .await;
    }

    app.assert_database_count("audit_logs", 3).await;

    Ok(())
}

#[laravel::test]
async fn power_needs_the_power_permission(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorView, Permission::EmulatorReload]).await?;
    let processes = process::fake();

    app.post("/emulator/power")
        .acting_as(&user)
        .form([("action", "start")])
        .await
        .assert_forbidden();

    processes.assert_nothing_ran();
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn power_rejects_an_unknown_action(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorPower]).await?;
    let processes = process::fake();

    app.post("/emulator/power")
        .acting_as(&user)
        .from("/emulator")
        .form([("action", "reboot")])
        .await
        .assert_redirect_back_with_errors(&["action"]);

    processes.assert_nothing_ran();
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn a_failed_service_command_flashes_the_error_and_writes_no_audit_row(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorPower]).await?;
    let processes = process::fake().with(
        "systemctl restart plusemu",
        process::result()
            .error_output("Failed to restart plusemu.service: Access denied\n")
            .exit_code(1),
    );

    app.post("/emulator/power")
        .acting_as(&user)
        .from("/emulator")
        .form([("action", "restart")])
        .await
        .assert_redirect_to("/emulator")
        .assert_session_where("error", |error: String| error.contains("Access denied"))
        .assert_session_missing("status");

    processes.assert_ran("systemctl restart plusemu");
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn a_service_command_that_cannot_start_flashes_an_error(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorPower]).await?;
    let _processes = process::fake().with(
        "systemctl *",
        process::result().failed_to_start(io::ErrorKind::NotFound),
    );

    app.post("/emulator/power")
        .acting_as(&user)
        .from("/emulator")
        .form([("action", "start")])
        .await
        .assert_redirect_to("/emulator")
        .assert_session_present("error");

    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn every_reload_target_sends_its_rcon_command(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorReload]).await?;
    let rcon = app.swap(Rcon::fake());

    for (key, command, _) in RELOADS {
        app.post("/emulator/reloads")
            .acting_as(&user)
            .from("/emulator")
            .form([("target", key)])
            .await
            .assert_redirect_to("/emulator")
            .assert_session_present("status");

        rcon.assert_sent(command, &[]);

        app.assert_database_has(
            "audit_logs",
            json!({
                "user_id": user.id,
                "username": user.username,
                "action": "emulator.reload",
                "target": key,
                "ip": "127.0.0.1",
            }),
        )
        .await;
    }

    assert_eq!(rcon.sent().len(), RELOADS.len());

    Ok(())
}

#[laravel::test]
async fn a_reload_rejects_an_unknown_target(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorReload]).await?;
    let rcon = app.swap(Rcon::fake());

    for target in ["everything", "shutdown", "reload_catalog"] {
        app.post("/emulator/reloads")
            .acting_as(&user)
            .from("/emulator")
            .form([("target", target)])
            .await
            .assert_redirect_back_with_errors(&["target"]);
    }

    rcon.assert_nothing_sent();
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn a_reload_needs_the_reload_permission(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorView, Permission::EmulatorPower]).await?;
    let rcon = app.swap(Rcon::fake());

    app.post("/emulator/reloads")
        .acting_as(&user)
        .form([("target", "catalog")])
        .await
        .assert_forbidden();

    rcon.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn a_rejected_reload_flashes_the_error_and_writes_no_audit_row(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorReload]).await?;
    let rcon = app.swap(Rcon::fake().rejecting("Catalog is locked"));

    app.post("/emulator/reloads")
        .acting_as(&user)
        .from("/emulator")
        .form([("target", "catalog")])
        .await
        .assert_redirect_to("/emulator")
        .assert_session_present("error")
        .assert_session_missing("status");

    rcon.assert_sent("reload_catalog", &[]);
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn a_reload_without_an_answer_flashes_the_error_and_writes_no_audit_row(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorReload]).await?;
    app.swap(Rcon::fake().unreachable());

    app.post("/emulator/reloads")
        .acting_as(&user)
        .from("/emulator")
        .form([("target", "catalog")])
        .await
        .assert_redirect_to("/emulator")
        .assert_session_present("error")
        .assert_session_missing("status");

    app.assert_database_empty("audit_logs").await;

    Ok(())
}

fn control_command(app: &Application) {
    app.swap(ServiceManager::new(
        ServicesConfig {
            control_command: Some("sudo /opt/hotel/emulator-ctl".to_owned()),
            services: String::new(),
            keep_running: String::new(),
        },
        EmulatorConfig {
            service: "plusemu".to_owned(),
        },
    ));
}

#[laravel::test]
async fn a_control_command_reports_the_service_state_by_its_exit_code(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorView]).await?;
    control_command(&app);
    let cases = [
        (process::result().exit_code(0), "running"),
        (process::result().exit_code(3), "stopped"),
        (process::result().exit_code(1), "stopped"),
        (process::result().failed_to_start(io::ErrorKind::NotFound), "unknown"),
    ];

    for (result, service) in cases {
        let processes = process::fake().with("sudo /opt/hotel/emulator-ctl status plusemu", result);

        app.get("/emulator")
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("emulator.service", service);

        processes.assert_not_ran("systemctl is-active plusemu");
    }

    Ok(())
}

#[laravel::test]
async fn power_actions_run_the_control_command_when_it_is_set(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorPower]).await?;
    control_command(&app);

    for action in ["start", "stop", "restart"] {
        let processes = process::fake();

        app.post("/emulator/power")
            .acting_as(&user)
            .from("/emulator")
            .form([("action", action)])
            .await
            .assert_redirect_to("/emulator")
            .assert_session_present("status")
            .assert_session_missing("error");

        processes.assert_ran(&format!("sudo /opt/hotel/emulator-ctl {action} plusemu"));
        processes.assert_not_ran(&format!("systemctl {action} plusemu"));
    }

    app.assert_database_count("audit_logs", 3).await;

    Ok(())
}

#[laravel::test]
async fn a_failed_control_command_flashes_its_error_and_writes_no_audit_row(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorPower]).await?;
    control_command(&app);
    let _processes = process::fake().with(
        "sudo /opt/hotel/emulator-ctl restart plusemu",
        process::result()
            .error_output("db did not listen on 127.0.0.1:3306\n")
            .exit_code(1),
    );

    app.post("/emulator/power")
        .acting_as(&user)
        .from("/emulator")
        .form([("action", "restart")])
        .await
        .assert_redirect_to("/emulator")
        .assert_session_where("error", |error: String| error.contains("db did not listen"))
        .assert_session_missing("status");

    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn the_emulator_power_route_ignores_the_keep_running_setting(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorPower]).await?;
    app.swap(ServiceManager::new(
        ServicesConfig {
            control_command: None,
            services: "plusemu=Emulator".to_owned(),
            keep_running: "plusemu".to_owned(),
        },
        EmulatorConfig {
            service: "plusemu".to_owned(),
        },
    ));
    let processes = process::fake();

    app.post("/emulator/power")
        .acting_as(&user)
        .from("/emulator")
        .form([("action", "stop")])
        .await
        .assert_redirect_to("/emulator")
        .assert_session_present("status");

    processes.assert_ran("systemctl stop plusemu");

    Ok(())
}

#[laravel::test]
async fn an_invalid_emulator_service_name_never_reaches_a_command(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorView, Permission::EmulatorPower]).await?;
    let processes = process::fake();

    for name in ["", "-invalid", ".hidden", "not a service", "invalid/name"] {
        for command in [None, Some("hotelctl".to_owned())] {
            app.swap(ServiceManager::new(
                ServicesConfig {
                    control_command: command,
                    services: String::new(),
                    keep_running: String::new(),
                },
                EmulatorConfig {
                    service: name.to_owned(),
                },
            ));

            app.get("/emulator")
                .acting_as(&user)
                .await
                .assert_ok()
                .assert_inertia()
                .equals("emulator.service", "unknown");
            app.post("/emulator/power")
                .acting_as(&user)
                .from("/emulator")
                .form([("action", "restart")])
                .await
                .assert_session_where("error", |error: String| error.contains("EMULATOR_SERVICE"));
        }
    }
    processes.assert_nothing_ran();
    app.assert_database_empty("audit_logs").await;

    Ok(())
}
