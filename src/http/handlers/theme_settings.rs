use laravel::prelude::*;
use laravel::validation::ValidRequest;

use crate::models::{AuditAction, AuditLog, User};
use crate::services::packages::{PackageError, Packages};

#[laravel::input]
#[validate(authenticated)]
pub struct Settings {
    #[validate(max_length(64))]
    active: Option<String>,
    #[validate(max_items(200), each(max_length(64)))]
    choices: Option<Vec<String>>,
    #[validate(required)]
    standard: bool,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    packages: Inject<Packages>,
    input: ValidRequest<Settings>,
) -> laravel::Result<Redirect> {
    let saved = packages
        .save_theme_settings(
            input.active.as_deref(),
            input.choices.as_deref().unwrap_or_default(),
            input.standard,
        )
        .await;
    let outcome = match saved {
        Ok(outcome) => outcome,
        Err(error @ PackageError::Invalid(_)) => return Err(error.invalid("active").into()),
        Err(error) => return Ok(Redirect::back().with("error", error.to_string())),
    };

    AuditLog::record(
        &user,
        AuditAction::ThemeSettings,
        Some(&outcome.target),
        input.request().ip(),
    )
    .await?;

    Ok(Redirect::back().with("status", outcome.status))
}
