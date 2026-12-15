mod support;

use app::models::User;
use app::support::permissions::Permission;
use laravel::process;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use support::admin_with;

const LINUX: &str = "20261207-120000-123456789";
const WINDOWS: &str = "20250101-010000-123";
const LIST: &str = "rclone --config private.conf lsjson --use-server-modtime --files-only r2:hotel/plusemu";
const STAT: &str =
    "rclone --config private.conf lsjson --use-server-modtime --stat r2:hotel/plusemu/20250101-010000-123.tar";
const DELETE: &str = "rclone --config private.conf deletefile r2:hotel/plusemu/20250101-010000-123.tar";

fn with_r2() -> Application {
    app::testing::configure()
        .with_envs([("R2_BUCKET", "hotel"), ("R2_CONFIG", "private.conf")])
        .create()
}

fn object(id: &str, uploaded: &str) -> serde_json::Value {
    json!({"Path": format!("{id}.tar"), "Size": 42, "ModTime": uploaded, "IsDir": false, "Metadata": "private"})
}

#[laravel::test(app = with_r2)]
async fn backup_routes_require_login_and_permission(app: Application) -> laravel::Result<()> {
    let viewer = admin_with(&[Permission::MaintenanceView]).await?;
    let user = admin_with(&[Permission::ServerView]).await?;
    let processes = process::fake();
    app.get("/backups").await.assert_redirect_to("/login");
    app.get("/backups").acting_as(&user).await.assert_forbidden();
    app.delete(format!("/backups/{WINDOWS}"))
        .acting_as(&viewer)
        .await
        .assert_forbidden();
    processes.assert_nothing_ran();
    Ok(())
}

#[laravel::test(app = with_r2)]
async fn opens_the_page_before_contacting_r2(app: Application) -> laravel::Result<()> {
    let viewer = admin_with(&[Permission::MaintenanceView]).await?;
    let processes = process::fake().with(LIST, "[]");
    let page = app
        .get("/backups")
        .acting_as(&viewer)
        .await
        .assert_ok()
        .assert_inertia();
    processes.assert_nothing_ran();
    page.component("Backups/Index")
        .equals("bucket", "hotel")
        .missing("backups")
        .deferred("default", &["backups"]);
    page.load_deferred_props().await.equals("backups", json!([]));
    processes.assert_ran(LIST);
    Ok(())
}

#[laravel::test]
async fn unconfigured_storage_needs_no_deferred_request(app: Application) -> laravel::Result<()> {
    let viewer = admin_with(&[Permission::MaintenanceView]).await?;
    let processes = process::fake();
    app.get("/backups")
        .acting_as(&viewer)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("configured", false)
        .equals("backups", json!(null));
    processes.assert_nothing_ran();
    Ok(())
}

#[laravel::test(app = with_r2)]
async fn lists_installer_archives_by_upload_time_without_exposing_metadata(app: Application) -> laravel::Result<()> {
    let viewer = admin_with(&[Permission::MaintenanceView]).await?;
    app.travel_to("2026-12-14T12:00:00Z".parse::<Timestamp>()?);
    let list = json!([
        object(LINUX, "2026-12-07T12:00:00Z"),
        object(&format!("{LINUX}-database"), "2026-12-07T12:00:02Z"),
        object(&format!("{LINUX}-files"), "2026-12-07T12:00:03Z"),
        object("other", "2026-12-06T12:00:00Z"),
        object(WINDOWS, "2026-12-07T12:00:01Z")
    ]);
    let _processes = process::fake().with(LIST, list.to_string());
    app.get("/backups")
        .acting_as(&viewer)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Backups/Index")
        .equals("configured", json!(true))
        .load_deferred_props()
        .await
        .equals(
            "backups",
            json!([
                {"id":format!("{LINUX}-files"), "bytes":42, "uploaded":1796644803, "protected":true},
                {"id":format!("{LINUX}-database"), "bytes":42, "uploaded":1796644802, "protected":true},
                {"id":WINDOWS, "bytes":42, "uploaded":1796644801, "protected":true},
                {"id":LINUX, "bytes":42, "uploaded":1796644800, "protected":false}
            ]),
        );
    Ok(())
}

#[laravel::test(app = with_r2)]
async fn deletion_checks_the_remote_upload_time_even_for_old_names(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    app.travel_to("2026-12-14T12:00:00Z".parse::<Timestamp>()?);
    for uploaded in ["2026-12-07T12:00:00.001Z", "2027-01-01T00:00:00Z", "invalid"] {
        let processes = process::fake().with(STAT, object(WINDOWS, uploaded).to_string());
        app.delete(format!("/backups/{WINDOWS}"))
            .acting_as(&owner)
            .from("/backups")
            .await
            .assert_session_present("error")
            .assert_session_missing("status");
        processes.assert_ran(STAT).assert_not_ran(DELETE);
    }
    app.assert_database_missing("audit_logs", json!({"action":"backups.delete"}))
        .await;
    Ok(())
}

