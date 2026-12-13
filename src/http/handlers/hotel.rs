mod catalogue;
mod database;
mod furniture;
mod settings;

use crate::http::middleware::require_permission;
use crate::models::{AuditAction, AuditLog, User};
use crate::services::hotel::Result as HotelResult;
use crate::services::rcon::{Rcon, Reload};
use crate::support::permissions::Permission;
use laravel::prelude::*;

pub fn routes(route: &mut Router) {
    route
        .get("/hotel", settings::index)
        .middleware(require_permission(Permission::HotelView));
    route
        .put("/hotel", settings::update)
        .middleware(require_permission(Permission::HotelManage));
    route
        .get("/database", database::show)
        .middleware(require_permission(Permission::DatabaseView));
    route
        .post("/database/checks", database::store)
        .middleware(require_permission(Permission::DatabaseManage));
    route
        .get("/catalogue", catalogue::index)
        .middleware(require_permission(Permission::CatalogueView));
    route
        .middleware(require_permission(Permission::CatalogueManage))
        .group(|route| {
            route.post("/catalogue/pages", catalogue::pages::store);
            route.put("/catalogue/pages/{id}", catalogue::pages::update);
            route.post("/catalogue/offers", catalogue::offers::store);
            route.put("/catalogue/offers/{id}", catalogue::offers::update);
        });
    route
        .get("/furniture", furniture::index)
        .middleware(require_permission(Permission::FurnitureView));
    route
        .middleware(require_permission(Permission::FurnitureManage))
        .group(|route| {
            route
                .post("/furniture", furniture::store)
                .middleware(laravel::http::middleware::LimitUploads::megabytes(17));
            route.put("/furniture/{id}", furniture::update);
            route.post("/furniture/imports", furniture::imports::store);
        });
}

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
    reload: Option<(&Rcon, &str)>,
) -> laravel::Result<Redirect> {
    let target = match result {
        Ok(target) => target,
        Err(error) => return Ok(Redirect::back().with("error", error.to_string())),
    };
    AuditLog::record(user, action, Some(&target), request.ip()).await?;
    let Some((rcon, key)) = reload else {
        return Ok(Redirect::back().with("status", format!("Database operation completed for {target}.")));
    };
    let reload = Reload::find(key).expect("known reload");
    if !user.permissions().await?.contains(&Permission::EmulatorReload) || rcon.reload(reload).await.is_err() {
        return Ok(Redirect::back().with(
            "status",
            format!(
                "Saved. Reload {} on the Emulator page to apply the changes.",
                reload.label
            ),
        ));
    }
    Ok(Redirect::back().with("status", format!("Saved and reloaded {}.", reload.label)))
}
