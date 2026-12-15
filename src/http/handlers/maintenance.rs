use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};

use crate::models::{AuditAction, AuditLog, User};
use crate::services::maintenance::{Action, Maintenance, StartError};

#[laravel::input]
#[validate(authenticated)]
pub struct NewJob {
    action: Action,
    #[validate(max_length(25))]
    target: Option<String>,
    #[validate(max_length(12))]
    confirmation: Option<String>,
}

pub async fn index(manager: Inject<Maintenance>) -> Page {
    let maintenance = manager.status().await;
    inertia::render(
        "Maintenance/Index",
        props! { configured => manager.enabled, maintenance },
    )
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    manager: Inject<Maintenance>,
    input: ValidRequest<NewJob>,
) -> laravel::Result<Redirect> {
    let action = input.action;
    if !user.permissions().await?.contains(&action.permission()) {
        laravel::abort!(403);
    }
    let target = input.target.as_deref();
    if !action.accepts(target) {
        invalid!(target => "Choose a backup from the list.");
    }
    if action.confirmation() != input.confirmation.as_deref() {
        invalid!(confirmation => "Enter the confirmation word exactly as shown.");
    }

    if let Err(error) = manager.start(action, target.as_slice()).await {
        if matches!(error, StartError::Unconfirmed) {
            let mut description = action.audit().key().to_owned();
            if let Some(id) = target {
                description.push(' ');
                description.push_str(id);
            }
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
    AuditLog::record(&user, action.audit(), target, input.request().ip()).await?;
    Ok(Redirect::back().with("status", "Job started. You can leave this page and check back later."))
}
