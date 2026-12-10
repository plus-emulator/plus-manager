use laravel::console::{Console, command};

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
    let _ = (username, name, console);

    laravel::abort!(501)
}
