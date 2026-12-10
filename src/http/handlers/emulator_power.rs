use laravel::prelude::*;
use laravel::validation::ValidRequest;

use crate::models::{AuditAction, AuditLog, User};
use crate::services::system::{PowerAction, ServiceManager};

#[laravel::input]
#[validate(authenticated)]
pub struct Power {
    action: PowerAction,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    service: Inject<ServiceManager>,
    input: ValidRequest<Power>,
) -> laravel::Result<Redirect> {
    if let Err(error) = service.run(service.emulator(), input.action).await {
        return Ok(Redirect::back().with("error", error.to_string()));
    }

    let action = match input.action {
        PowerAction::Start => AuditAction::EmulatorStart,
        PowerAction::Stop => AuditAction::EmulatorStop,
        PowerAction::Restart => AuditAction::EmulatorRestart,
    };
    AuditLog::record(&user, action, None, input.request().ip()).await?;

    Ok(Redirect::back().with("status", format!("The emulator {} is done.", input.action.verb())))
}
