use app::models::User;
use laravel::testing::prelude::*;

#[laravel::test]
async fn only_super_admins_can_require_two_factor_with_their_password(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let staff = User::factory().create().await?;
    let policy = "/account/two-factor";
    app.put(policy).await.assert_redirect_to("/login");
    app.put(policy)
        .acting_as(&staff)
        .form([("required", "1"), ("current_password", "password")])
        .await
        .assert_forbidden();
    app.put(policy)
        .acting_as(&owner)
        .form([("required", "1"), ("current_password", "wrong")])
        .await
        .assert_invalid(&["current_password"]);
    app.get("/account")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("twoFactorRequired", false);
    Ok(())
}

#[laravel::test]
async fn mandatory_two_factor_blocks_existing_and_new_sessions_until_verification(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    let staff = User::factory().create().await?;
    let session = app
        .post("/login")
        .form([("username", staff.username.as_str()), ("password", "password")])
        .await;
    session.assert_redirect_to("/");
    app.put("/account/two-factor")
        .acting_as(&owner)
        .form([("required", "1"), ("current_password", "password")])
        .await
        .assert_redirect_to("/two-factor");
    app.get("/")
        .with_cookies_from(&session)
        .await
        .assert_redirect_to("/two-factor");
    for path in ["/", "/account", "/admins", "/database", "/maintenance"] {
        app.get(path).acting_as(&owner).await.assert_redirect_to("/two-factor");
    }
    app.post("/database/edits")
        .acting_as(&owner)
        .await
        .assert_redirect_to("/two-factor");
    app.put("/account/two-factor")
        .acting_as(&owner)
        .form([("required", "0"), ("current_password", "password")])
        .await
        .assert_redirect_to("/two-factor");
    let new_admin = User::factory().create().await?;
    let setup = app.get("/two-factor").acting_as(&new_admin).await;
    setup
        .assert_ok()
        .assert_inertia()
        .component("Auth/TwoFactor")
        .has("setup.secret");
    app.post("/two-factor")
        .with_cookies_from(&setup)
        .acting_as(&new_admin)
        .form([("code", "abcdef"), ("current_password", "password")])
        .await
        .assert_invalid(&["code"]);
    app.post("/logout")
        .acting_as(&new_admin)
        .await
        .assert_redirect_to("/login");
    Ok(())
}
