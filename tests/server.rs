use std::io;

use app::config::emulator::EmulatorConfig;
use app::config::server::ServicesConfig;
use app::models::{Role, User};
use app::services::system::ServiceManager;
use app::support::permissions::Permission;
use laravel::process;
use laravel::testing::prelude::*;
use serde_json::Value;

async fn admin_with(permissions: &[Permission]) -> laravel::Result<User> {
    let role = Role::factory().with_permissions(permissions).create().await?;

    User::factory().with_roles(&[role]).create().await
}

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
                { "name": "emulator", "label": "Emulator", "state": "running" },
                { "name": "db", "label": "Database", "state": "stopped" },
                { "name": "web", "label": "Web server", "state": "unknown" },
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
        .equals("error", "No log for db");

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
