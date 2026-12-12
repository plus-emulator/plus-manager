mod support;

use app::models::{Role, User};
use app::support::permissions::Permission;
use laravel::hash;
use laravel::model::create;
use laravel::testing::prelude::*;
use support::admin_with;

async fn role_ids(user: &User) -> laravel::Result<Vec<u64>> {
    let mut user = User::find_or_fail(user.id).await?;
    user.load(User::roles).await?;

    let mut ids: Vec<u64> = user.roles.iter().map(|role| role.id).collect();
    ids.sort();

    Ok(ids)
}

#[laravel::test]
async fn the_admins_page_lists_admins_and_assignable_roles(app: Application) -> laravel::Result<()> {
    let plugins = create!(Role::factory().with_permissions(&[Permission::PluginsView]) { name: "Plugins" }).await?;
    let audit = create!(Role::factory().with_permissions(&[Permission::AuditView]) { name: "Audit" }).await?;
    let empty = create!(Role::factory() { name: "Empty" }).await?;
    let viewer_role = create!(Role::factory().with_permissions(&[Permission::AdminsView, Permission::PluginsView]) {
        name: "Viewers",
    })
    .await?;
    let viewer =
        create!(User::factory().with_roles(std::slice::from_ref(&viewer_role)) { name: "Mia", username: "mia" })
            .await?;
    let owner = create!(User::factory().super_admin() { name: "Owner", username: "owner" }).await?;

    app.get("/admins")
        .acting_as(&viewer)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Admins/Index")
        .has_count("admins", 2)
        .contains(
            "admins",
            json!({
                "id": viewer.id, "name": "Mia", "username": "mia", "is_super_admin": false,
                "editable": false, "login_editable": false, "super_admin_editable": false, "deletable": false,
                "roles": [{ "id": viewer_role.id, "name": "Viewers" }],
            }),
        )
        .contains(
            "admins",
            json!({
                "id": owner.id, "name": "Owner", "username": "owner", "is_super_admin": true, "roles": [],
                "editable": false, "login_editable": false, "super_admin_editable": false, "deletable": false,
            }),
        )
        .has_count("roles", 4)
        .contains(
            "roles",
            json!({ "id": plugins.id, "name": "Plugins", "assignable": true }),
        )
        .contains("roles", json!({ "id": audit.id, "name": "Audit", "assignable": false }))
        .contains("roles", json!({ "id": empty.id, "name": "Empty", "assignable": true }))
        .contains(
            "roles",
            json!({ "id": viewer_role.id, "name": "Viewers", "assignable": true }),
        );

    Ok(())
}

#[laravel::test]
async fn the_admins_page_limits_login_changes_and_deletion_by_permission(app: Application) -> laravel::Result<()> {
    let manage = Role::factory()
        .with_permissions(&[Permission::AdminsView, Permission::AdminsManage])
        .create()
        .await?;
    let audit = Role::factory()
        .with_permissions(&[Permission::AuditView])
        .create()
        .await?;
    let actor = create!(User::factory().with_roles(std::slice::from_ref(&manage)) { username: "manager" }).await?;
    create!(User::factory().with_roles(&[manage, audit]) { username: "auditor" }).await?;
    create!(User::factory().super_admin() { username: "owner" }).await?;
    create!(User::factory() { username: "staff" }).await?;

    app.get("/admins")
        .acting_as(&actor)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("admins.0.username", "auditor")
        .equals("admins.0.editable", true)
        .equals("admins.0.login_editable", false)
        .equals("admins.0.super_admin_editable", false)
        .equals("admins.0.deletable", false)
        .equals("admins.1.username", "manager")
        .equals("admins.1.editable", true)
        .equals("admins.1.login_editable", true)
        .equals("admins.1.deletable", false)
        .equals("admins.2.username", "owner")
        .equals("admins.2.editable", false)
        .equals("admins.2.login_editable", false)
        .equals("admins.2.deletable", false)
        .equals("admins.3.username", "staff")
        .equals("admins.3.editable", true)
        .equals("admins.3.login_editable", true)
        .equals("admins.3.deletable", true);

    Ok(())
}

