use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::models::User;
use crate::services::rcon::Rcon;
use crate::services::resources::Resources;
use crate::services::system::{EmulatorStatus, ServiceManager};
use crate::support::permissions::Permission;

#[laravel::auth::page(home)]
pub async fn show(
    Authenticated(user): Authenticated<User>,
    service: Inject<ServiceManager>,
    rcon: Inject<Rcon>,
) -> laravel::Result<Page> {
    let permissions = user.permissions().await?;
    let (emulator, resources) = tokio::join!(
        async {
            if permissions.contains(&Permission::EmulatorView) {
                Some(EmulatorStatus::check(&service, &rcon).await)
            } else {
                None
            }
        },
        async {
            if permissions.contains(&Permission::ServerView) {
                Some(Resources::read().await)
            } else {
                None
            }
        },
    );

    Ok(inertia::render("Dashboard", props! { emulator, resources }))
}
