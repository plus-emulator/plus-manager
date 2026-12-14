mod support;

use app::services::maintenance::Maintenance;
use app::support::permissions::Permission;
use laravel::process;
use laravel::testing::prelude::*;
use support::admin_with;

const COMMAND: &str = "/usr/bin/sudo -n /usr/local/sbin/plus-manager-maintenance";
const BACKUP: &str = "20261212-041234-123456789";

#[laravel::test]
async fn maintenance_needs_a_login_and_its_own_permission(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::ServerView]).await?;
    app.swap(Maintenance::new(true));
    let processes = process::fake();

    app.get("/maintenance").await.assert_redirect_to("/login");
    app.post("/maintenance").await.assert_redirect_to("/login");
    app.get("/maintenance").acting_as(&user).await.assert_forbidden();
    app.post("/maintenance").acting_as(&user).await.assert_forbidden();
    processes.assert_nothing_ran();

    Ok(())
}

#[laravel::test]
async fn maintenance_shows_only_safe_status_and_listed_backups(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::MaintenanceView]).await?;
    app.swap(Maintenance::new(true));
    let status = json!({
        "backups": [{"id": BACKUP, "bytes": 42, "assets": true}],
        "rollback": BACKUP,
        "last": {"action":"check", "state":"available", "started": 123, "output":"secret"},
        "password": "secret"
    });
    let _processes = process::fake().with(&format!("{COMMAND} status"), status.to_string());
    app.get("/maintenance")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Maintenance/Index")
        .equals(
            "maintenance",
            json!({
                "backups": [{"id": BACKUP, "bytes": 42, "assets": true}],
                "last": {"action":"check", "state":"available", "started": 123}
            }),
        );

    Ok(())
}

#[laravel::test]
async fn maintenance_cannot_run_without_the_installed_helper(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::MaintenanceView, Permission::UpdatesManage]).await?;
    app.swap(Maintenance::new(false));
    let processes = process::fake();
    app.get("/maintenance")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("configured", json!(false))
        .equals("maintenance", json!(null));
    app.post("/maintenance")
        .acting_as(&user)
        .from("/maintenance")
        .form([("action", "check")])
        .await
        .assert_session_present("error");
    processes.assert_nothing_ran();

    Ok(())
}

#[laravel::test]
async fn maintenance_viewers_cannot_run_or_restore_backups(app: Application) -> laravel::Result<()> {
    app.swap(Maintenance::new(true));
    let viewer = admin_with(&[Permission::MaintenanceView]).await?;
    let creator = admin_with(&[Permission::MaintenanceView, Permission::BackupsCreate]).await?;
    let processes = process::fake();
    for action in ["check", "update", "backup", "restore", "assets"] {
        app.post("/maintenance")
            .acting_as(&viewer)
            .form([("action", action)])
            .await
            .assert_forbidden();
    }
    app.post("/maintenance")
        .acting_as(&creator)
        .form([("action", "restore"), ("target", BACKUP), ("confirmation", "RESTORE")])
        .await
        .assert_forbidden();
    processes.assert_nothing_ran();

    Ok(())
}

#[laravel::test]
async fn maintenance_refuses_unconfirmed_changes_and_invalid_targets(app: Application) -> laravel::Result<()> {
    app.swap(Maintenance::new(true));
    let user = admin_with(&[
        Permission::MaintenanceView,
        Permission::UpdatesManage,
        Permission::BackupsCreate,
        Permission::BackupsRestore,
    ])
    .await?;
    let processes = process::fake();
    for (action, target, confirmation, field) in [
        ("other", "", "", "action"),
        ("update", "", "", "confirmation"),
        ("rollback", BACKUP, "ROLLBACK", "action"),
        ("restore", BACKUP, "", "confirmation"),
        ("assets", BACKUP, "yes", "confirmation"),
        ("restore", "../../etc", "RESTORE", "target"),
        ("restore", "--help", "RESTORE", "target"),
        ("assets", "20261212-041234-12345678X", "RESTORE", "target"),
        ("rollback", "", "ROLLBACK", "action"),
        ("update", BACKUP, "UPDATE", "target"),
        ("backup", "files database", "", "target"),
        ("backup", "--help", "", "target"),
        ("restore", "20261212-041234-123-files", "RESTORE", "target"),
        ("recover", BACKUP, "RESTORE", "target"),
        ("recover", "", "RESTORE", "target"),
    ] {
        app.post("/maintenance")
            .acting_as(&user)
            .from("/maintenance")
            .form([("action", action), ("target", target), ("confirmation", confirmation)])
            .await
            .assert_redirect_back_with_errors(&[field]);
    }
    processes.assert_nothing_ran();

    Ok(())
}

