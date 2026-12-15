mod support;

use app::models::{Role, User};
use app::support::permissions::Permission;
use laravel::db::{self, values};
use laravel::hash;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::admin_with;

#[laravel::test]
async fn guests_see_the_login_page(app: Application) {
    app.get("/login")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Auth/Login");
}

#[laravel::test]
async fn logged_in_admins_are_sent_away_from_the_login_page(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/login").acting_as(&user).await.assert_redirect_to("/");

    Ok(())
}

#[laravel::test]
async fn guests_are_sent_to_login_from_every_page(app: Application) {
    for path in ["/", "/account", "/emulator", "/plugins", "/admins", "/roles", "/audit"] {
        app.get(path).await.assert_redirect_to("/login");
    }
}

#[laravel::test]
async fn guests_are_sent_to_login_from_every_write(app: Application) {
    app.post("/logout").await.assert_redirect_to("/login");
    app.put("/account/password").await.assert_redirect_to("/login");
    app.post("/emulator/power")
        .form([("action", "start")])
        .await
        .assert_redirect_to("/login");
    app.post("/emulator/reloads")
        .form([("target", "catalog")])
        .await
        .assert_redirect_to("/login");
    app.put("/plugins/petshop")
        .form([("enabled", "1")])
        .await
        .assert_redirect_to("/login");
    app.post("/admins").await.assert_redirect_to("/login");
    app.put("/admins/1").await.assert_redirect_to("/login");
    app.delete("/admins/1").await.assert_redirect_to("/login");
    app.post("/roles").await.assert_redirect_to("/login");
    app.put("/roles/1").await.assert_redirect_to("/login");
    app.delete("/roles/1").await.assert_redirect_to("/login");
}

