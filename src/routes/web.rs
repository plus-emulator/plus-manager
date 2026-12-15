use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::prelude::*;

use laravel::http::middleware::LimitUploads;

use crate::http::handlers::{
    account, account_passwords, admins, asset_files, assets, audit, backup_restores, backups, client_plugins, clothing,
    clothing_sync, dashboard, emulator, emulator_power, emulator_reloads, firewall, firewall_rules, firewall_switch,
    hotel, maintenance, plugins, roles, server, service_logs, service_power, sessions, theme_settings, themes,
    two_factor, web_server, web_server_config, web_server_restores, web_server_sites,
};
use crate::http::middleware::{require_permission, require_two_factor};
use crate::support::permissions::Permission;

const PACKAGE_FORM_MB: usize = 256;

pub fn routes(route: &mut Router) {
    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", sessions::create);
        route.post("/login", sessions::store);
    });

    route.middleware(Authenticate).group(|route| {
        route.post("/logout", sessions::destroy);
        route.get("/two-factor", two_factor::show);
        route.post("/two-factor", two_factor::store);
        panel_routes(route);
    });

    route.fallback(async || laravel::abort(404));
}

fn panel_routes(route: &mut Router) {
    route.middleware(require_two_factor).group(|route| {
        route.get("/two-factor/recovery-codes", two_factor::recovery_codes);
        route.put("/account/two-factor", two_factor::update);
        hotel_routes(route);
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
            .put("/client-plugins/{id}", client_plugins::update)
            .middleware(require_permission(Permission::PluginsToggle));
        route
            .middleware(require_permission(Permission::PluginsInstall))
            .group(|route| {
                route
                    .post("/plugins", plugins::store)
                    .middleware(LimitUploads::megabytes(PACKAGE_FORM_MB));
                route.delete("/plugins/{id}", plugins::destroy);
                route
                    .post("/client-plugins", client_plugins::store)
                    .middleware(LimitUploads::megabytes(PACKAGE_FORM_MB));
                route.delete("/client-plugins/{id}", client_plugins::destroy);
            });

        route
            .get("/clothing", clothing::index)
            .middleware(require_permission(Permission::ClothingView));
        route
            .middleware(require_permission(Permission::ClothingManage))
            .group(|route| {
                route
                    .post("/clothing", clothing::store)
                    .middleware(LimitUploads::megabytes(17));
                route
                    .post("/clothing/activation", clothing::activate)
                    .middleware(LimitUploads::megabytes(1));
                route.post("/clothing/sync", clothing_sync::store);
                route.put("/clothing/{kind}/{id}", clothing::update);
            });

        route
            .get("/themes", themes::index)
            .middleware(require_permission(Permission::ThemesView));
        route
            .middleware(require_permission(Permission::ThemesManage))
            .group(|route| {
                route
                    .post("/themes", themes::store)
                    .middleware(LimitUploads::megabytes(PACKAGE_FORM_MB));
                route.put("/themes/settings", theme_settings::update);
                route.delete("/themes/{id}", themes::destroy);
            });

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

        route
            .middleware(require_permission(Permission::MaintenanceView))
            .group(|route| {
                route.get("/maintenance", maintenance::index);
                route.post("/maintenance", maintenance::store);
                route.get("/backups", backups::index);
                route
                    .delete("/backups/{id}", backups::destroy)
                    .middleware(require_permission(Permission::BackupsDelete));
                route
                    .post("/backups/{id}/restores", backup_restores::store)
                    .middleware(require_permission(Permission::BackupsRestore));
            });

        route
            .get("/server", server::index)
            .middleware(require_permission(Permission::ServerView));
        route
            .post("/server/services/{service}/power", service_power::store)
            .middleware(require_permission(Permission::ServicesPower));
        route
            .get("/server/services/{service}/logs", service_logs::show)
            .middleware(require_permission(Permission::ServicesLogs));

        route
            .middleware(require_permission(Permission::WebServerView))
            .group(|route| {
                route.get("/web-server", web_server::index);
                route.get("/web-server/config", web_server_config::edit);
            });
        route
            .middleware(require_permission(Permission::WebServerManage))
            .group(|route| {
                route.put("/web-server/config", web_server_config::update);
                route.post("/web-server/sites", web_server_sites::store);
                route.delete("/web-server/sites/{index}", web_server_sites::destroy);
                route.post("/web-server/backups/{name}/restore", web_server_restores::store);
            });

        route
            .get("/firewall", firewall::index)
            .middleware(require_permission(Permission::FirewallView));
        route
            .middleware(require_permission(Permission::FirewallManage))
            .group(|route| {
                route.post("/firewall/enable", firewall_switch::enable);
                route.post("/firewall/disable", firewall_switch::disable);
                route.post("/firewall/rules", firewall_rules::store);
                route.delete("/firewall/rules", firewall_rules::destroy);
            });

        route
            .middleware(require_permission(Permission::AssetsView))
            .group(|route| {
                route.get("/assets", assets::index);
                route.get("/assets/{root}", assets::show);
                route.get("/assets/{root}/file", asset_files::show);
            });
        route
            .middleware(require_permission(Permission::AssetsManage))
            .group(|route| {
                route
                    .post("/assets/{root}/files", asset_files::store)
                    .middleware(LimitUploads::megabytes(256));
                route.delete("/assets/{root}/files", asset_files::destroy);
            });
    });
}

