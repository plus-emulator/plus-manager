mod support;

use app::models::{Role, User};
use app::support::permissions::Permission;
use laravel::db::{self, col};
use laravel::model::create;
use laravel::testing::prelude::*;
use support::admin_with;

async fn permission_keys(role_id: u64) -> laravel::Result<Vec<String>> {
    db::table("role_permissions")
        .filter(col("role_id").eq(role_id))
        .order_by("permission")
        .pluck("permission")
        .await
}

#[laravel::test]
async fn the_roles_page_lists_roles_and_permission_options(app: Application) -> laravel::Result<()> {
    let actor = admin_with(&[Permission::RolesManage, Permission::PluginsView]).await?;
    let plugins = create!(Role::factory().with_permissions(&[Permission::PluginsView]) { name: "Plugins" }).await?;
    let audit = create!(Role::factory().with_permissions(&[Permission::AuditView]) { name: "Audit" }).await?;

    app.get("/roles")
        .acting_as(&actor)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Roles/Index")
        .has_count("roles", 3)
        .contains(
            "roles",
            json!({ "id": plugins.id, "name": "Plugins", "permissions": ["plugins.view"], "editable": true }),
        )
        .contains(
            "roles",
            json!({ "id": audit.id, "name": "Audit", "permissions": ["audit.view"], "editable": false }),
        )
        .equals(
            "permissions",
            json!([
                { "key": "emulator.view", "group": "Emulator", "label": "See the emulator status", "grantable": false },
                { "key": "emulator.power", "group": "Emulator", "label": "Start, stop and restart the emulator", "grantable": false },
                { "key": "emulator.reload", "group": "Emulator", "label": "Reload emulator data", "grantable": false },
                { "key": "plugins.view", "group": "Plugins", "label": "See the plugins", "grantable": true },
                { "key": "plugins.toggle", "group": "Plugins", "label": "Switch plugins on and off", "grantable": false },
                { "key": "plugins.install", "group": "Plugins", "label": "Upload and delete plugins. A plugin runs code on the server and in the client", "grantable": false },
                { "key": "admins.view", "group": "Admins", "label": "See the admins", "grantable": false },
                { "key": "admins.manage", "group": "Admins", "label": "Create, change and delete admins", "grantable": false },
                { "key": "roles.manage", "group": "Admins", "label": "Create, change and delete roles", "grantable": true },
                { "key": "audit.view", "group": "Audit", "label": "See the audit log", "grantable": false },
                { "key": "server.view", "group": "Server", "label": "See the server resources and services", "grantable": false },
                { "key": "services.power", "group": "Server", "label": "Start, stop and restart hotel services", "grantable": false },
                { "key": "services.logs", "group": "Server", "label": "Read service logs", "grantable": false },
                { "key": "webserver.view", "group": "Web server", "label": "See the web server sites and config", "grantable": false },
                { "key": "webserver.manage", "group": "Web server", "label": "Change the web server config", "grantable": false },
                { "key": "firewall.view", "group": "Firewall", "label": "See the firewall rules", "grantable": false },
                { "key": "firewall.manage", "group": "Firewall", "label": "Change the firewall rules and switch it on and off", "grantable": false },
                { "key": "assets.view", "group": "Assets", "label": "Browse the hotel assets", "grantable": false },
                { "key": "assets.manage", "group": "Assets", "label": "Upload and delete hotel assets", "grantable": false },
                { "key": "themes.view", "group": "Themes", "label": "See the themes", "grantable": false },
                { "key": "themes.manage", "group": "Themes", "label": "Upload, delete and choose themes", "grantable": false },
                { "key": "hotel.view", "group": "Hotel settings", "label": "See hotel settings", "grantable": false },
                { "key": "hotel.manage", "group": "Hotel settings", "label": "Change hotel settings", "grantable": false },
                { "key": "hotel_roles.view", "group": "Hotel roles", "label": "See the hotel roles and what each role may do", "grantable": false },
                { "key": "hotel_roles.manage", "group": "Hotel roles", "label": "Create, change and delete hotel roles. A role can give players staff powers in the hotel", "grantable": false },
                { "key": "database.view", "group": "Database", "label": "See database", "grantable": false },
                { "key": "database.browse", "group": "Database", "label": "Browse approved rows", "grantable": false },
                { "key": "database.query", "group": "Database", "label": "Run SELECT and preview permitted row changes in SQL", "grantable": false },
                { "key": "database.create", "group": "Database", "label": "Create approved rows with password confirmation", "grantable": false },
                { "key": "database.edit", "group": "Database", "label": "Edit hotel data, including prices and balances, with password confirmation", "grantable": false },
                { "key": "database.delete", "group": "Database", "label": "Delete one approved row with password confirmation", "grantable": false },
                { "key": "database.manage", "group": "Database", "label": "Check supported tables", "grantable": false },
                { "key": "database.analyze", "group": "Database", "label": "Refresh table statistics", "grantable": false },
                { "key": "furniture.view", "group": "Furniture", "label": "See furniture", "grantable": false },
                { "key": "furniture.manage", "group": "Furniture", "label": "Edit furniture and import asset bundles", "grantable": false },
                { "key": "catalogue.view", "group": "Catalogue", "label": "See catalogue", "grantable": false },
                { "key": "catalogue.manage", "group": "Catalogue", "label": "Edit pages, offers and prices", "grantable": false },
                { "key": "clothing.view", "group": "Clothing", "label": "See the clothing", "grantable": false },
                { "key": "clothing.manage", "group": "Clothing", "label": "Import clothing and change who can wear it", "grantable": false },
                { "key": "maintenance.view", "group": "Maintenance", "label": "See updates and backups", "grantable": false },
                { "key": "updates.manage", "group": "Maintenance", "label": "Check for and install updates", "grantable": false },
                { "key": "backups.create", "group": "Maintenance", "label": "Create backups", "grantable": false },
                { "key": "backups.restore", "group": "Maintenance", "label": "Restore the hotel database or assets", "grantable": false },
                { "key": "backups.delete", "group": "Maintenance", "label": "Delete R2 backups", "grantable": false },
            ]),
        );

    Ok(())
}

