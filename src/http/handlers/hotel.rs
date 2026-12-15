pub(crate) mod catalogue;
pub(crate) mod catalogue_icons;
pub(crate) mod database;
pub(crate) mod database_edits;
pub(crate) mod database_queries;
pub(crate) mod database_rows;
pub(crate) mod furniture;
pub(crate) mod role_access;
pub(crate) mod roles;
pub(crate) mod settings;

use crate::models::{AuditAction, AuditLog, User};
use crate::services::hotel::Result as HotelResult;
use crate::services::rcon::{Rcon, Reload};
use crate::support::permissions::Permission;
use laravel::prelude::*;

fn page_data<T>(result: HotelResult<T>) -> (Option<T>, Option<String>) {
    match result {
        Ok(data) => (Some(data), None),
        Err(error) => (None, Some(error.to_string())),
    }
}

async fn finish(
    user: &User,
    request: &Request,
    action: AuditAction,
    result: HotelResult<String>,
    reload: Option<(&Rcon, &[Reload])>,
) -> laravel::Result<Redirect> {
    let target = match result {
        Ok(target) => target,
        Err(error) => return Ok(Redirect::back().with("error", error.to_string())),
    };
    AuditLog::record(user, action, Some(&target), request.ip()).await?;
    let Some((rcon, reloads)) = reload else {
        return Ok(Redirect::back().with("status", format!("Database operation completed for {target}.")));
    };
    let labels = reloads
        .iter()
        .map(|reload| reload.label)
        .collect::<Vec<_>>()
        .join(" then ");
    let mut automatic = user.permissions().await?.contains(&Permission::EmulatorReload);
    for reload in reloads {
        if !automatic || rcon.reload(reload).await.is_err() {
            automatic = false;
            break;
        }
    }
    let message = if automatic {
        format!("Saved and reloaded {labels}.")
    } else {
        format!("Saved. Reload {labels} on the Emulator page to apply the changes.")
    };
    Ok(Redirect::back().with("status", message))
}
