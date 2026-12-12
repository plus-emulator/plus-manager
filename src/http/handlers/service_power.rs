use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};

use super::inputs::Power;
use crate::models::{AuditAction, AuditLog, User};
use crate::services::system::{PowerAction, ServiceManager};
use crate::support::permissions::Permission;

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Params(name): Params<String>,
    manager: Inject<ServiceManager>,
    input: ValidRequest<Power>,
) -> laravel::Result<Redirect> {
    let Some(service) = manager.find(&name) else {
        laravel::abort!(404);
    };
    if manager.is_emulator(&service.name) && !user.permissions().await?.contains(&Permission::EmulatorPower) {
        laravel::abort!(403);
    }
    if input.action == PowerAction::Stop && !service.can_stop {
        invalid!(action => format!(
            "{} cannot be stopped from the panel, because the panel needs it. Restart it instead.",
            service.label
        ));
    }

    if let Err(error) = manager.run(&service.name, input.action).await {
        return Ok(Redirect::back().with("error", error.to_string()));
    }

    let (action, done) = match input.action {
        PowerAction::Start => (AuditAction::ServiceStart, "started"),
        PowerAction::Stop => (AuditAction::ServiceStop, "stopped"),
        PowerAction::Restart => (AuditAction::ServiceRestart, "restarted"),
    };
    AuditLog::record(&user, action, Some(&service.name), input.request().ip()).await?;

    Ok(Redirect::back().with("status", format!("{} is {done}.", service.label)))
}
