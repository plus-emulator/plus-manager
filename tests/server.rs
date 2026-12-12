mod support;

use std::io;
use std::time::Duration;
use support::admin_with;

use app::config::emulator::EmulatorConfig;
use app::config::server::ServicesConfig;
use app::services::resources::{per_second, usable_sample};
use app::services::system::ServiceManager;
use app::support::permissions::Permission;
use laravel::process;
use laravel::testing::prelude::*;
use serde_json::Value;

fn services(app: &Application, control_command: Option<&str>) {
    app.swap(ServiceManager::new(
        ServicesConfig {
            control_command: control_command.map(str::to_owned),
            services: "emulator=Emulator, db=Database,web=Web server".to_owned(),
            keep_running: String::new(),
        },
        EmulatorConfig {
            service: "emulator".to_owned(),
        },
    ));
}

fn services_keeping(app: &Application, keep_running: &str) {
    app.swap(ServiceManager::new(
        ServicesConfig {
            control_command: Some("hotelctl".to_owned()),
            services: "emulator=Emulator, db=Database,web=Web server".to_owned(),
            keep_running: keep_running.to_owned(),
        },
        EmulatorConfig {
            service: "emulator".to_owned(),
        },
    ));
}

const DF: &str = "Filesystem     1B-blocks         Used   Available Capacity Mounted on
/dev/md3    501000000000 474000000000 2000000000     100% /
/dev/md2       1036000000    228000000   738000000      24% /boot
";

#[laravel::test]
async fn the_server_page_needs_the_server_permission(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorView]).await?;

    app.get("/server").acting_as(&user).await.assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn the_server_page_lists_each_service_with_its_state(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ServerView]).await?;
    services(&app, Some("hotelctl"));
    let processes = process::fake()
        .with("hotelctl status emulator", process::result().exit_code(0))
        .with("hotelctl status db", process::result().exit_code(3))
        .with(
            "hotelctl status web",
            process::result().failed_to_start(io::ErrorKind::NotFound),
        )
        .with("df *", DF);

    app.get("/server")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Server/Index")
        .equals(
            "services",
            json!([
                { "name": "emulator", "label": "Emulator", "state": "running", "can_stop": true, "is_emulator": true },
                { "name": "db", "label": "Database", "state": "stopped", "can_stop": true, "is_emulator": false },
                { "name": "web", "label": "Web server", "state": "unknown", "can_stop": true, "is_emulator": false },
            ]),
        );

    processes.assert_ran("hotelctl status emulator");
    processes.assert_ran("hotelctl status db");

    Ok(())
}

#[laravel::test]
async fn the_server_page_shows_cpu_memory_disk_and_uptime(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ServerView]).await?;
    services(&app, Some("hotelctl"));
    let _processes = process::fake().with("df *", DF);

    let response = app.get("/server").acting_as(&user).await;
    let page = response.assert_ok().assert_inertia();
    page.has("resources.load")
        .has_count("resources.load", 3)
        .has("resources.cpu.cores")
        .has("resources.cpu.usage")
        .has("resources.cpu.per_core")
        .has("resources.memory.cached")
        .has("resources.memory.swap_total")
        .has("resources.network.receive_rate")
        .has("resources.network.send_rate")
        .has("resources.processes.total")
        .has("resources.connections")
        .has("resources.host.kernel")
        .has("resources.uptime")
        .equals(
            "resources.disks",
            json!([
                { "mount": "/", "size": 501000000000u64, "used": 474000000000u64, "available": 2000000000u64 },
                { "mount": "/boot", "size": 1036000000u64, "used": 228000000u64, "available": 738000000u64 },
            ]),
        );

    let total = page.prop("resources.memory.total").and_then(Value::as_u64).unwrap_or(0);
    let available = page
        .prop("resources.memory.available")
        .and_then(Value::as_u64)
        .unwrap_or(u64::MAX);
    assert!(total > 0, "memory total is read");
    assert!(available <= total, "available memory fits in the total");

    Ok(())
}

