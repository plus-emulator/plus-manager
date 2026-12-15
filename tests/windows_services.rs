mod support;

use std::io;
use support::admin_with;

use app::config::emulator::EmulatorConfig;
use app::config::server::ServicesConfig;
use app::services::system::{ServiceHost, ServiceManager};
use app::support::permissions::Permission;
use laravel::process::{self, ProcessFake};
use laravel::testing::prelude::*;
use serde_json::Value;

fn windows_services(app: &Application, control_command: Option<&str>) {
    app.swap(ServiceManager::on(
        ServiceHost::Windows,
        ServicesConfig {
            control_command: control_command.map(str::to_owned),
            services: "PlusEMU=Emulator, MariaDB=Database".to_owned(),
            keep_running: String::new(),
        },
        EmulatorConfig {
            service: "PlusEMU".to_owned(),
        },
    ));
}

fn powershell_ran(processes: &ProcessFake, cmdlet: &str, service: &str) -> bool {
    processes.ran().iter().any(|process| {
        let command = process.command();
        command.starts_with("powershell.exe ") && command.contains(cmdlet) && command.contains(service)
    })
}

fn linux_command_ran(processes: &ProcessFake) -> bool {
    processes.ran().iter().any(|process| {
        let command = process.command();
        command.starts_with("systemctl") || command.starts_with("journalctl")
    })
}

#[laravel::test]
async fn emulator_power_actions_on_windows_run_the_matching_powershell_cmdlet(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorPower]).await?;
    windows_services(&app, None);

    for (action, cmdlet) in [
        ("start", "Start-Service"),
        ("stop", "Stop-Service"),
        ("restart", "Restart-Service"),
    ] {
        let processes = process::fake();

        app.post("/emulator/power")
            .acting_as(&user)
            .from("/emulator")
            .form([("action", action)])
            .await
            .assert_redirect_to("/emulator")
            .assert_session_present("status")
            .assert_session_missing("error");

        assert!(
            powershell_ran(&processes, cmdlet, "PlusEMU"),
            "{action} did not run {cmdlet} for PlusEMU"
        );
        assert_eq!(processes.ran().len(), 1);
        assert!(!linux_command_ran(&processes));
    }

    app.assert_database_count("audit_logs", 3).await;

    Ok(())
}

#[laravel::test]
async fn a_listed_service_on_windows_restarts_with_powershell(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ServicesPower]).await?;
    windows_services(&app, None);
    let processes = process::fake();

    app.post("/server/services/MariaDB/power")
        .acting_as(&user)
        .from("/server")
        .form([("action", "restart")])
        .await
        .assert_redirect_to("/server")
        .assert_session_has("status", "Database is restarted.");

    assert!(powershell_ran(&processes, "Restart-Service", "MariaDB"));
    assert!(!linux_command_ran(&processes));

    Ok(())
}

#[laravel::test]
async fn the_windows_service_state_comes_from_get_service(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorView]).await?;
    windows_services(&app, None);
    let cases = [
        (process::result().output("Running\r\n"), "running"),
        (process::result().output("StartPending\r\n"), "running"),
        (process::result().output("Stopped\r\n"), "stopped"),
        (process::result().output("StopPending\r\n"), "stopped"),
        (process::result().output("Paused\r\n"), "unknown"),
        (
            process::result().error_output("Cannot find any service\n").exit_code(1),
            "unknown",
        ),
        (process::result().failed_to_start(io::ErrorKind::NotFound), "unknown"),
    ];

    for (result, service) in cases {
        let processes = process::fake().with("powershell.exe *", result);

        app.get("/emulator")
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("emulator.service", service);

        assert!(powershell_ran(&processes, "Get-Service", "PlusEMU"));
        assert!(!linux_command_ran(&processes));
    }

    Ok(())
}

#[laravel::test]
async fn a_failed_windows_power_action_flashes_the_windows_error_and_writes_no_audit_row(
    app: Application,
) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorPower]).await?;
    windows_services(&app, None);
    let _processes = process::fake().with(
        "powershell.exe *",
        process::result()
            .error_output("Cannot open PlusEMU service on computer '.'.\r\n")
            .exit_code(1),
    );

    app.post("/emulator/power")
        .acting_as(&user)
        .from("/emulator")
        .form([("action", "start")])
        .await
        .assert_redirect_to("/emulator")
        .assert_session_has("error", "Cannot open PlusEMU service on computer '.'.")
        .assert_session_missing("status");

    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn the_logs_page_on_windows_explains_that_logs_are_unavailable(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ServicesLogs]).await?;
    windows_services(&app, None);
    let processes = process::fake();

    app.get("/server/services/PlusEMU/logs")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("log", "")
        .equals("error", Value::Null)
        .equals("read_error", "Service logs are not available on Windows.");

    processes.assert_nothing_ran();

    Ok(())
}

#[laravel::test]
async fn a_control_command_replaces_powershell_on_windows(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorPower]).await?;
    windows_services(&app, Some("hotelctl"));
    let processes = process::fake();

    app.post("/emulator/power")
        .acting_as(&user)
        .from("/emulator")
        .form([("action", "restart")])
        .await
        .assert_redirect_to("/emulator")
        .assert_session_present("status");

    processes.assert_ran("hotelctl restart PlusEMU");
    assert_eq!(processes.ran().len(), 1);

    Ok(())
}

#[laravel::test]
async fn an_invalid_service_name_never_reaches_powershell(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::EmulatorView, Permission::EmulatorPower]).await?;
    let processes = process::fake();

    for name in ["", "-invalid", "not a service", "invalid/name", "a'b", "a;b", "$(x)"] {
        app.swap(ServiceManager::on(
            ServiceHost::Windows,
            ServicesConfig {
                control_command: None,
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
    processes.assert_nothing_ran();

    Ok(())
}
