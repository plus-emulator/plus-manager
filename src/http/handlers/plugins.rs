use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::ValidRequest;

use crate::models::{AuditAction, AuditLog, User};
use crate::services::rcon::{PluginId, Rcon};

#[laravel::input]
#[validate(authenticated)]
pub struct Toggle {
    enabled: bool,
}

pub async fn index(rcon: Inject<Rcon>) -> Page {
    let (plugins, available) = match rcon.plugins().await {
        Ok(plugins) => (plugins, true),
        Err(error) => {
            tracing::warn!(%error, "could not list the plugins");

            (Vec::new(), false)
        }
    };

    inertia::render("Plugins/Index", props! { plugins, available })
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