#[laravel::test]
async fn the_dashboard_shows_the_server_resources_to_server_viewers(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ServerView]).await?;
    let _processes = process::fake().with("df *", DF);

    let response = app.get("/").acting_as(&user).await;
    let page = response.assert_ok().assert_inertia();
    page.component("Dashboard")
        .has("resources.cpu.usage")
        .has("resources.memory.total")
        .has("resources.network.receive_rate")
        .equals("resources.disks.0.mount", json!("/"));

    let cores = page.prop("resources.cpu.cores").and_then(Value::as_u64).unwrap_or(0);
    let per_core = page
        .prop("resources.cpu.per_core")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    assert!(cores > 0, "the core count is read");
    assert_eq!(per_core as u64, cores, "one usage value per core");

    let processes = page
        .prop("resources.processes.total")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    assert!(processes > 0, "the process count is read");
    let kernel = page.prop("resources.host.kernel").and_then(Value::as_str).unwrap_or("");
    assert!(!kernel.is_empty(), "the kernel version is read");

    Ok(())
}

#[laravel::test]
async fn the_dashboard_hides_the_server_resources_without_permission(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AuditView]).await?;
    let _processes = process::fake().with("df *", DF);

    app.get("/")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Dashboard")
        .equals("resources", Value::Null);

    Ok(())
}

#[laravel::test]
async fn services_without_a_control_command_use_systemd(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ServerView]).await?;
    services(&app, None);
    let processes = process::fake()
        .with("systemctl is-active emulator", "active\n")
        .with(
            "systemctl is-active db",
            process::result().output("inactive\n").exit_code(3),
        )
        .with("systemctl is-active web", "active\n")
        .with("df *", DF);

    app.get("/server")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("services.0.state", "running")
        .equals("services.1.state", "stopped");

    processes.assert_ran("systemctl is-active db");

    Ok(())
}

#[laravel::test]
async fn power_actions_run_the_control_command_for_the_service(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ServicesPower]).await?;
    services(&app, Some("hotelctl"));

    for action in ["start", "stop", "restart"] {
        let processes = process::fake();

        app.post("/server/services/db/power")
            .acting_as(&user)
            .from("/server")
            .form([("action", action)])
            .await
            .assert_redirect_to("/server")
            .assert_session_present("status")
            .assert_session_missing("error");

        processes.assert_ran(&format!("hotelctl {action} db"));

        app.assert_database_has(
            "audit_logs",
            json!({ "user_id": user.id, "action": format!("service.{action}"), "target": "db" }),
        )
        .await;
    }

    Ok(())
}

#[laravel::test]
async fn power_without_a_control_command_runs_systemctl(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ServicesPower]).await?;
    services(&app, None);
    let processes = process::fake();

    app.post("/server/services/web/power")
        .acting_as(&user)
        .from("/server")
        .form([("action", "restart")])
        .await
        .assert_redirect_to("/server")
        .assert_session_present("status");

    processes.assert_ran("systemctl restart web");

    Ok(())
}

#[laravel::test]
async fn power_on_an_unknown_service_gives_404(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ServicesPower]).await?;
    services(&app, Some("hotelctl"));
    let processes = process::fake();

    for name in ["plus-manager", "..", "db%20web"] {
        app.post(format!("/server/services/{name}/power"))
            .acting_as(&user)
            .form([("action", "stop")])
            .await
            .assert_not_found();
    }

    processes.assert_nothing_ran();
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn a_failed_power_action_flashes_the_error_and_writes_no_audit_row(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ServicesPower]).await?;
    services(&app, Some("hotelctl"));
    let _processes = process::fake().with(
        "hotelctl start db",
        process::result()
            .error_output("db did not listen on 127.0.0.1:3306\n")
            .exit_code(1),
    );

    app.post("/server/services/db/power")
        .acting_as(&user)
        .from("/server")
        .form([("action", "start")])
        .await
        .assert_redirect_to("/server")
        .assert_session_where("error", |error: String| error.contains("db did not listen"))
        .assert_session_missing("status");

    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn power_needs_the_services_power_permission(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[
        Permission::ServerView,
        Permission::ServicesLogs,
        Permission::EmulatorPower,
    ])
    .await?;
    services(&app, Some("hotelctl"));
    let processes = process::fake();

    app.post("/server/services/db/power")
        .acting_as(&user)
        .form([("action", "stop")])
        .await
        .assert_forbidden();

    processes.assert_nothing_ran();

    Ok(())
}

#[laravel::test]
async fn power_rejects_an_unknown_action(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ServicesPower]).await?;
    services(&app, Some("hotelctl"));
    let processes = process::fake();

    app.post("/server/services/db/power")
        .acting_as(&user)
        .from("/server")
        .form([("action", "logs")])
        .await
        .assert_redirect_back_with_errors(&["action"]);

    processes.assert_nothing_ran();

    Ok(())
}