#[laravel::test]
async fn admins_log_in_with_their_username(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() { username: "mia" }).await?;

    app.post("/login")
        .form([("username", "mia"), ("password", "password")])
        .await
        .assert_redirect_to("/")
        .assert_authenticated_as(&user);

    app.assert_database_has(
        "audit_logs",
        json!({ "user_id": user.id, "username": "mia", "action": "auth.login", "ip": "127.0.0.1" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn login_sends_the_admin_to_the_page_they_wanted(app: Application) -> laravel::Result<()> {
    create!(User::factory() { username: "mia" }).await?;

    let visit = app.get("/audit").await;
    visit.assert_redirect_to("/login");

    app.post("/login")
        .with_cookies_from(&visit)
        .form([("username", "mia"), ("password", "password")])
        .await
        .assert_redirect_contains("/audit");

    Ok(())
}

#[laravel::test]
async fn a_wrong_password_gives_an_error_on_username(app: Application) -> laravel::Result<()> {
    create!(User::factory() { username: "mia" }).await?;

    app.post("/login")
        .from("/login")
        .form([("username", "mia"), ("password", "wrong-password")])
        .await
        .assert_redirect_back_with_errors(&["username"])
        .assert_guest();

    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn login_needs_a_username_and_a_password(app: Application) {
    app.post("/login")
        .from("/login")
        .form([("username", ""), ("password", "")])
        .await
        .assert_invalid(&["username", "password"])
        .assert_guest();
}

#[laravel::test]
async fn login_is_throttled_after_five_failed_tries(app: Application) -> laravel::Result<()> {
    create!(User::factory() { username: "mia" }).await?;

    for _ in 0..5 {
        app.post("/login")
            .from("/login")
            .form([("username", "mia"), ("password", "wrong-password")])
            .await
            .assert_invalid(&["username"]);
    }

    app.post("/login")
        .from("/login")
        .form([("username", "mia"), ("password", "password")])
        .await
        .assert_invalid(&["username"])
        .assert_guest();

    app.travel(2.minutes());

    app.post("/login")
        .form([("username", "mia"), ("password", "password")])
        .await
        .assert_redirect_to("/")
        .assert_authenticated();

    Ok(())
}

#[laravel::test]
async fn the_login_throttle_counts_per_username_and_ip(app: Application) -> laravel::Result<()> {
    create!(User::factory() { username: "mia" }).await?;
    create!(User::factory() { username: "noah" }).await?;

    for _ in 0..5 {
        app.post("/login")
            .form([("username", "mia"), ("password", "wrong-password")])
            .await
            .assert_invalid(&["username"]);
    }

    app.post("/login")
        .with_ip([203, 0, 113, 7])
        .form([("username", "mia"), ("password", "password")])
        .await
        .assert_redirect_to("/")
        .assert_authenticated();

    app.post("/login")
        .form([("username", "noah"), ("password", "password")])
        .await
        .assert_redirect_to("/")
        .assert_authenticated();

    Ok(())
}

#[laravel::test]
async fn one_ip_gets_twenty_login_tries_a_minute_over_all_usernames(app: Application) -> laravel::Result<()> {
    create!(User::factory() { username: "mia" }).await?;
    create!(User::factory() { username: "noah" }).await?;

    for number in 0..19 {
        let username = format!("guess{number}");
        app.post("/login")
            .form([("username", username.as_str()), ("password", "wrong-password")])
            .await
            .assert_invalid(&["username"]);
    }

    app.post("/login")
        .form([("username", "mia"), ("password", "password")])
        .await
        .assert_redirect_to("/")
        .assert_authenticated();

    app.post("/login")
        .from("/login")
        .form([("username", "noah"), ("password", "password")])
        .await
        .assert_invalid_messages(&[("username", "Too many")])
        .assert_guest();

    app.post("/login")
        .with_ip([203, 0, 113, 7])
        .form([("username", "noah"), ("password", "password")])
        .await
        .assert_redirect_to("/")
        .assert_authenticated();

    app.travel(2.minutes());

    app.post("/login")
        .form([("username", "noah"), ("password", "password")])
        .await
        .assert_redirect_to("/")
        .assert_authenticated();

    Ok(())
}

#[laravel::test]
async fn logging_out_ends_the_session(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/logout")
        .acting_as(&user)
        .await
        .assert_redirect_to("/login")
        .assert_guest();

    app.assert_database_has(
        "audit_logs",
        json!({ "user_id": user.id, "username": user.username, "action": "auth.logout" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn every_page_shares_the_admin_and_flash_props(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory().super_admin() { name: "Mia Wong", username: "mia" }).await?;

    app.get("/")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("name", laravel::config().app.name.clone())
        .equals("status", Value::Null)
        .equals("error", Value::Null)
        .equals(
            "auth.user",
            json!({ "id": user.id, "name": "Mia Wong", "username": "mia", "is_super_admin": true }),
        );

    Ok(())
}

#[laravel::test]
async fn a_super_admin_has_every_permission(app: Application) -> laravel::Result<()> {
    let user = User::factory().super_admin().create().await?;

    app.get("/")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .satisfies("auth.permissions", |permissions: Vec<String>| {
            sorted(permissions) == sorted(all_keys())
        });

    app.get("/audit").acting_as(&user).await.assert_ok();
    app.get("/roles").acting_as(&user).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn an_admin_has_the_union_of_their_role_permissions(app: Application) -> laravel::Result<()> {
    let plugins = Role::factory()
        .with_permissions(&[Permission::PluginsView, Permission::PluginsToggle])
        .create()
        .await?;
    let audit = Role::factory()
        .with_permissions(&[Permission::AuditView, Permission::PluginsView])
        .create()
        .await?;
    let user = User::factory().with_roles(&[plugins, audit]).create().await?;

    app.get("/")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .satisfies("auth.permissions", |permissions: Vec<String>| {
            sorted(permissions)
                == sorted(vec![
                    "audit.view".into(),
                    "plugins.toggle".into(),
                    "plugins.view".into(),
                ])
        });

    Ok(())
}

#[laravel::test]
async fn an_admin_without_roles_has_no_permissions(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("auth.permissions", json!([]));

    Ok(())
}

#[laravel::test]
async fn unknown_permission_keys_in_the_database_are_ignored(app: Application) -> laravel::Result<()> {
    let role = Role::factory()
        .with_permissions(&[Permission::AuditView])
        .create()
        .await?;
    db::table("role_permissions")
        .insert(values! { role_id: role.id, permission: "hotel.everything" })
        .await?;
    let user = User::factory().with_roles(&[role]).create().await?;

    app.get("/")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("auth.permissions", json!(["audit.view"]));

    app.get("/audit").acting_as(&user).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn a_missing_permission_gives_403_on_every_permission_route(app: Application) -> laravel::Result<()> {
    let user = admin_with(&[]).await?;
    let other = User::factory().create().await?;
    let role = Role::factory().create().await?;

    for path in ["/emulator", "/plugins", "/admins", "/roles", "/audit"] {
        app.get(path).acting_as(&user).await.assert_forbidden();
    }

    app.post("/emulator/power")
        .acting_as(&user)
        .form([("action", "start")])
        .await
        .assert_forbidden();
    app.post("/emulator/reloads")
        .acting_as(&user)
        .form([("target", "catalog")])
        .await
        .assert_forbidden();
    app.put("/plugins/petshop")
        .acting_as(&user)
        .form([("enabled", "1")])
        .await
        .assert_forbidden();
    app.post("/admins").acting_as(&user).await.assert_forbidden();
    app.put(format!("/admins/{}", other.id))
        .acting_as(&user)
        .await
        .assert_forbidden();
    app.delete(format!("/admins/{}", other.id))
        .acting_as(&user)
        .await
        .assert_forbidden();
    app.post("/roles").acting_as(&user).await.assert_forbidden();
    app.put(format!("/roles/{}", role.id))
        .acting_as(&user)
        .await
        .assert_forbidden();
    app.delete(format!("/roles/{}", role.id))
        .acting_as(&user)
        .await
        .assert_forbidden();

    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn admins_see_their_account_page(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/account")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Account/Edit");

    Ok(())
}

#[laravel::test]
async fn admins_change_their_password(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.put("/account/password")
        .acting_as(&user)
        .from("/account")
        .form([
            ("current_password", "password"),
            ("password", "a-new-long-password"),
            ("password_confirmation", "a-new-long-password"),
        ])
        .await
        .assert_redirect_to("/account")
        .assert_session_present("status");

    let user = User::find_or_fail(user.id).await?;
    assert!(hash::check("a-new-long-password", &user.password).await);

    app.assert_database_has(
        "audit_logs",
        json!({ "user_id": user.id, "username": user.username, "action": "account.password", "ip": "127.0.0.1" }),
    )
    .await;

    Ok(())
}

#[laravel::test]
async fn a_password_change_needs_the_current_password(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.put("/account/password")
        .acting_as(&user)
        .from("/account")
        .form([
            ("current_password", "not-my-password"),
            ("password", "a-new-long-password"),
            ("password_confirmation", "a-new-long-password"),
        ])
        .await
        .assert_redirect_back_with_errors(&["current_password"]);

    let user = User::find_or_fail(user.id).await?;
    assert!(hash::check("password", &user.password).await);
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

#[laravel::test]
async fn a_password_change_needs_a_matching_confirmation(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.put("/account/password")
        .acting_as(&user)
        .from("/account")
        .form([
            ("current_password", "password"),
            ("password", "a-new-long-password"),
            ("password_confirmation", "something-else-entirely"),
        ])
        .await
        .assert_redirect_back_with_errors(&["password"]);

    let user = User::find_or_fail(user.id).await?;
    assert!(hash::check("password", &user.password).await);
    app.assert_database_empty("audit_logs").await;

    Ok(())
}

fn all_keys() -> Vec<String> {
    [
        "emulator.view",
        "emulator.power",
        "emulator.reload",
        "plugins.view",
        "plugins.toggle",
        "plugins.install",
        "admins.view",
        "admins.manage",
        "roles.manage",
        "audit.view",
        "server.view",
        "services.power",
        "services.logs",
        "webserver.view",
        "webserver.manage",
        "firewall.view",
        "firewall.manage",
        "assets.view",
        "assets.manage",
        "themes.view",
        "themes.manage",
        "hotel.view",
        "hotel.manage",
        "hotel_roles.view",
        "hotel_roles.manage",
        "database.view",
        "database.browse",
        "database.query",
        "database.create",
        "database.edit",
        "database.delete",
        "database.manage",
        "database.analyze",
        "furniture.view",
        "furniture.manage",
        "catalogue.view",
        "catalogue.manage",
        "clothing.view",
        "clothing.manage",
        "maintenance.view",
        "updates.manage",
        "backups.create",
        "backups.restore",
        "backups.delete",
    ]
    .map(String::from)
    .to_vec()
}

fn sorted(mut keys: Vec<String>) -> Vec<String> {
    keys.sort();
    keys
}

fn app_with_reverb() -> Application {
    app::testing::configure()
        .with_envs([
            ("BROADCAST_CONNECTION", "reverb"),
            ("REVERB_APP_ID", "plus"),
            ("REVERB_APP_KEY", "plus-key"),
            ("REVERB_APP_SECRET", "plus-secret"),
        ])
        .create()
}

#[laravel::test(app = app_with_reverb)]
async fn the_example_broadcast_channel_is_gone(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/broadcasting/auth")
        .acting_as(&user)
        .form([("socket_id", "1234.5678"), ("channel_name", "private-example-channel")])
        .await
        .assert_forbidden();

    Ok(())
}

fn script_nonce(policy: &str) -> String {
    policy
        .split("'nonce-")
        .nth(1)
        .and_then(|rest| rest.split('\'').next())
        .filter(|nonce| !nonce.is_empty())
        .unwrap_or_else(|| panic!("the policy `{policy}` has a script nonce"))
        .to_owned()
}

#[laravel::test]
async fn a_page_sends_a_content_security_policy_with_the_nonce_of_its_inline_script(app: Application) {
    let response = app.get("/login").await;
    response.assert_ok();
    let policy = response
        .header("content-security-policy")
        .expect("the page has a content-security-policy header")
        .to_owned();

    for directive in [
        "default-src 'self'",
        "style-src 'self' 'unsafe-inline'",
        "img-src 'self' data: blob:",
        "font-src 'self' data:",
        "connect-src 'self'",
        "object-src 'none'",
        "base-uri 'self'",
        "form-action 'self'",
        "frame-ancestors 'none'",
    ] {
        assert!(policy.contains(directive), "`{policy}` has `{directive}`");
    }
    let nonce = script_nonce(&policy);
    assert!(
        policy.contains(&format!("script-src 'self' 'nonce-{nonce}'")),
        "`{policy}` allows scripts from the app and with the nonce"
    );

    let html = response.text();
    let theme = html
        .find("localStorage.getItem('appearance')")
        .expect("the theme script is inline");
    let start = html[..theme]
        .rfind("<script")
        .expect("the theme script has a script tag");
    let tag = &html[start..theme];
    let tag = &tag[..tag.find('>').unwrap_or(tag.len())];
    assert!(
        tag.contains(&format!("nonce=\"{nonce}\"")),
        "the theme script `{tag}` carries the nonce of the header"
    );

    let next = app.get("/login").await;
    let next_policy = next
        .header("content-security-policy")
        .expect("every page has a content-security-policy header");
    assert_ne!(script_nonce(next_policy), nonce, "each response has its own nonce");
}

#[laravel::test]
async fn login_responses_limit_referrers_and_content_sniffing(app: Application) {
    app.get("/login")
        .await
        .assert_ok()
        .assert_header("referrer-policy", "same-origin")
        .assert_header("x-content-type-options", "nosniff");
}
