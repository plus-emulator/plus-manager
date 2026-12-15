use std::collections::BTreeSet;

use laravel::Enum;
use serde::{Deserialize, Serialize};

pub type Permissions = BTreeSet<Permission>;

pub struct PermissionInfo {
    pub permission: Permission,
    pub key: &'static str,
    pub group: &'static str,
    pub label: &'static str,
}

macro_rules! permissions {
    ($($variant:ident, $key:literal, $group:literal, $label:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Enum)]
        pub enum Permission {
            $(#[serde(rename = $key)] $variant,)*
        }

        impl Permission {
            pub const ALL: &[PermissionInfo] = &[
                $(PermissionInfo { permission: Self::$variant, key: $key, group: $group, label: $label },)*
            ];

            pub fn key(self) -> &'static str {
                match self { $(Self::$variant => $key,)* }
            }
        }
    };
}

permissions! {
    EmulatorView, "emulator.view", "Emulator", "See the emulator status";
    EmulatorPower, "emulator.power", "Emulator", "Start, stop and restart the emulator";
    EmulatorReload, "emulator.reload", "Emulator", "Reload emulator data";
    PluginsView, "plugins.view", "Plugins", "See the plugins";
    PluginsToggle, "plugins.toggle", "Plugins", "Switch plugins on and off";
    PluginsInstall, "plugins.install", "Plugins", "Upload and delete plugins. A plugin runs code on the server and in the client";
    AdminsView, "admins.view", "Admins", "See the admins";
    AdminsManage, "admins.manage", "Admins", "Create, change and delete admins";
    RolesManage, "roles.manage", "Admins", "Create, change and delete roles";
    AuditView, "audit.view", "Audit", "See the audit log";
    ServerView, "server.view", "Server", "See the server resources and services";
    ServicesPower, "services.power", "Server", "Start, stop and restart hotel services";
    ServicesLogs, "services.logs", "Server", "Read service logs";
    WebServerView, "webserver.view", "Web server", "See the web server sites and config";
    WebServerManage, "webserver.manage", "Web server", "Change the web server config";
    FirewallView, "firewall.view", "Firewall", "See the firewall rules";
    FirewallManage, "firewall.manage", "Firewall", "Change the firewall rules and switch it on and off";
    AssetsView, "assets.view", "Assets", "Browse the hotel assets";
    AssetsManage, "assets.manage", "Assets", "Upload and delete hotel assets";
    ThemesView, "themes.view", "Themes", "See the themes";
    ThemesManage, "themes.manage", "Themes", "Upload, delete and choose themes";
    HotelView, "hotel.view", "Hotel settings", "See hotel settings";
    HotelManage, "hotel.manage", "Hotel settings", "Change hotel settings";
    HotelRolesView, "hotel_roles.view", "Hotel roles", "See the hotel roles and what each role may do";
    HotelRolesManage, "hotel_roles.manage", "Hotel roles", "Create, change and delete hotel roles. A role can give players staff powers in the hotel";
    DatabaseView, "database.view", "Database", "See database";
    DatabaseBrowse, "database.browse", "Database", "Browse approved rows";
    DatabaseQuery, "database.query", "Database", "Run SELECT and preview permitted row changes in SQL";
    DatabaseCreate, "database.create", "Database", "Create approved rows with password confirmation";
    DatabaseEdit, "database.edit", "Database", "Edit hotel data, including prices and balances, with password confirmation";
    DatabaseDelete, "database.delete", "Database", "Delete one approved row with password confirmation";
    DatabaseManage, "database.manage", "Database", "Check supported tables";
    DatabaseAnalyze, "database.analyze", "Database", "Refresh table statistics";
    FurnitureView, "furniture.view", "Furniture", "See furniture";
    FurnitureManage, "furniture.manage", "Furniture", "Edit furniture and import asset bundles";
    CatalogueView, "catalogue.view", "Catalogue", "See catalogue";
    CatalogueManage, "catalogue.manage", "Catalogue", "Edit pages, offers and prices";
    ClothingView, "clothing.view", "Clothing", "See the clothing";
    ClothingManage, "clothing.manage", "Clothing", "Import clothing and change who can wear it";
    MaintenanceView, "maintenance.view", "Maintenance", "See updates and backups";
    UpdatesManage, "updates.manage", "Maintenance", "Check for and install updates";
    BackupsCreate, "backups.create", "Maintenance", "Create backups";
    BackupsRestore, "backups.restore", "Maintenance", "Restore the hotel database or assets";
    BackupsDelete, "backups.delete", "Maintenance", "Delete R2 backups";
}

impl Permission {
    pub fn every() -> Permissions {
        Self::ALL.iter().map(|info| info.permission).collect()
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|info| info.key == key)
            .map(|info| info.permission)
    }
}