#[laravel::test]
async fn the_logs_page_shows_the_last_lines_of_a_service(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ServicesLogs]).await?;
    services(&app, Some("hotelctl"));
    let processes = process::fake().with("hotelctl logs emulator", "line one\nline two\n");

    app.get("/server/services/emulator/logs")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Server/Logs")
        .equals("service", json!({ "name": "emulator", "label": "Emulator" }))
        .equals("log", "line one\nline two\n")
        .equals("read_error", Value::Null)
        .equals("error", Value::Null);

    processes.assert_ran("hotelctl logs emulator");

    Ok(())
}

#[laravel::test]
async fn logs_without_a_control_command_come_from_the_journal(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ServicesLogs]).await?;
    services(&app, None);
    let processes = process::fake().with("journalctl *", "journal line\n");

    app.get("/server/services/db/logs")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("log", "journal line\n");

    processes.assert_ran("journalctl -u db -n 200 --no-pager");

    Ok(())
}

#[laravel::test]
async fn a_failed_log_read_shows_the_error_on_the_page(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ServicesLogs]).await?;
    services(&app, Some("hotelctl"));
    let _processes = process::fake().with(
        "hotelctl logs db",
        process::result().error_output("No log for db\n").exit_code(1),
    );

    app.get("/server/services/db/logs")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("log", "")
        .equals("error", Value::Null)
        .equals("read_error", "No log for db");

    Ok(())
}

#[laravel::test]
async fn logs_need_the_logs_permission_and_a_known_service(app: Application) -> laravel::Result<()> {
    let viewer = admin_with(&[Permission::ServerView, Permission::ServicesPower]).await?;
    let reader = admin_with(&[Permission::ServicesLogs]).await?;
    services(&app, Some("hotelctl"));
    let processes = process::fake();

    app.get("/server/services/db/logs")
        .acting_as(&viewer)
        .await
        .assert_forbidden();
    app.get("/server/services/plus-manager/logs")
        .acting_as(&reader)
        .await
        .assert_not_found();

    processes.assert_nothing_ran();

    Ok(())
}

#[laravel::test]
async fn a_service_the_panel_needs_cannot_be_stopped(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ServicesPower]).await?;
    services_keeping(&app, "web, nginx");
    let processes = process::fake();

    app.post("/server/services/web/power")
        .acting_as(&user)
        .from("/server")
        .form([("action", "stop")])
        .await
        .assert_redirect_back_with_errors(&["action"])
        .assert_invalid_messages(&[(
            "action",
            "Web server cannot be stopped from the panel, because the panel needs it. Restart it instead.",
        )]);

    processes.assert_nothing_ran();
    app.assert_database_empty("audit_logs").await;

    for (name, action) in [("web", "start"), ("web", "restart"), ("db", "stop")] {
        app.post(format!("/server/services/{name}/power"))
            .acting_as(&user)
            .from("/server")
            .form([("action", action)])
            .await
            .assert_session_present("status");

        processes.assert_ran(&format!("hotelctl {action} {name}"));
    }

    Ok(())
}

#[laravel::test]
async fn the_server_page_says_which_services_can_be_stopped(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ServerView]).await?;
    services_keeping(&app, "web");
    let _processes = process::fake().with("df *", DF);

    app.get("/server")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("services.0.can_stop", true)
        .equals("services.1.can_stop", true)
        .equals("services.2.can_stop", false);

    Ok(())
}

#[laravel::test]
async fn the_server_page_keeps_the_list_order_of_many_services(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ServerView]).await?;
    let names: Vec<String> = (1..=12).map(|number| format!("svc{number:02}")).collect();
    app.swap(ServiceManager::new(
        ServicesConfig {
            control_command: Some("hotelctl".to_owned()),
            services: names
                .iter()
                .map(|name| format!("{name}=Service {name}"))
                .collect::<Vec<_>>()
                .join(","),
            keep_running: String::new(),
        },
        EmulatorConfig {
            service: "svc01".to_owned(),
        },
    ));
    let mut processes = process::fake().with("df *", DF);
    for (index, name) in names.iter().enumerate() {
        let code = if index % 3 == 0 { 0 } else { 3 };
        processes = processes.with(&format!("hotelctl status {name}"), process::result().exit_code(code));
    }

    let response = app.get("/server").acting_as(&user).await;
    let page = response.assert_ok().assert_inertia();
    page.has_count("services", 12);
    for (index, name) in names.iter().enumerate() {
        let state = if index % 3 == 0 { "running" } else { "stopped" };
        page.equals(&format!("services.{index}.name"), name.as_str())
            .equals(&format!("services.{index}.state"), state);
        processes.assert_ran(&format!("hotelctl status {name}"));
    }

    Ok(())
}