#[laravel::test]
async fn the_admins_page_keeps_the_last_super_admin_and_prevents_self_deletion(
    app: Application,
) -> laravel::Result<()> {
    let owner = create!(User::factory().super_admin() { username: "owner" }).await?;
    create!(User::factory() { username: "staff" }).await?;

    app.get("/admins")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("admins.0.editable", true)
        .equals("admins.0.login_editable", true)
        .equals("admins.0.super_admin_editable", false)
        .equals("admins.0.deletable", false)
        .equals("admins.1.super_admin_editable", true);

    create!(User::factory().super_admin() { username: "second" }).await?;
    app.get("/admins")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("admins.0.super_admin_editable", true)
        .equals("admins.0.deletable", false)
        .equals("admins.1.username", "second")
        .equals("admins.1.super_admin_editable", true)
        .equals("admins.1.deletable", true);

    Ok(())
}

#[laravel::test]
async fn the_admins_page_needs_the_view_permission(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[Permission::AdminsManage]).await?;

    app.get("/admins").acting_as(&user).await.assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn admins_create_an_admin_with_roles(app: Application) -> laravel::Result<()> {
    let actor = admin_with(&[Permission::AdminsManage, Permission::PluginsView]).await?;
    let role = Role::factory()
        .with_permissions(&[Permission::PluginsView])
        .create()
        .await?;
    let role_id = role.id.to_string();

    app.post("/admins")
        .acting_as(&actor)
        .from("/admins")
        .form([
            ("name", "Noah Kim"),
            ("username", "NoahK"),
            ("password", "a-long-password"),
            ("password_confirmation", "a-long-password"),
            ("is_super_admin", "0"),
            ("roles[]", role_id.as_str()),
        ])
        .await
        .assert_redirect_to("/admins")
        .assert_session_present("status");

    let created = User::first_where(User::username.eq("noahk"))
        .await?
        .expect("the admin is created");
    assert_eq!(created.name, "Noah Kim");
    assert!(!created.is_super_admin);
    assert!(hash::check("a-long-password", &created.password).await);
    assert_eq!(role_ids(&created).await?, vec![role.id]);

    app.assert_database_has(
        "audit_logs",
        json!({
            "user_id": actor.id,
            "username": actor.username,
            "action": "admins.create",
            "target": "noahk",
            "ip": "127.0.0.1",
        }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn creating_an_admin_validates_the_input(app: Application) -> laravel::Result<()> {
    let actor = admin_with(&[Permission::AdminsManage]).await?;
    create!(User::factory() { username: "taken" }).await?;

    app.post("/admins")
        .acting_as(&actor)
        .from("/admins")
        .form([("name", ""), ("username", ""), ("password", "")])
        .await
        .assert_redirect_back_with_errors(&["name", "username", "password"]);

    app.post("/admins")
        .acting_as(&actor)
        .from("/admins")
        .form([
            ("name", "Someone"),
            ("username", "Taken"),
            ("password", "a-long-password"),
            ("password_confirmation", "a-long-password"),
        ])
        .await
        .assert_redirect_back_with_errors(&["username"]);

    app.post("/admins")
        .acting_as(&actor)
        .from("/admins")
        .form([
            ("name", "Someone"),
            ("username", "someone"),
            ("password", "a-long-password"),
            ("password_confirmation", "another-password"),
        ])
        .await
        .assert_redirect_back_with_errors(&["password"]);

    app.assert_database_count("users", 2).await;
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn an_admin_manager_cannot_assign_a_role_with_a_permission_they_lack(app: Application) -> laravel::Result<()> {
    let actor = admin_with(&[Permission::AdminsManage]).await?;
    let role = Role::factory()
        .with_permissions(&[Permission::AuditView])
        .create()
        .await?;
    let role_id = role.id.to_string();

    app.post("/admins")
        .acting_as(&actor)
        .form([
            ("name", "Noah"),
            ("username", "noah"),
            ("password", "a-long-password"),
            ("password_confirmation", "a-long-password"),
            ("roles[]", role_id.as_str()),
        ])
        .await
        .assert_forbidden();

    app.assert_database_missing("users", json!({ "username": "noah" }))
        .await;

    let target = User::factory().create().await?;
    app.put(format!("/admins/{}", target.id))
        .acting_as(&actor)
        .form([
            ("name", target.name.as_str()),
            ("username", target.username.as_str()),
            ("roles[]", role_id.as_str()),
        ])
        .await
        .assert_forbidden();

    assert!(role_ids(&target).await?.is_empty());
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn an_admin_manager_cannot_remove_a_role_with_a_permission_they_lack(app: Application) -> laravel::Result<()> {
    let actor = admin_with(&[Permission::AdminsManage]).await?;
    let role = Role::factory()
        .with_permissions(&[Permission::AuditView])
        .create()
        .await?;
    let target = User::factory().with_roles(std::slice::from_ref(&role)).create().await?;

    app.put(format!("/admins/{}", target.id))
        .acting_as(&actor)
        .form([("name", target.name.as_str()), ("username", target.username.as_str())])
        .await
        .assert_forbidden();

    assert_eq!(role_ids(&target).await?, vec![role.id]);
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn an_admin_manager_may_keep_a_role_they_cannot_assign(app: Application) -> laravel::Result<()> {
    let actor = admin_with(&[Permission::AdminsManage]).await?;
    let role = Role::factory()
        .with_permissions(&[Permission::AuditView])
        .create()
        .await?;
    let target = User::factory().with_roles(std::slice::from_ref(&role)).create().await?;
    let role_id = role.id.to_string();

    app.put(format!("/admins/{}", target.id))
        .acting_as(&actor)
        .from("/admins")
        .form([
            ("name", "Renamed"),
            ("username", target.username.as_str()),
            ("roles[]", role_id.as_str()),
        ])
        .await
        .assert_redirect_to("/admins");

    assert_eq!(User::find_or_fail(target.id).await?.name, "Renamed");
    assert_eq!(role_ids(&target).await?, vec![role.id]);

    Ok(())
}

#[laravel::test]
async fn admins_update_an_admin(app: Application) -> laravel::Result<()> {
    let actor = admin_with(&[Permission::AdminsManage, Permission::PluginsView, Permission::AuditView]).await?;
    let old_role = Role::factory()
        .with_permissions(&[Permission::PluginsView])
        .create()
        .await?;
    let new_role = Role::factory()
        .with_permissions(&[Permission::AuditView])
        .create()
        .await?;
    let target = User::factory().with_roles(&[old_role]).create().await?;
    let new_role_id = new_role.id.to_string();

    app.put(format!("/admins/{}", target.id))
        .acting_as(&actor)
        .from("/admins")
        .form([
            ("name", "New Name"),
            ("username", "NewName"),
            ("is_super_admin", "0"),
            ("roles[]", new_role_id.as_str()),
        ])
        .await
        .assert_redirect_to("/admins")
        .assert_session_present("status");

    let updated = User::find_or_fail(target.id).await?;
    assert_eq!(updated.name, "New Name");
    assert_eq!(updated.username, "newname");
    assert!(hash::check("password", &updated.password).await);
    assert_eq!(role_ids(&updated).await?, vec![new_role.id]);

    app.assert_database_has(
        "audit_logs",
        json!({ "user_id": actor.id, "username": actor.username, "action": "admins.update", "ip": "127.0.0.1" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn admins_set_a_new_password_for_an_admin(app: Application) -> laravel::Result<()> {
    let actor = admin_with(&[Permission::AdminsManage]).await?;
    let target = User::factory().create().await?;

    app.put(format!("/admins/{}", target.id))
        .acting_as(&actor)
        .from("/admins")
        .form([
            ("name", target.name.as_str()),
            ("username", target.username.as_str()),
            ("password", "a-fresh-password"),
            ("password_confirmation", "a-fresh-password"),
        ])
        .await
        .assert_redirect_to("/admins");

    let updated = User::find_or_fail(target.id).await?;
    assert!(hash::check("a-fresh-password", &updated.password).await);

    app.put(format!("/admins/{}", target.id))
        .acting_as(&actor)
        .from("/admins")
        .form([
            ("name", target.name.as_str()),
            ("username", target.username.as_str()),
            ("password", "another-password"),
            ("password_confirmation", "does-not-match"),
        ])
        .await
        .assert_redirect_back_with_errors(&["password"]);

    Ok(())
}

#[laravel::test]
async fn admins_cannot_reset_their_own_password_on_the_admins_page(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let manager = admin_with(&[Permission::AdminsManage]).await?;

    for user in [owner, manager] {
        app.put(format!("/admins/{}", user.id))
            .acting_as(&user)
            .from("/admins")
            .form([
                ("name", "Changed"),
                ("username", user.username.as_str()),
                ("is_super_admin", if user.is_super_admin { "1" } else { "0" }),
                ("password", "a-fresh-password"),
                ("password_confirmation", "a-fresh-password"),
            ])
            .await
            .assert_forbidden();

        let unchanged = User::find_or_fail(user.id).await?;
        assert_eq!(unchanged.name, user.name);
        assert!(hash::check("password", &unchanged.password).await);
    }

    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn resetting_another_admins_password_ends_sessions_and_remembered_logins(
    app: Application,
) -> laravel::Result<()> {
    let actor = admin_with(&[Permission::AdminsManage]).await?;
    let target = create!(User::factory() { username: "mia" }).await?;
    let login = app
        .post("/login")
        .form([("username", "mia"), ("password", "password"), ("remember", "1")])
        .await;
    login.assert_authenticated_as(&target);
    let remember = login.cookie("remember_web").expect("remember cookie");
    app.get("/account").with_cookies_from(&login).await.assert_ok();
    app.get("/account").cookie("remember_web", &remember).await.assert_ok();

    app.put(format!("/admins/{}", target.id))
        .acting_as(&actor)
        .from("/admins")
        .form([
            ("name", target.name.as_str()),
            ("username", "mia"),
            ("password", "a-fresh-password"),
            ("password_confirmation", "a-fresh-password"),
        ])
        .await
        .assert_redirect_to("/admins")
        .assert_session_present("status");

    app.get("/account")
        .with_cookies_from(&login)
        .await
        .assert_redirect_to("/login");
    app.get("/account")
        .cookie("remember_web", &remember)
        .await
        .assert_redirect_to("/login");
    app.post("/login")
        .form([("username", "mia"), ("password", "a-fresh-password")])
        .await
        .assert_authenticated_as(&target);

    Ok(())
}

#[laravel::test]
async fn updating_an_admin_validates_the_input(app: Application) -> laravel::Result<()> {
    let actor = admin_with(&[Permission::AdminsManage]).await?;
    let target = User::factory().create().await?;
    create!(User::factory() { username: "taken" }).await?;

    app.put(format!("/admins/{}", target.id))
        .acting_as(&actor)
        .from("/admins")
        .form([("name", ""), ("username", "")])
        .await
        .assert_redirect_back_with_errors(&["name", "username"]);

    app.put(format!("/admins/{}", target.id))
        .acting_as(&actor)
        .from("/admins")
        .form([("name", "Someone"), ("username", "taken")])
        .await
        .assert_redirect_back_with_errors(&["username"]);

    app.put(format!("/admins/{}", target.id))
        .acting_as(&actor)
        .from("/admins")
        .form([("name", "Same"), ("username", target.username.as_str())])
        .await
        .assert_redirect_back_without_errors();

    Ok(())
}

#[laravel::test]
async fn only_a_super_admin_can_create_a_super_admin(app: Application) -> laravel::Result<()> {
    let manager = admin_with(&[Permission::AdminsManage]).await?;
    let owner = User::factory().super_admin().create().await?;
    let form = [
        ("name", "Second Owner"),
        ("username", "second"),
        ("password", "a-long-password"),
        ("password_confirmation", "a-long-password"),
        ("is_super_admin", "1"),
    ];

    app.post("/admins")
        .acting_as(&manager)
        .form(form)
        .await
        .assert_forbidden();
    app.assert_database_missing("users", json!({ "username": "second" }))
        .await;

    app.post("/admins")
        .acting_as(&owner)
        .from("/admins")
        .form(form)
        .await
        .assert_redirect_to("/admins");

    let created = User::first_where(User::username.eq("second"))
        .await?
        .expect("the admin is created");
    assert!(created.is_super_admin);

    Ok(())
}

#[laravel::test]
async fn only_a_super_admin_can_set_the_super_admin_flag(app: Application) -> laravel::Result<()> {
    let manager = admin_with(&[Permission::AdminsManage]).await?;
    let owner = User::factory().super_admin().create().await?;
    let target = User::factory().create().await?;
    let form = [
        ("name", target.name.as_str()),
        ("username", target.username.as_str()),
        ("is_super_admin", "1"),
    ];

    app.put(format!("/admins/{}", target.id))
        .acting_as(&manager)
        .form(form)
        .await
        .assert_forbidden();
    assert!(!User::find_or_fail(target.id).await?.is_super_admin);

    app.put(format!("/admins/{}", target.id))
        .acting_as(&owner)
        .from("/admins")
        .form(form)
        .await
        .assert_redirect_to("/admins");
    assert!(User::find_or_fail(target.id).await?.is_super_admin);

    Ok(())
}

#[laravel::test]
async fn only_a_super_admin_can_change_or_delete_a_super_admin(app: Application) -> laravel::Result<()> {
    let manager = admin_with(&[Permission::AdminsManage]).await?;
    let owner = create!(User::factory().super_admin() { name: "Owner" }).await?;
    let second = User::factory().super_admin().create().await?;

    app.put(format!("/admins/{}", second.id))
        .acting_as(&manager)
        .form([
            ("name", "Changed"),
            ("username", second.username.as_str()),
            ("is_super_admin", "1"),
        ])
        .await
        .assert_forbidden();

    app.put(format!("/admins/{}", second.id))
        .acting_as(&manager)
        .form([
            ("name", second.name.as_str()),
            ("username", second.username.as_str()),
            ("is_super_admin", "0"),
        ])
        .await
        .assert_forbidden();

    app.delete(format!("/admins/{}", second.id))
        .acting_as(&manager)
        .await
        .assert_forbidden();

    let unchanged = User::find_or_fail(second.id).await?;
    assert_eq!(unchanged.name, second.name);
    assert!(unchanged.is_super_admin);
    app.assert_database_empty("audit_logs").await;

    app.put(format!("/admins/{}", second.id))
        .acting_as(&owner)
        .from("/admins")
        .form([
            ("name", second.name.as_str()),
            ("username", second.username.as_str()),
            ("is_super_admin", "0"),
        ])
        .await
        .assert_redirect_to("/admins");
    assert!(!User::find_or_fail(second.id).await?.is_super_admin);

    Ok(())
}

#[laravel::test]
async fn a_super_admin_can_delete_another_super_admin(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let second = User::factory().super_admin().create().await?;

    app.delete(format!("/admins/{}", second.id))
        .acting_as(&owner)
        .from("/admins")
        .await
        .assert_redirect_to("/admins");

    app.assert_model_missing(&second).await;

    Ok(())
}

#[laravel::test]
async fn the_last_super_admin_keeps_the_flag(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;

    app.put(format!("/admins/{}", owner.id))
        .acting_as(&owner)
        .from("/admins")
        .form([
            ("name", owner.name.as_str()),
            ("username", owner.username.as_str()),
            ("is_super_admin", "0"),
        ])
        .await
        .assert_redirect_back_with_errors(&["is_super_admin"]);

    assert!(User::find_or_fail(owner.id).await?.is_super_admin);
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn nobody_can_delete_their_own_account(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    User::factory().super_admin().create().await?;
    let manager = admin_with(&[Permission::AdminsManage]).await?;

    app.delete(format!("/admins/{}", owner.id))
        .acting_as(&owner)
        .await
        .assert_forbidden();

    app.delete(format!("/admins/{}", manager.id))
        .acting_as(&manager)
        .await
        .assert_forbidden();

    app.assert_model_exists(&owner).await;
    app.assert_model_exists(&manager).await;
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn admins_delete_an_admin(app: Application) -> laravel::Result<()> {
    let actor = admin_with(&[Permission::AdminsManage]).await?;
    let target = User::factory().create().await?;

    app.delete(format!("/admins/{}", target.id))
        .acting_as(&actor)
        .from("/admins")
        .await
        .assert_redirect_to("/admins")
        .assert_session_present("status");

    app.assert_model_missing(&target).await;
    app.assert_database_has(
        "audit_logs",
        json!({ "user_id": actor.id, "username": actor.username, "action": "admins.delete", "ip": "127.0.0.1" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn audit_rows_keep_the_username_after_the_actor_is_deleted(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let actor = create!(User::factory().super_admin() { username: "leaver" }).await?;
    let target = User::factory().create().await?;

    app.delete(format!("/admins/{}", target.id))
        .acting_as(&actor)
        .from("/admins")
        .await
        .assert_redirect_to("/admins");

    app.delete(format!("/admins/{}", actor.id))
        .acting_as(&owner)
        .from("/admins")
        .await
        .assert_redirect_to("/admins");

    app.assert_database_has(
        "audit_logs",
        json!({ "user_id": null, "username": "leaver", "action": "admins.delete" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn unknown_admins_give_404(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;

    app.put("/admins/999999")
        .acting_as(&owner)
        .form([("name", "Nobody"), ("username", "nobody")])
        .await
        .assert_not_found();

    app.delete("/admins/999999").acting_as(&owner).await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn an_admin_manager_cannot_set_the_password_of_an_admin_with_a_permission_they_lack(
    app: Application,
) -> laravel::Result<()> {
    let actor = admin_with(&[Permission::AdminsManage]).await?;
    let role = Role::factory()
        .with_permissions(&[Permission::EmulatorPower])
        .create()
        .await?;
    let target = User::factory().with_roles(std::slice::from_ref(&role)).create().await?;
    let role_id = role.id.to_string();

    app.put(format!("/admins/{}", target.id))
        .acting_as(&actor)
        .form([
            ("name", target.name.as_str()),
            ("username", target.username.as_str()),
            ("password", "a-new-long-password"),
            ("password_confirmation", "a-new-long-password"),
            ("roles[]", role_id.as_str()),
        ])
        .await
        .assert_forbidden();

    let unchanged = User::find_or_fail(target.id).await?;
    assert!(!hash::check("a-new-long-password", &unchanged.password).await);
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn an_admin_manager_cannot_change_the_username_of_an_admin_with_a_permission_they_lack(
    app: Application,
) -> laravel::Result<()> {
    let actor = admin_with(&[Permission::AdminsManage]).await?;
    let role = Role::factory()
        .with_permissions(&[Permission::EmulatorPower])
        .create()
        .await?;
    let target = create!(User::factory().with_roles(std::slice::from_ref(&role)) { username: "tom" }).await?;
    let role_id = role.id.to_string();

    app.put(format!("/admins/{}", target.id))
        .acting_as(&actor)
        .form([
            ("name", target.name.as_str()),
            ("username", "taken-over"),
            ("roles[]", role_id.as_str()),
        ])
        .await
        .assert_forbidden();

    assert_eq!(User::find_or_fail(target.id).await?.username, "tom");
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn an_admin_manager_cannot_delete_an_admin_with_a_permission_they_lack(app: Application) -> laravel::Result<()> {
    let actor = admin_with(&[Permission::AdminsManage]).await?;
    let role = Role::factory()
        .with_permissions(&[Permission::EmulatorPower])
        .create()
        .await?;
    let target = User::factory().with_roles(std::slice::from_ref(&role)).create().await?;

    app.delete(format!("/admins/{}", target.id))
        .acting_as(&actor)
        .await
        .assert_forbidden();

    app.assert_model_exists(&target).await;
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn an_admin_manager_sets_the_password_of_an_admin_whose_permissions_they_hold(
    app: Application,
) -> laravel::Result<()> {
    let actor = admin_with(&[Permission::AdminsManage, Permission::PluginsView]).await?;
    let role = Role::factory()
        .with_permissions(&[Permission::PluginsView])
        .create()
        .await?;
    let target = User::factory().with_roles(std::slice::from_ref(&role)).create().await?;
    let role_id = role.id.to_string();

    app.put(format!("/admins/{}", target.id))
        .acting_as(&actor)
        .from("/admins")
        .form([
            ("name", target.name.as_str()),
            ("username", target.username.as_str()),
            ("password", "a-new-long-password"),
            ("password_confirmation", "a-new-long-password"),
            ("roles[]", role_id.as_str()),
        ])
        .await
        .assert_redirect_to("/admins");

    let changed = User::find_or_fail(target.id).await?;
    assert!(hash::check("a-new-long-password", &changed.password).await);

    Ok(())
}

#[laravel::test]
async fn the_same_role_sent_twice_is_assigned_once(app: Application) -> laravel::Result<()> {
    let actor = admin_with(&[Permission::AdminsManage, Permission::PluginsView]).await?;
    let role = Role::factory()
        .with_permissions(&[Permission::PluginsView])
        .create()
        .await?;
    let role_id = role.id.to_string();

    app.post("/admins")
        .acting_as(&actor)
        .from("/admins")
        .form([
            ("name", "Noah"),
            ("username", "noah"),
            ("password", "a-long-password"),
            ("password_confirmation", "a-long-password"),
            ("roles[]", role_id.as_str()),
            ("roles[]", role_id.as_str()),
        ])
        .await
        .assert_redirect_to("/admins");

    let created = User::first_where(User::username.eq("noah"))
        .await?
        .expect("the admin is created");
    assert_eq!(role_ids(&created).await?, vec![role.id]);

    Ok(())
}

#[laravel::test]
async fn admin_writes_require_current_management_rights(app: Application) -> laravel::Result<()> {
    let actor = User::factory().super_admin().create().await?;
    let admin = User::factory().create().await?;
    let mut current = User::find_or_fail(actor.id).await?;
    current.update().is_super_admin(false).await?;

    app.delete(format!("/admins/{}", admin.id))
        .acting_as(&actor)
        .await
        .assert_forbidden();

    User::find_or_fail(admin.id).await?;
    Ok(())
}