#[laravel::test]
async fn maintenance_starts_only_the_confirmed_job_and_audits_its_target(app: Application) -> laravel::Result<()> {
    app.swap(Maintenance::new(true));
    let user = admin_with(&[
        Permission::MaintenanceView,
        Permission::UpdatesManage,
        Permission::BackupsCreate,
        Permission::BackupsRestore,
    ])
    .await?;
    for (action, target, confirmation) in [
        ("check", "", ""),
        ("backup", "", ""),
        ("backup", "database", ""),
        ("backup", "files", ""),
        ("update", "", "UPDATE"),
        ("restore", BACKUP, "RESTORE"),
        ("assets", BACKUP, "RESTORE"),
    ] {
        let processes = process::fake();
        app.post("/maintenance")
            .acting_as(&user)
            .from("/maintenance")
            .form([("action", action), ("target", target), ("confirmation", confirmation)])
            .await
            .assert_redirect_to("/maintenance")
            .assert_session_present("status")
            .assert_session_missing("error");
        processes.assert_ran(format!("{COMMAND} start {action} {target}").trim_end());
        app.assert_database_has("audit_logs", json!({"user_id":user.id, "action":format!("maintenance.{action}"), "target":(!target.is_empty()).then_some(target)})).await;
    }

    Ok(())
}

#[laravel::test]
async fn failed_maintenance_does_not_expose_command_output(app: Application) -> laravel::Result<()> {
    app.swap(Maintenance::new(true));
    let user = admin_with(&[Permission::MaintenanceView, Permission::BackupsCreate]).await?;
    let _processes = process::fake().with("*", process::result().exit_code(1).error_output("secret"));
    app.post("/maintenance")
        .acting_as(&user)
        .from("/maintenance")
        .form([("action", "backup")])
        .await
        .assert_session_where("error", |message: String| !message.contains("secret"))
        .assert_session_missing("status");

    Ok(())
}

#[laravel::test]
async fn an_unconfirmed_job_is_audited_without_claiming_success(app: Application) -> laravel::Result<()> {
    app.swap(Maintenance::new(true));
    let user = admin_with(&[Permission::MaintenanceView, Permission::BackupsRestore]).await?;
    let _processes = process::fake().with("*", process::result().exit_code(1));
    app.post("/maintenance")
        .acting_as(&user)
        .from("/maintenance")
        .form([("action", "restore"), ("target", BACKUP), ("confirmation", "RESTORE")])
        .await
        .assert_session_present("error")
        .assert_session_missing("status");
    app.assert_database_has(
        "audit_logs",
        json!({
            "user_id":user.id, "action":"maintenance.unconfirmed", "target":format!("maintenance.restore {BACKUP}")
        }),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn backup_only_hosts_report_their_supported_actions(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::MaintenanceView]).await?;
    app.swap(Maintenance::new(true));
    let status = json!({
        "actions":["backup"], "retention":7, "selective":true, "r2":true,
        "backups":[{"id":BACKUP, "scope":"files", "bytes":42, "assets":true}],
        "last":{"action":"backup", "scope":"database", "state":"upload_failed", "started":123}
    });
    let _processes = process::fake().with(&format!("{COMMAND} status"), status.to_string());
    app.get("/maintenance")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("maintenance", status);
    Ok(())
}

#[laravel::test]
async fn maintenance_reports_r2_restores_and_what_they_replaced(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::MaintenanceView]).await?;
    app.swap(Maintenance::new(true));
    for state in ["running", "succeeded", "missing", "failed"] {
        let status = json!({
            "selective":true, "r2":true, "recover":true, "backups":[],
            "last":{"action":"recover", "parts":"database", "state":state, "started":123}
        });
        let mut reported = status.clone();
        reported["bucket"] = json!("hotel");
        let _processes = process::fake().with(&format!("{COMMAND} status"), reported.to_string());
        app.get("/maintenance")
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("maintenance", status);
    }
    Ok(())
}
