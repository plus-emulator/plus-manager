use laravel::prelude::*;

use crate::models::{AuditAction, AuditLog, User};
use crate::services::firewall::Firewall;

pub async fn enable(
    Authenticated(user): Authenticated<User>,
    firewall: Inject<Firewall>,
    request: Request,
) -> laravel::Result<Redirect> {
    if let Err(error) = firewall.enable().await {
        return Ok(Redirect::back().with("error", error.to_string()));
    }

    AuditLog::record(&user, AuditAction::FirewallEnable, None, request.ip()).await?;

    Ok(Redirect::back().with("status", "The firewall is on."))
}

pub async fn disable(
    Authenticated(user): Authenticated<User>,
    firewall: Inject<Firewall>,
    request: Request,
) -> laravel::Result<Redirect> {
    if let Err(error) = firewall.disable().await {
        return Ok(Redirect::back().with("error", error.to_string()));
    }

    AuditLog::record(&user, AuditAction::FirewallDisable, None, request.ip()).await?;

    Ok(Redirect::back().with("status", "The firewall is off."))
}
