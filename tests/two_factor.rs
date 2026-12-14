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

#[laravel::test]
async fn setup_codes_and_recovery_codes_cannot_be_replayed(app: Application) -> laravel::Result<()> {
    use totp_rs::{Builder, Secret};
    let owner = User::factory().super_admin().create().await?;
    let login = app
        .post("/login")
        .form([("username", owner.username.as_str()), ("password", "password")])
        .await;
    let policy = app
        .put("/account/two-factor")
        .with_cookies_from(&login)
        .form([("required", "1"), ("current_password", "password")])
        .await;
    policy.assert_redirect_to("/two-factor");
    let setup = app.get("/two-factor").with_cookies_from(&policy).await;
    let page = setup.assert_inertia();
    let key = page.prop("setup.secret").unwrap().as_str().unwrap();
    let generator = Builder::new().with_secret(Secret::try_from_base32(key)?).build()?;
    let code = generator.generate_current().to_string();
    let enrolled = app
        .post("/two-factor")
        .with_cookies_from(&setup)
        .form([("current_password", "password"), ("code", code.as_str())])
        .await;
    enrolled.assert_redirect_to("/two-factor/recovery-codes");
    let recovery = app.get("/two-factor/recovery-codes").with_cookies_from(&enrolled).await;
    let codes = recovery.assert_inertia();
    let backup = codes.prop("codes.0").unwrap().as_str().unwrap();
    app.get("/account")
        .with_cookies_from(&recovery)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("twoFactorRequired", true);
    app.get("/two-factor/recovery-codes")
        .with_cookies_from(&recovery)
        .await
        .assert_redirect();
    app.get("/account")
        .acting_as(&owner)
        .await
        .assert_redirect_to("/two-factor");
    app.post("/two-factor")
        .acting_as(&owner)
        .form([("code", code.as_str())])
        .await
        .assert_invalid(&["code"]);
    let recovered = app.post("/two-factor").acting_as(&owner).form([("code", backup)]).await;
    recovered.assert_redirect_to("/");
    app.post("/two-factor")
        .acting_as(&owner)
        .form([("code", backup)])
        .await
        .assert_invalid(&["code"]);
    Ok(())
}

#[laravel::test]
async fn two_factor_failures_have_a_daily_limit_across_sessions(app: Application) -> laravel::Result<()> {
    let owner = User::factory().super_admin().create().await?;
    app.put("/account/two-factor")
        .acting_as(&owner)
        .form([("required", "1"), ("current_password", "password")])
        .await
        .assert_redirect_to("/two-factor");
    for _ in 0..4 {
        for _ in 0..5 {
            app.post("/two-factor")
                .acting_as(&owner)
                .form([("code", "abcdef"), ("current_password", "password")])
                .await
                .assert_invalid(&["code"]);
        }
        laravel::rate_limit::clear(&format!("two-factor:{}", owner.id)).await?;
    }
    app.post("/two-factor")
        .acting_as(&owner)
        .form([("code", "abcdef"), ("current_password", "password")])
        .await
        .assert_invalid_messages(&[("code", "daily limit")]);
    Ok(())
}
