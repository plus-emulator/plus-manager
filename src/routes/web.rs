use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::prelude::*;

use crate::http::handlers::{
    account, account_passwords, admins, audit, dashboard, emulator, emulator_power, emulator_reloads, plugins, roles,
    sessions,
};
use crate::http::middleware::require_permission;
use crate::support::permissions::Permission;

pub fn routes(route: &mut Router) {
    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", sessions::create);
        route.post("/login", sessions::store);
    });

    route.middleware(Authenticate).group(|route| {
        route.post("/logout", sessions::destroy);

        route.get("/", dashboard::show);
        route.get("/account", account::edit);
        route.put("/account/password", account_passwords::update);

        route
            .get("/emulator", emulator::show)
            .middleware(require_permission(Permission::EmulatorView));
        route
            .post("/emulator/power", emulator_power::store)
            .middleware(require_permission(Permission::EmulatorPower));
        route
            .post("/emulator/reloads", emulator_reloads::store)
            .middleware(require_permission(Permission::EmulatorReload));

        route
            .get("/plugins", plugins::index)
            .middleware(require_permission(Permission::PluginsView));
        route
            .put("/plugins/{id}", plugins::update)
            .middleware(require_permission(Permission::PluginsToggle));

        route
            .get("/admins", admins::index)
            .middleware(require_permission(Permission::AdminsView));
        route
            .post("/admins", admins::store)
            .middleware(require_permission(Permission::AdminsManage));
        route
            .put("/admins/{user}", admins::update)
            .middleware(require_permission(Permission::AdminsManage));
        route
            .delete("/admins/{user}", admins::destroy)
            .middleware(require_permission(Permission::AdminsManage));

        route
            .middleware(require_permission(Permission::RolesManage))
            .group(|route| {
                route.get("/roles", roles::index);
                route.post("/roles", roles::store);
                route.put("/roles/{role}", roles::update);
                route.delete("/roles/{role}", roles::destroy);
            });

        route
            .get("/audit", audit::index)
            .middleware(require_permission(Permission::AuditView));
    });

    route.fallback(async || laravel::abort(404));
}
