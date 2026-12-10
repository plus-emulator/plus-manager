use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::models::User;
use crate::services::rcon::Rcon;
use crate::services::system::{EmulatorStatus, ServiceManager};
use crate::support::permissions::Permission;

#[laravel::auth::page(home)]
pub async fn show(
    Authenticated(user): Authenticated<User>,
    service: Inject<ServiceManager>,
    rcon: Inject<Rcon>,
) -> laravel::Result<Page> {
    let emulator = if user.permissions().await?.contains(&Permission::EmulatorView) {
        Some(EmulatorStatus::check(&service, &rcon).await)
    } else {
        None
    };

    Ok(inertia::render("Dashboard", props! { emulator }))
}
