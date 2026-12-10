use laravel::http::UploadedFile;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::ValidRequest;

use crate::models::{AuditAction, AuditLog, User};
use crate::services::packages::{Kind, PackageError, Packages};
use crate::services::rcon::{PluginId, Rcon};

#[laravel::input]
#[validate(authenticated)]
pub struct Toggle {
    enabled: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Upload {
    #[validate(required)]
    package: UploadedFile,
    replace: Option<bool>,
}

pub async fn index(rcon: Inject<Rcon>, packages: Inject<Packages>) -> Page {
    let (mut plugins, available) = match rcon.plugins().await {
        Ok(plugins) => (plugins, true),
        Err(error) => {
            tracing::warn!(%error, "could not list the plugins");

            (Vec::new(), false)
        }
    };
    packages.mark_installed(&mut plugins).await;
    let unlisted_server_plugins = if available {
        packages.unlisted_server_plugins(&plugins).await
    } else {
        Vec::new()
    };
    let client = packages.client_plugins().await;

    inertia::render(
        "Plugins/Index",
        props! {
            plugins,
            available,
            server_configured => packages.is_configured(Kind::ServerPlugin),
            unlisted_server_plugins,
            client_configured => client.configured,
            client_settings_error => client.settings_error,
            client_plugins => client.plugins,
            max_upload_mb => packages.config().max_upload_mb,
        },
    )
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    packages: Inject<Packages>,
    rcon: Inject<Rcon>,
    input: ValidRequest<Upload>,
) -> laravel::Result<Redirect> {
    let outcome = packages
        .install_server_plugin(&rcon, &input.package, input.replace.unwrap_or(false))
        .await
        .map_err(|error| error.invalid("package"))?;

    AuditLog::record(
        &user,
        AuditAction::PluginsUpload,
        Some(&outcome.target),
        input.request().ip(),
    )
    .await?;

    Ok(Redirect::back().with("status", outcome.status))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<PluginId>,
    rcon: Inject<Rcon>,
    input: ValidRequest<Toggle>,
) -> laravel::Result<Redirect> {
    let answer = match rcon.toggle_plugin(&id, input.enabled).await {
        Ok(answer) => answer,
        Err(error) => return Ok(Redirect::back().with("error", error.to_string())),
    };

    let action = if input.enabled {
        AuditAction::PluginsEnable
    } else {
        AuditAction::PluginsDisable
    };
    AuditLog::record(&user, action, Some(id.as_str()), input.request().ip()).await?;

    let status = answer.into_iter().next().unwrap_or_else(|| {
        let state = if input.enabled { "on" } else { "off" };
        format!("The plugin '{}' is switched {state}.", id.as_str())
    });

    Ok(Redirect::back().with("status", status))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params(id): Params<String>,
    packages: Inject<Packages>,
    rcon: Inject<Rcon>,
    request: Request,
) -> laravel::Result<Redirect> {
    let outcome = match packages.remove_server_plugin(&rcon, &id).await {
        Ok(outcome) => outcome,
        Err(PackageError::NotFound) => laravel::abort!(404),
        Err(error) => return Ok(Redirect::back().with("error", error.to_string())),
    };

    AuditLog::record(&user, AuditAction::PluginsDelete, Some(&outcome.target), request.ip()).await?;

    Ok(Redirect::back().with("status", outcome.status))
}
