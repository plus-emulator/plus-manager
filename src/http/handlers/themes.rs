use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::ValidRequest;

use crate::models::{AuditAction, AuditLog, User};
use crate::services::packages::{PackageError, Packages};
use crate::support::permissions::Permission;

#[laravel::input]
#[validate(authenticated)]
pub struct Upload {
    #[validate(required)]
    package: UploadedFile,
    replace: Option<bool>,
}

pub async fn index(packages: Inject<Packages>) -> Page {
    let list = packages.themes().await;

    inertia::render(
        "Themes/Index",
        props! {
            configured => list.configured,
            standard => list.standard,
            settings_error => list.settings_error,
            themes => list.themes,
            max_upload_mb => packages.config().max_upload_mb,
        },
    )
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    packages: Inject<Packages>,
    input: ValidRequest<Upload>,
) -> laravel::Result<Redirect> {
    let allow_code = user.permissions().await?.contains(&Permission::PluginsInstall);
    let outcome = packages
        .install_theme(&input.package, input.replace.unwrap_or(false), allow_code)
        .await
        .map_err(|error| error.invalid("package"))?;

    AuditLog::record(
        &user,
        AuditAction::ThemeUpload,
        Some(&outcome.target),
        input.request().ip(),
    )
    .await?;

    Ok(Redirect::back().with("status", outcome.status))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<String>,
    packages: Inject<Packages>,
    request: Request,
) -> laravel::Result<Redirect> {
    let outcome = match packages.remove_theme(&id).await {
        Ok(outcome) => outcome,
        Err(PackageError::NotFound) => laravel::abort!(404),
        Err(error) => return Ok(Redirect::back().with("error", error.to_string())),
    };

    AuditLog::record(&user, AuditAction::ThemeDelete, Some(&outcome.target), request.ip()).await?;

    Ok(Redirect::back().with("status", outcome.status))
}
