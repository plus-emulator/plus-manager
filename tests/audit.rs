use app::models::{AuditLog, Role, User};
use app::support::permissions::Permission;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;

async fn admin_with(permissions: &[Permission]) -> laravel::Result<User> {
    let role = Role::factory().with_permissions(permissions).create().await?;

    User::factory().with_roles(&[role]).create().await
}

#[laravel::test]
async fn the_audit_log_lists_entries_newest_first_fifty_per_page(app: Application) -> laravel::Result<()> {
    let viewer = admin_with(&[Permission::AuditView]).await?;
    let mut entries = Vec::new();

    for number in 0..55 {
        app.travel(1.minutes());
        entries.push(
            create!(AuditLog::factory() {
                username: format!("admin{number}"),
                action: "roles.create",
                target: Some(format!("Role {number}")),
                ip: Some("10.0.0.7"),
            })
            .await?,
        );
    }
    let newest = &entries[54];
    let fifth = &entries[4];

    app.get("/audit")
        .acting_as(&viewer)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Audit/Index")
        .equals("entries.total", 55)
        .equals("entries.per_page", 50)
        .equals("entries.current_page", 1)
        .has_count("entries.data", 50)
        .first("entries.data", |entry| {
            entry
                .equals("id", newest.id)
                .equals("username", "admin54")
                .equals("action", "roles.create")
                .equals("target", "Role 54")
                .equals("ip", "10.0.0.7")
                .has("created_at")
        });

    app.get("/audit?page=2")
        .acting_as(&viewer)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("entries.current_page", 2)
        .has_count("entries.data", 5)
        .equals("entries.data.0.id", fifth.id)
        .equals("entries.data.4.id", entries[0].id);

    Ok(())
}

#[laravel::test]
async fn audit_entries_may_have_no_target_and_no_ip(app: Application) -> laravel::Result<()> {
    let viewer = admin_with(&[Permission::AuditView]).await?;
    create!(AuditLog::factory() {
        username: "system",
        action: "auth.logout",
        target: None::<String>,
        ip: None::<String>,
    })
    .await?;

    app.get("/audit")
        .acting_as(&viewer)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("entries.data.0.username", "system")
        .equals("entries.data.0.target", Value::Null)
        .equals("entries.data.0.ip", Value::Null);

    Ok(())
}

#[laravel::test]
async fn the_audit_log_needs_the_audit_permission(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[
        Permission::AdminsView,
        Permission::AdminsManage,
        Permission::RolesManage,
    ])
    .await?;

    app.get("/audit").acting_as(&user).await.assert_forbidden();

    Ok(())
}
