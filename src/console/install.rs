use laravel::console::{Console, command};
use laravel::db;
use laravel::model::create;
use laravel::str;

use crate::models::User;

#[doc = "Create the first super admin when no user exists yet."]
#[command("manager:install")]
async fn install(
    #[doc = "The login name of the first super admin."]
    #[arg(long, default_value = "admin")]
    username: String,
    #[doc = "The display name of the first super admin."]
    #[arg(long, default_value = "Administrator")]
    name: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    let username = username.trim().to_lowercase();
    if !User::is_valid_username(&username) {
        console.error(format!(
            "The username `{username}` is not valid. Use 3 to 32 characters: letters a-z, numbers, dots, underscores or dashes."
        ));

        return Ok(1);
    }

    let password = str::random(24);

    let created = db::transaction(async |_| {
        if User::query().exists().await? {
            return Ok(false);
        }

        create!(User {
            name: name.trim(),
            username: &username,
            password: &password,
            is_super_admin: true,
        })
        .await?;

        Ok(true)
    })
    .await?;

    if !created {
        console.info("An admin already exists, so nothing is changed.");

        return Ok(0);
    }

    console.success("The first super admin is created.");
    console.line(format!("Username: {username}"));
    console.line(format!("Password: {password}"));
    console.warn("Save the password now. It is not shown again.");

    Ok(0)
}