#[test]
fn a_rate_is_the_growth_per_second_over_the_time_that_passed() {
    assert_eq!(per_second(3000, 1000, Duration::from_secs(2)), 1000);
    assert_eq!(per_second(1500, 1000, Duration::from_millis(500)), 1000);
    assert_eq!(per_second(61_000, 1000, Duration::from_secs(60)), 1000);
    assert_eq!(
        per_second(1000, 3000, Duration::from_secs(1)),
        0,
        "a counter reset gives no rate"
    );
    assert_eq!(
        per_second(5000, 1000, Duration::ZERO),
        0,
        "no time passed gives no rate"
    );
}

#[test]
fn rates_are_measured_against_a_sample_that_is_old_enough() {
    let ages = |seconds: &[f64]| -> Vec<Duration> { seconds.iter().map(|age| Duration::from_secs_f64(*age)).collect() };

    assert_eq!(usable_sample(&ages(&[5.0])), Some(0));
    assert_eq!(
        usable_sample(&ages(&[5.0, 10.0])),
        Some(0),
        "the newest sample of at least 1 second"
    );
    assert_eq!(
        usable_sample(&ages(&[0.1, 5.1])),
        Some(1),
        "a sample of 100 ms is too young when an older one exists"
    );
    assert_eq!(
        usable_sample(&ages(&[0.4])),
        Some(0),
        "a sample of at least 250 ms is used when nothing older exists"
    );
    assert_eq!(
        usable_sample(&ages(&[0.3, 0.6])),
        Some(1),
        "the oldest one under 1 second"
    );
    assert_eq!(usable_sample(&ages(&[0.1])), None, "under 250 ms a new sample is taken");
    assert_eq!(usable_sample(&ages(&[0.1, 61.0])), None, "over 60 seconds is too old");
    assert_eq!(usable_sample(&ages(&[61.0, 120.0])), None);
    assert_eq!(usable_sample(&[]), None);
}

#[laravel::test]
async fn emulator_power_from_server_requires_both_permissions(app: Application) -> laravel::Result<()> {
    services(&app, Some("hotelctl"));
    let processes = process::fake();

    for permission in [Permission::ServicesPower, Permission::EmulatorPower] {
        let user = admin_with(&[permission]).await?;
        for action in ["start", "stop", "restart"] {
            app.post("/server/services/emulator/power")
                .acting_as(&user)
                .form([("action", action)])
                .await
                .assert_forbidden();
        }
    }
    processes.assert_nothing_ran();
    app.assert_database_empty("audit_logs").await;

    let user = admin_with(&[Permission::ServicesPower, Permission::EmulatorPower]).await?;
    app.post("/server/services/emulator/power")
        .acting_as(&user)
        .from("/server")
        .form([("action", "restart")])
        .await
        .assert_session_present("status");
    processes.assert_ran("hotelctl restart emulator");

    Ok(())
}

#[laravel::test]
async fn systemd_emulator_unit_names_use_the_same_permissions(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ServicesPower]).await?;
    app.swap(ServiceManager::new(
        ServicesConfig {
            control_command: None,
            services: "plusemu.service=Emulator".to_owned(),
            keep_running: String::new(),
        },
        EmulatorConfig {
            service: "plusemu".to_owned(),
        },
    ));
    let processes = process::fake();

    app.post("/server/services/plusemu.service/power")
        .acting_as(&user)
        .form([("action", "stop")])
        .await
        .assert_forbidden();

    processes.assert_nothing_ran();
    Ok(())
}

#[laravel::test]
async fn long_command_errors_are_bounded_in_the_session(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ServicesPower]).await?;
    services(&app, Some("hotelctl"));
    let _processes = process::fake().with(
        "hotelctl start db",
        process::result()
            .error_output("Database offline. ".repeat(1000))
            .exit_code(1),
    );

    app.post("/server/services/db/power")
        .acting_as(&user)
        .from("/server")
        .form([("action", "start")])
        .await
        .assert_session_where("error", |error: String| {
            error.starts_with("Database offline.") && error.len() <= 4096
        });
    Ok(())
}
