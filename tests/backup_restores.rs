mod support;

use app::models::User;
use app::services::maintenance::Maintenance;
use app::support::permissions::Permission;
use laravel::process;
use laravel::testing::prelude::*;
use support::admin_with;

const HELPER: &str = "/usr/bin/sudo -n /usr/local/sbin/plus-manager-maintenance";
const FULL: &str = "20261207-120000-123456789";

fn with_r2() -> Application {
    app::testing::configure()
        .with_envs([("R2_BUCKET", "hotel"), ("R2_CONFIG", "private.conf")])
        .create()
}

fn restore(id: &str) -> String {
    format!("/backups/{id}/restores")
}

fn status() -> String {
    format!("{HELPER} status")
}

fn starts() -> String {
    format!("{HELPER} start *")
}

fn ready() -> String {
    json!({"backups":[], "last":null, "r2":true, "recover":true, "bucket":"hotel"}).to_string()
}

#[laravel::test]
async fn restoring_needs_a_login_and_the_restore_permission(app: Application) -> laravel::Result<()> {
    app.swap(Maintenance::new(true));
    let viewer = admin_with(&[Permission::MaintenanceView, Permission::BackupsDelete]).await?;
    let restorer = admin_with(&[Permission::BackupsRestore]).await?;
    let processes = process::fake();
    app.post(restore(FULL)).await.assert_redirect_to("/login");
    for user in [&viewer, &restorer] {
        app.post(restore(FULL))
            .acting_as(user)
            .form([
                ("parts", "database"),
                ("confirmation", "RESTORE"),
                ("current_password", "password"),
            ])
            .await
            .assert_forbidden();
    }
    processes.assert_nothing_ran();
    Ok(())
}

#[laravel::test(app = with_r2)]
async fn starts_the_selected_restore_and_audits_it(app: Application) -> laravel::Result<()> {
    app.swap(Maintenance::new(true));
    let owner = User::factory().super_admin().create().await?;
    let database = format!("{FULL}-database");
    let files = format!("{FULL}-files");
    for (id, parts) in [
        (FULL, "database"),
        (FULL, "assets"),
        (FULL, "all"),
        (database.as_str(), "database"),
        (files.as_str(), "assets"),
    ] {
        let processes = process::fake().with(&status(), ready());
        app.post(restore(id))
            .acting_as(&owner)
            .from("/backups")
            .form([
                ("parts", parts),
                ("confirmation", "RESTORE"),
                ("current_password", "password"),
            ])
            .await
            .assert_redirect_to("/maintenance")
            .assert_session_present("status")
            .assert_session_missing("error");
        processes.assert_ran(&format!("{HELPER} start recover {id} {parts}"));
        app.assert_database_has(
            "audit_logs",
            json!({"user_id":owner.id, "action":"backups.restore", "target":format!("{id} {parts}")}),
        )
        .await;
    }
    Ok(())
}

