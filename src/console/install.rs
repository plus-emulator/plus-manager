use laravel::console::{Console, command};
use laravel::model::create;
use laravel::str;

use crate::models::User;

/// Create the first super admin when no user exists yet.
#[command("manager:install")]
async fn install(
    /// The login name of the first super admin.
    #[arg(long, default_value = "admin")]
    username: String,
    /// The display name of the first super admin.
    #[arg(long, default_value = "Administrator")]
    name: String,
    console: &mut Console,
) -> laravel::Result<()> {
    if User::query().exists().await? {
        console.info("An admin already exists, so nothing is changed.");

        return Ok(());
    }

    let username = username.trim().to_lowercase();
    let password = str::random(24);

    create!(User {
        name: name.trim(),
        username: &username,
        password: &password,
        is_super_admin: true,
    })
    .await?;

    console.success("The first super admin is created.");
    console.line(format!("Username: {username}"));
    console.line(format!("Password: {password}"));
    console.warn("Save the password now. It is not shown again.");

    Ok(())
}
