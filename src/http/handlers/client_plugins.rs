use laravel::prelude::*;
use laravel::validation::ValidRequest;

use super::inputs::{PackageUpload, PluginToggle};
use crate::models::{AuditAction, AuditLog, User};
use crate::services::packages::{PackageError, Packages};

pub async fn store(
    Authenticated(user): Authenticated<User>,
    packages: Inject<Packages>,
    input: ValidRequest<PackageUpload>,
) -> laravel::Result<Redirect> {
    let outcome = packages
        .install_client_plugin(&input.package, input.replace.unwrap_or(false))
        .await
        .map_err(|error| error.invalid("package"))?;

    AuditLog::record(
        &user,
        AuditAction::ClientPluginUpload,
        Some(&outcome.target),
        input.request().ip(),
    )
    .await?;

    Ok(Redirect::back().with("status", outcome.status))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<String>,
    packages: Inject<Packages>,
    input: ValidRequest<PluginToggle>,
) -> laravel::Result<Redirect> {
    let outcome = match packages.switch_client_plugin(&id, input.enabled).await {
        Ok(outcome) => outcome,
        Err(PackageError::NotFound) => laravel::abort!(404),
        Err(error) => return Ok(Redirect::back().with("error", error.to_string())),
    };

    let action = if input.enabled {
        AuditAction::ClientPluginEnable
    } else {
        AuditAction::ClientPluginDisable
    };
    AuditLog::record(&user, action, Some(&outcome.target), input.request().ip()).await?;

    Ok(Redirect::back().with("status", outcome.status))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<String>,
    packages: Inject<Packages>,
    request: Request,
) -> laravel::Result<Redirect> {
    let outcome = match packages.remove_client_plugin(&id).await {
        Ok(outcome) => outcome,
        Err(PackageError::NotFound) => laravel::abort!(404),
        Err(error) => return Ok(Redirect::back().with("error", error.to_string())),
    };

    AuditLog::record(
        &user,
        AuditAction::ClientPluginDelete,
        Some(&outcome.target),
        request.ip(),
    )
    .await?;

    Ok(Redirect::back().with("status", outcome.status))
}
