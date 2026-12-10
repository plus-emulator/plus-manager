use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};

use crate::models::{AuditAction, AuditLog, User};
use crate::services::rcon::{Rcon, Reload};

#[laravel::input]
#[validate(authenticated)]
pub struct NewReload {
    #[validate(required)]
    target: String,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    rcon: Inject<Rcon>,
    input: ValidRequest<NewReload>,
) -> laravel::Result<Redirect> {
    let Some(reload) = Reload::find(&input.target) else {
        invalid!(target => "Choose a reload from the list.");
    };

    if let Err(error) = rcon.reload(reload).await {
        return Ok(Redirect::back().with("error", error.to_string()));
    }

    AuditLog::record(
        &user,
        AuditAction::EmulatorReload,
        Some(reload.key),
        input.request().ip(),
    )
    .await?;

    Ok(Redirect::back().with("status", format!("{} is reloaded.", reload.label)))
}
