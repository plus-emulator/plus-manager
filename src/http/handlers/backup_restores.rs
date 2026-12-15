use crate::config::server::R2Config;
use laravel::config::Section;
use laravel::hash::Password;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};

use crate::models::{AuditAction, AuditLog, User};
use crate::services::backups::{Backups, Parts, restorable_parts};
use crate::services::maintenance::{Action, Maintenance, StartError};

#[laravel::input]
#[validate(authenticated)]
pub struct NewRestore {
    parts: Parts,
    #[validate(max_length(12))]
    confirmation: Option<String>,
    #[validate(required, current_password)]
    current_password: Password,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(archive): Params<String>,
    manager: Inject<Maintenance>,
    settings: Section<R2Config>,
    input: ValidRequest<NewRestore>,
) -> laravel::Result<Redirect> {
    let Some(available) = restorable_parts(&archive) else {
        laravel::abort!(404);
    };
    if !available.contains(&input.parts) {
        invalid!(parts => "This backup does not hold that data.");
    }
    if input.confirmation.as_deref() != Action::Recover.confirmation() {
        invalid!(confirmation => "Enter the confirmation word exactly as shown.");
    }

    let target = format!("{archive} {}", input.parts.as_str());
    let bucket = Backups::new(&settings).bucket;
    if let Err(error) = manager.recover(&archive, input.parts, bucket.as_deref()).await {
        if matches!(error, StartError::Unconfirmed) {
            let description = format!("{} {target}", Action::Recover.audit().key());
            AuditLog::record(
                &user,
                AuditAction::MaintenanceUnconfirmed,
                Some(&description),
                input.request().ip(),
            )
            .await?;
        }
        return Ok(Redirect::back().with("error", error.to_string()));
    }
    AuditLog::record(&user, Action::Recover.audit(), Some(&target), input.request().ip()).await?;
    Ok(Redirect::to("/maintenance").with(
        "status",
        "Restore started. You can leave this page and check back later.",
    ))
}