#[laravel::test]
async fn a_super_admin_can_grant_and_edit_everything(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let role = Role::factory()
        .with_permissions(&[Permission::AuditView])
        .create()
        .await?;

    app.get("/roles")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .each("roles", |role| role.equals("editable", true).etc())
        .each("permissions", |permission| permission.equals("grantable", true).etc());

    app.put(format!("/roles/{}", role.id))
        .acting_as(&owner)
        .from("/roles")
        .form([
            ("name", "Everything"),
            ("permissions[]", "admins.manage"),
            ("permissions[]", "audit.view"),
        ])
        .await
        .assert_redirect_to("/roles");

    assert_eq!(permission_keys(role.id).await?, ["admins.manage", "audit.view"]);

    Ok(())
}

#[laravel::test]
async fn the_roles_page_needs_the_roles_permission(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AdminsManage, Permission::AdminsView]).await?;

    app.get("/roles").acting_as(&user).await.assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn admins_create_a_role_with_permissions_they_hold(app: Application) -> laravel::Result<()> {
    let actor = admin_with(&[
        Permission::RolesManage,
        Permission::PluginsView,
        Permission::PluginsToggle,
    ])
    .await?;

    app.post("/roles")
        .acting_as(&actor)
        .from("/roles")
        .form([
            ("name", "Plugin team"),
            ("permissions[]", "plugins.view"),
            ("permissions[]", "plugins.toggle"),
        ])
        .await
        .assert_redirect_to("/roles")
        .assert_session_present("status");

    let role = Role::first_where(Role::name.eq("Plugin team"))
        .await?
        .expect("the role is created");
    assert_eq!(permission_keys(role.id).await?, ["plugins.toggle", "plugins.view"]);

    app.assert_database_has(
        "audit_logs",
        json!({
            "user_id": actor.id,
            "username": actor.username,
            "action": "roles.create",
            "target": "Plugin team",
            "ip": "127.0.0.1",
        }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn a_role_may_have_no_permissions(app: Application) -> laravel::Result<()> {
    let actor = admin_with(&[Permission::RolesManage]).await?;

    app.post("/roles")
        .acting_as(&actor)
        .from("/roles")
        .form([("name", "Guests")])
        .await
        .assert_redirect_to("/roles");

    let role = Role::first_where(Role::name.eq("Guests"))
        .await?
        .expect("the role is created");
    assert!(permission_keys(role.id).await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn creating_a_role_validates_the_input(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    create!(Role::factory() { name: "Taken" }).await?;

    app.post("/roles")
        .acting_as(&owner)
        .from("/roles")
        .form([("name", "")])
        .await
        .assert_redirect_back_with_errors(&["name"]);

    app.post("/roles")
        .acting_as(&owner)
        .from("/roles")
        .form([("name", "Taken")])
        .await
        .assert_redirect_back_with_errors(&["name"]);

    app.post("/roles")
        .acting_as(&owner)
        .from("/roles")
        .form([("name", "Odd"), ("permissions[]", "hotel.everything")])
        .await
        .assert_redirect_back();

    app.assert_database_missing("roles", json!({ "name": "Odd" })).await;
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn a_role_holder_cannot_give_a_role_a_permission_they_lack(app: Application) -> laravel::Result<()> {
    let actor = admin_with(&[Permission::RolesManage, Permission::PluginsView]).await?;
    let role = Role::factory()
        .with_permissions(&[Permission::PluginsView])
        .create()
        .await?;

    app.post("/roles")
        .acting_as(&actor)
        .form([("name", "Auditors"), ("permissions[]", "audit.view")])
        .await
        .assert_forbidden();

    app.assert_database_missing("roles", json!({ "name": "Auditors" }))
        .await;

    app.put(format!("/roles/{}", role.id))
        .acting_as(&actor)
        .form([
            ("name", role.name.as_str()),
            ("permissions[]", "plugins.view"),
            ("permissions[]", "audit.view"),
        ])
        .await
        .assert_forbidden();

    assert_eq!(permission_keys(role.id).await?, ["plugins.view"]);
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn a_role_holder_cannot_edit_a_role_with_a_permission_they_lack(app: Application) -> laravel::Result<()> {
    let actor = admin_with(&[Permission::RolesManage, Permission::PluginsView]).await?;
    let role = create!(Role::factory().with_permissions(&[Permission::PluginsView, Permission::AuditView]) {
        name: "Mixed",
    })
    .await?;

    app.put(format!("/roles/{}", role.id))
        .acting_as(&actor)
        .form([("name", "Plugins only"), ("permissions[]", "plugins.view")])
        .await
        .assert_forbidden();

    assert_eq!(Role::find_or_fail(role.id).await?.name, "Mixed");
    assert_eq!(permission_keys(role.id).await?, ["audit.view", "plugins.view"]);
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn a_role_holder_cannot_delete_a_role_with_a_permission_they_lack(app: Application) -> laravel::Result<()> {
    let actor = admin_with(&[Permission::RolesManage]).await?;
    let role = Role::factory()
        .with_permissions(&[Permission::AuditView])
        .create()
        .await?;

    app.delete(format!("/roles/{}", role.id))
        .acting_as(&actor)
        .await
        .assert_forbidden();

    app.assert_model_exists(&role).await;
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn admins_update_a_role_within_their_permissions(app: Application) -> laravel::Result<()> {
    let actor = admin_with(&[
        Permission::RolesManage,
        Permission::PluginsView,
        Permission::PluginsToggle,
    ])
    .await?;
    let role = create!(Role::factory().with_permissions(&[Permission::PluginsView]) { name: "Plugins" }).await?;

    app.put(format!("/roles/{}", role.id))
        .acting_as(&actor)
        .from("/roles")
        .form([("name", "Plugin switchers"), ("permissions[]", "plugins.toggle")])
        .await
        .assert_redirect_to("/roles")
        .assert_session_present("status");

    assert_eq!(Role::find_or_fail(role.id).await?.name, "Plugin switchers");
    assert_eq!(permission_keys(role.id).await?, ["plugins.toggle"]);

    app.assert_database_has(
        "audit_logs",
        json!({ "user_id": actor.id, "username": actor.username, "action": "roles.update", "ip": "127.0.0.1" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn updating_a_role_validates_the_name(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let role = create!(Role::factory() { name: "Mine" }).await?;
    create!(Role::factory() { name: "Taken" }).await?;

    app.put(format!("/roles/{}", role.id))
        .acting_as(&owner)
        .from("/roles")
        .form([("name", "Taken")])
        .await
        .assert_redirect_back_with_errors(&["name"]);

    app.put(format!("/roles/{}", role.id))
        .acting_as(&owner)
        .from("/roles")
        .form([("name", "Mine")])
        .await
        .assert_redirect_back_without_errors();

    Ok(())
}

#[laravel::test]
async fn admins_delete_a_role(app: Application) -> laravel::Result<()> {
    let actor = admin_with(&[Permission::RolesManage, Permission::PluginsView]).await?;
    let role = Role::factory()
        .with_permissions(&[Permission::PluginsView])
        .create()
        .await?;
    let holder = User::factory().with_roles(std::slice::from_ref(&role)).create().await?;

    app.delete(format!("/roles/{}", role.id))
        .acting_as(&actor)
        .from("/roles")
        .await
        .assert_redirect_to("/roles")
        .assert_session_present("status");

    app.assert_model_missing(&role).await;
    app.assert_model_exists(&holder).await;
    app.assert_database_missing("role_permissions", json!({ "role_id": role.id }))
        .await;
    app.assert_database_missing("role_user", json!({ "role_id": role.id }))
        .await;
    app.assert_database_has(
        "audit_logs",
        json!({ "user_id": actor.id, "username": actor.username, "action": "roles.delete", "ip": "127.0.0.1" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn unknown_roles_give_404(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;

    app.put("/roles/999999")
        .acting_as(&owner)
        .form([("name", "Nobody")])
        .await
        .assert_not_found();

    app.delete("/roles/999999").acting_as(&owner).await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn role_writes_require_current_management_rights(app: Application) -> laravel::Result<()> {
    let actor = User::factory().super_admin().create().await?;
    let mut current = User::find_or_fail(actor.id).await?;
    current.update().is_super_admin(false).await?;

    app.post("/roles")
        .acting_as(&actor)
        .from("/roles")
        .form([("name", "Editors")])
        .await
        .assert_forbidden();

    app.assert_database_empty("roles").await;
    Ok(())
}