#[laravel::test]
async fn refuses_unconfirmed_restores_and_data_the_backup_lacks(app: Application) -> laravel::Result<()> {
    app.swap(Maintenance::new(true));
    let owner = User::factory().super_admin().create().await?;
    let database = format!("{FULL}-database");
    let files = format!("{FULL}-files");
    let processes = process::fake();
    for (id, parts, confirmation, password, field) in [
        (FULL, "database", "", "password", "confirmation"),
        (FULL, "all", "restore", "password", "confirmation"),
        (FULL, "all", "RESTORE", "", "current_password"),
        (FULL, "all", "RESTORE", "wrong-password", "current_password"),
        (FULL, "files", "RESTORE", "password", "parts"),
        (FULL, "", "RESTORE", "password", "parts"),
        (database.as_str(), "assets", "RESTORE", "password", "parts"),
        (database.as_str(), "all", "RESTORE", "password", "parts"),
        (files.as_str(), "database", "RESTORE", "password", "parts"),
        (files.as_str(), "all", "RESTORE", "password", "parts"),
    ] {
        app.post(restore(id))
            .acting_as(&owner)
            .from("/backups")
            .form([
                ("parts", parts),
                ("confirmation", confirmation),
                ("current_password", password),
            ])
            .await
            .assert_redirect_back_with_errors(&[field]);
    }
    processes.assert_nothing_ran();
    app.assert_database_missing("audit_logs", json!({"action":"backups.restore"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn only_installer_archives_can_be_restored(app: Application) -> laravel::Result<()> {
    app.swap(Maintenance::new(true));
    let owner = User::factory().super_admin().create().await?;
    let processes = process::fake();
    for id in [
        "--help",
        "20261207-120000",
        "20250101-010000-123",
        "20261207-120000-12345678X",
        "20261207-120000-123456789-other",
        "20261207-120000-123456789-files-files",
        "20261207-120000-123456789.tar",
    ] {
        app.post(restore(id))
            .acting_as(&owner)
            .form([
                ("parts", "database"),
                ("confirmation", "RESTORE"),
                ("current_password", "password"),
            ])
            .await
            .assert_not_found();
    }
    processes.assert_nothing_ran();
    Ok(())
}

#[laravel::test(app = with_r2)]
async fn a_restore_cannot_start_while_maintenance_is_off_or_busy(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let send = || {
        app.post(restore(FULL)).acting_as(&owner).from("/backups").form([
            ("parts", "database"),
            ("confirmation", "RESTORE"),
            ("current_password", "password"),
        ])
    };
    app.swap(Maintenance::new(false));
    let processes = process::fake();
    send()
        .await
        .assert_redirect_to("/backups")
        .assert_session_present("error")
        .assert_session_missing("status");
    processes.assert_nothing_ran();

    app.swap(Maintenance::new(true));
    let _processes = process::fake()
        .with(&status(), ready())
        .with(&starts(), process::result().exit_code(75));
    send()
        .await
        .assert_redirect_to("/backups")
        .assert_session_where("error", |message: String| message.contains("Another job"))
        .assert_session_missing("status");
    app.assert_database_missing("audit_logs", json!({"action":"backups.restore"}))
        .await;
    app.assert_database_missing("audit_logs", json!({"action":"maintenance.unconfirmed"}))
        .await;
    Ok(())
}

#[laravel::test(app = with_r2)]
async fn an_unconfirmed_restore_is_audited_without_exposing_output(app: Application) -> laravel::Result<()> {
    app.swap(Maintenance::new(true));
    let owner = User::factory().super_admin().create().await?;
    let _processes = process::fake()
        .with(&status(), ready())
        .with(&starts(), process::result().exit_code(1).error_output("secret"));
    app.post(restore(FULL))
        .acting_as(&owner)
        .from("/backups")
        .form([
            ("parts", "all"),
            ("confirmation", "RESTORE"),
            ("current_password", "password"),
        ])
        .await
        .assert_redirect_to("/backups")
        .assert_session_where("error", |message: String| !message.contains("secret"))
        .assert_session_missing("status");
    app.assert_database_has(
        "audit_logs",
        json!({"user_id":owner.id, "action":"maintenance.unconfirmed", "target":format!("backups.restore {FULL} all")}),
    )
    .await;
    app.assert_database_missing("audit_logs", json!({"action":"backups.restore"}))
        .await;
    Ok(())
}

#[laravel::test(app = with_r2)]
async fn a_restore_needs_a_helper_that_reads_the_listed_bucket(app: Application) -> laravel::Result<()> {
    app.swap(Maintenance::new(true));
    let owner = User::factory().super_admin().create().await?;
    for helper in [
        json!({"backups":[], "last":null, "r2":true, "recover":true, "bucket":"other"}),
        json!({"backups":[], "last":null, "r2":true, "recover":true}),
        json!({"backups":[], "last":null, "r2":true, "recover":false, "bucket":"hotel"}),
        json!({"backups":[], "last":null, "actions":["backup"], "r2":true}),
    ] {
        let processes = process::fake().with(&status(), helper.to_string());
        app.post(restore(FULL))
            .acting_as(&owner)
            .from("/backups")
            .form([
                ("parts", "database"),
                ("confirmation", "RESTORE"),
                ("current_password", "password"),
            ])
            .await
            .assert_redirect_to("/backups")
            .assert_session_where("error", |message: String| message.contains("cannot restore"))
            .assert_session_missing("status");
        processes.assert_not_ran(&starts());
    }
    app.assert_database_missing("audit_logs", json!({"action":"backups.restore"}))
        .await;
    app.assert_database_missing("audit_logs", json!({"action":"maintenance.unconfirmed"}))
        .await;
    Ok(())
}

#[laravel::test]
async fn a_restore_needs_an_r2_bucket_in_the_panel(app: Application) -> laravel::Result<()> {
    app.swap(Maintenance::new(true));
    let owner = User::factory().super_admin().create().await?;
    let processes = process::fake().with(&status(), ready());
    app.post(restore(FULL))
        .acting_as(&owner)
        .from("/backups")
        .form([
            ("parts", "database"),
            ("confirmation", "RESTORE"),
            ("current_password", "password"),
        ])
        .await
        .assert_redirect_to("/backups")
        .assert_session_where("error", |message: String| message.contains("cannot restore"))
        .assert_session_missing("status");
    processes.assert_nothing_ran();
    app.assert_database_missing("audit_logs", json!({"action":"backups.restore"}))
        .await;
    Ok(())
}

#[laravel::test(app = with_r2)]
async fn the_page_offers_restores_only_when_the_helper_supports_them(app: Application) -> laravel::Result<()> {
    let viewer = admin_with(&[Permission::MaintenanceView]).await?;
    for (helper, offered) in [
        (
            json!({"backups":[], "last":null, "r2":true, "recover":true, "bucket":"hotel"}),
            true,
        ),
        (
            json!({"backups":[], "last":null, "r2":true, "recover":true, "bucket":"other"}),
            false,
        ),
        (json!({"backups":[], "last":null, "r2":true, "recover":true}), false),
        (
            json!({"backups":[], "last":null, "r2":true, "recover":false, "bucket":"hotel"}),
            false,
        ),
        (
            json!({"backups":[], "last":null, "actions":["backup"], "r2":true}),
            false,
        ),
    ] {
        app.swap(Maintenance::new(true));
        let _processes = process::fake().with(&status(), helper.to_string());
        app.get("/backups")
            .acting_as(&viewer)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("restore", offered);
    }
    app.swap(Maintenance::new(false));
    let processes = process::fake();
    app.get("/backups")
        .acting_as(&viewer)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("restore", false);
    processes.assert_nothing_ran();
    Ok(())
}
