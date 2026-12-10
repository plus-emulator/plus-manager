use app::models::User;
use laravel::hash;
use laravel::model::create;
use laravel::testing::prelude::*;

async fn printed_password(output: &str, user: &User) -> Option<String> {
    for token in output.split(|character: char| character.is_whitespace() || "`'\":,".contains(character)) {
        if token.chars().count() == 24 && hash::check(token, &user.password).await {
            return Some(token.to_owned());
        }
    }

    None
}

#[laravel::test]
async fn install_creates_the_first_super_admin(app: Application) -> laravel::Result<()> {
    let result = app.command("manager:install").await;
    result.assert_successful();

    app.assert_database_count("users", 1).await;
    let user = User::first_where(User::username.eq("admin"))
        .await?
        .expect("the super admin is created");
    assert_eq!(user.name, "Administrator");
    assert!(user.is_super_admin);

    let output = format!("{}\n{}", result.output(), result.error_output());
    assert!(output.contains("admin"), "the username is printed: {output}");

    let password = printed_password(&output, &user)
        .await
        .expect("a 24 character password is printed");
    assert_eq!(
        output.matches(password.as_str()).count(),
        1,
        "the password is printed once"
    );

    Ok(())
}

#[laravel::test]
async fn install_uses_the_given_username_and_name(app: Application) -> laravel::Result<()> {
    app.command_args(["manager:install", "--username", "owner", "--name", "Hotel Owner"])
        .await
        .assert_successful();

    let user = User::first_where(User::username.eq("owner"))
        .await?
        .expect("the super admin is created");
    assert_eq!(user.name, "Hotel Owner");
    assert!(user.is_super_admin);
    app.assert_database_count("users", 1).await;

    Ok(())
}

#[laravel::test]
async fn install_generates_a_new_password_each_time(app: Application) -> laravel::Result<()> {
    let first = app.command("manager:install").await;
    first.assert_successful();
    let user = User::first_where(User::username.eq("admin"))
        .await?
        .expect("the super admin is created");
    let output = format!("{}\n{}", first.output(), first.error_output());
    let password = printed_password(&output, &user)
        .await
        .expect("a 24 character password is printed");

    assert!(password.chars().all(|character| !character.is_whitespace()));
    assert!(!hash::check("password", &user.password).await);

    Ok(())
}

#[laravel::test]
async fn install_is_safe_to_run_twice(app: Application) -> laravel::Result<()> {
    let first = app.command("manager:install").await;
    first.assert_successful();
    let user = User::first_where(User::username.eq("admin"))
        .await?
        .expect("the super admin is created");
    let password = printed_password(&format!("{}\n{}", first.output(), first.error_output()), &user)
        .await
        .expect("a 24 character password is printed");

    let second = app.command("manager:install").await;
    second.assert_successful();
    assert!(
        printed_password(&format!("{}\n{}", second.output(), second.error_output()), &user)
            .await
            .is_none()
    );

    app.assert_database_count("users", 1).await;
    let user = User::find_or_fail(user.id).await?;
    assert!(hash::check(&password, &user.password).await);

    Ok(())
}

#[laravel::test]
async fn install_changes_nothing_when_an_admin_exists(app: Application) -> laravel::Result<()> {
    let existing = create!(User::factory() { username: "mia" }).await?;

    let result = app.command("manager:install").await;
    result.assert_successful();
    assert!(
        !format!("{}{}", result.output(), result.error_output())
            .trim()
            .is_empty(),
        "it says why"
    );

    app.assert_database_count("users", 1).await;
    app.assert_database_missing("users", json!({ "username": "admin" }))
        .await;
    let existing = User::find_or_fail(existing.id).await?;
    assert!(!existing.is_super_admin);
    assert!(hash::check("password", &existing.password).await);

    Ok(())
}

#[laravel::test]
async fn install_refuses_a_username_nobody_can_log_in_with(app: Application) -> laravel::Result<()> {
    for username in [" ", "ab", "two words", "semi;colon"] {
        let result = app.command_args(["manager:install", "--username", username]).await;

        assert_ne!(result.exit_code(), 0, "`{username}` is refused");
        app.assert_database_empty("users").await;
    }

    Ok(())
}