fn hotel_routes(route: &mut Router) {
    use hotel::{catalogue, database, furniture, settings};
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
        .middleware(require_permission(Permission::DatabaseView))
        .group(|route| {
            route
                .middleware(require_permission(Permission::DatabaseBrowse))
                .group(|route| {
                    route
                        .post("/database/queries", hotel::database_queries::store)
                        .middleware(hotel::database::limit_requests(false));
                    route
                        .get("/database/rows", hotel::database_rows::show)
                        .middleware(hotel::database::limit_requests(false));
                    route
                        .post("/database/rows", hotel::database_rows::store)
                        .middleware(require_permission(Permission::DatabaseCreate))
                        .middleware(hotel::database::limit_requests(true));
                    route
                        .put("/database/rows", hotel::database_rows::update)
                        .middleware(require_permission(Permission::DatabaseEdit))
                        .middleware(hotel::database::limit_requests(true));
                    route
                        .delete("/database/rows", hotel::database_rows::destroy)
                        .middleware(require_permission(Permission::DatabaseDelete))
                        .middleware(hotel::database::limit_requests(true));
                    route
                        .post("/database/edits", hotel::database_edits::store)
                        .middleware(require_permission(Permission::DatabaseEdit))
                        .middleware(hotel::database::limit_requests(true));
                });
        });
    route
        .post("/database/checks", database::store)
        .middleware(hotel::database::maintenance);
    route
        .get("/catalogue/icons", hotel::catalogue_icons::show)
        .middleware(require_permission(Permission::CatalogueView));
    route
        .get("/catalogue", catalogue::index)
        .middleware(require_permission(Permission::CatalogueView));
    route
        .middleware(require_permission(Permission::CatalogueManage))
        .group(|route| {
            route.get("/catalogue/artwork", hotel::catalogue_icons::index);
            route.get("/catalogue/furniture", catalogue::furniture::index);
            route.get("/catalogue/roles", catalogue::roles::index);
            route.post("/catalogue/page-sorts", catalogue::page_sorts::store);
            route.post("/catalogue/page-moves", catalogue::page_moves::store);
            route.post("/catalogue/moves", catalogue::moves::store);
            route.post("/catalogue/removals", catalogue::removals::store);
            route.post("/catalogue/prices", catalogue::prices::store);
            route.post("/catalogue/bundles", catalogue::bundles::store);
            route.delete("/catalogue/pages/{id}", catalogue::pages::destroy);
            route.post("/catalogue/pages", catalogue::pages::store);
            route.put("/catalogue/pages/{id}", catalogue::pages::update);
            route.post("/catalogue/offers", catalogue::offers::store);
            route.put("/catalogue/offers/{id}", catalogue::offers::update);
        });
    route
        .get("/hotel-roles", hotel::roles::index)
        .middleware(require_permission(Permission::HotelRolesView));
    route
        .middleware(require_permission(Permission::HotelRolesManage))
        .group(|route| {
            route.post("/hotel-roles", hotel::roles::store);
            route.put("/hotel-roles/{id}", hotel::roles::update);
            route.delete("/hotel-roles/{id}", hotel::roles::destroy);
            route.put("/hotel-roles/{id}/access", hotel::role_access::update);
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
