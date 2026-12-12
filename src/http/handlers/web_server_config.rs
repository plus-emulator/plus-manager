use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::{InvalidInput, ValidRequest};

use crate::models::{AuditAction, AuditLog, User};
use crate::services::nginx::WebServer;

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateConfig {
    #[validate(required, max_length(1_048_576))]
    config: String,
}

pub async fn edit(web_server: Inject<WebServer>) -> Page {
    let configured = web_server.configured();
    let (config, read_error) = if configured {
        match web_server.read().await {
            Ok(config) => (config, None),
            Err(error) => (String::new(), Some(error.to_string())),
        }
    } else {
        (String::new(), None)
    };
    let backups = web_server.backups().await;

    inertia::render("WebServer/Config", props! { configured, config, backups, read_error })
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    web_server: Inject<WebServer>,
    input: ValidRequest<UpdateConfig>,
) -> laravel::Result<Redirect> {
    if input.config.trim().is_empty() {
        let mut errors = InvalidInput::new();
        errors.add("config", "The config field is required.");
        return Err(errors.into());
    }

    let mut config = input.config.replace("\r\n", "\n");
    if !config.ends_with('\n') {
        config.push('\n');
    }

    if let Err(error) = web_server.save(&config).await {
        return Ok(Redirect::back().with("error", error.to_string()));
    }

    AuditLog::record(&user, AuditAction::WebServerUpdate, None, input.request().ip()).await?;

    Ok(Redirect::back().with("status", "The web server config is saved and loaded."))
}
