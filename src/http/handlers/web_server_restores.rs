use laravel::prelude::*;

use crate::models::{AuditAction, AuditLog, User};
use crate::services::nginx::{WebServer, WebServerError};

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(name): Params<String>,
    web_server: Inject<WebServer>,
    request: Request,
) -> laravel::Result<Redirect> {
    match web_server.restore(&name).await {
        Ok(()) => {}
        Err(WebServerError::NotFound) => laravel::abort!(404),
        Err(error) => return Ok(Redirect::back().with("error", error.to_string())),
    }

    AuditLog::record(&user, AuditAction::WebServerRestore, Some(&name), request.ip()).await?;

    Ok(Redirect::back().with("status", "The backup is restored and loaded."))
}