#[laravel::test(app = with_r2)]
async fn deletes_and_audits_at_exactly_seven_days(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    app.travel_to("2026-12-14T12:00:00Z".parse::<Timestamp>()?);
    let processes = process::fake()
        .with(STAT, object(WINDOWS, "2026-12-07T12:00:00Z").to_string())
        .with(DELETE, "");
    app.delete(format!("/backups/{WINDOWS}"))
        .acting_as(&owner)
        .from("/backups")
        .await
        .assert_session_present("status")
        .assert_session_missing("error");
    processes.assert_ran_in_order([STAT, DELETE]);
    app.assert_database_has(
        "audit_logs",
        json!({"user_id":owner.id,"action":"backups.delete","target":WINDOWS}),
    )
    .await;
    Ok(())
}

#[laravel::test(app = with_r2)]
async fn invalid_backup_names_never_reach_rclone(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let processes = process::fake();
    for id in [
        "--help",
        "20261207-120000-123.tar",
        "20261207-120000-12345678X",
        "20261207-120000-123456789-files-files",
        "20261207-120000-123-files",
        "20261207-120000-123456789-other",
    ] {
        app.delete(format!("/backups/{id}"))
            .acting_as(&owner)
            .await
            .assert_not_found();
    }
    processes.assert_nothing_ran();
    Ok(())
}

#[laravel::test(app = with_r2)]
async fn remote_failures_do_not_expose_secrets_or_claim_deletion(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let processes = process::fake().with("*", process::result().exit_code(1).error_output("secret"));
    app.get("/backups")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("configured", json!(true))
        .load_deferred_props()
        .await
        .equals("backups", json!(null));
    app.delete(format!("/backups/{WINDOWS}"))
        .acting_as(&owner)
        .from("/backups")
        .await
        .assert_session_where("error", |msg: String| !msg.contains("secret"))
        .assert_session_missing("status");
    processes.assert_not_ran(DELETE);
    Ok(())
}

#[laravel::test(app = with_r2)]
async fn missing_upload_time_cannot_be_treated_as_an_old_object(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let processes = process::fake()
        .with(STAT, object(WINDOWS, "0001-01-01T00:00:00Z").to_string())
        .with(DELETE, "");
    app.delete(format!("/backups/{WINDOWS}"))
        .acting_as(&owner)
        .from("/backups")
        .await
        .assert_session_present("error")
        .assert_session_missing("status");
    processes.assert_not_ran(DELETE);
    Ok(())
}

fn with_nightly() -> Application {
    app::testing::configure()
        .with_envs([
            ("R2_BUCKET", "hotel"),
            ("R2_CONFIG", "private.conf"),
            ("R2_NIGHTLY", "true"),
        ])
        .create()
}

#[laravel::test(app = with_nightly)]
async fn shows_only_complete_legacy_backups_and_keeps_them_read_only(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let id = "20261214-040000";
    let mut files = vec![];
    for file in ["database.sql.gz", "hotel.tar.gz", "settings.tar.gz"] {
        files.push(json!({"Path":format!("{id}/{file}"), "Size": 12, "ModTime":"2026-12-07T12:00:00Z","IsDir":false}));
    }
    files.push(
        json!({"Path":"20261214-160000/database.sql.gz", "Size": 5, "ModTime":"2026-12-07T13:00:00Z","IsDir":false}),
    );
    let processes = process::fake().with(LIST, "[]").with(
        "rclone --config private.conf lsjson --use-server-modtime --files-only --recursive r2:hotel/nightly",
        json!(files).to_string(),
    );
    app.get("/backups")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .load_deferred_props()
        .await
        .equals(
            "backups",
            json!([{"id":id,"bytes":36,"uploaded":1796644800,"protected":false,"legacy":true}]),
        );
    app.delete(format!("/backups/{id}"))
        .acting_as(&owner)
        .await
        .assert_not_found();
    processes.assert_not_ran("*deletefile*");
    Ok(())
}

#[laravel::test(app = with_r2)]
async fn partial_backups_have_the_same_seven_day_protection(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    app.travel_to("2026-12-14T12:00:00Z".parse::<Timestamp>()?);
    let id = format!("{LINUX}-files");
    let stat = STAT.replace(WINDOWS, &id);
    let delete = DELETE.replace(WINDOWS, &id);
    let processes = process::fake().with(&stat, object(&id, "2026-12-08T12:00:00Z").to_string());
    app.delete(format!("/backups/{id}"))
        .acting_as(&owner)
        .from("/backups")
        .await
        .assert_session_present("error");
    processes.assert_ran(&stat).assert_not_ran(&delete);
    Ok(())
}
