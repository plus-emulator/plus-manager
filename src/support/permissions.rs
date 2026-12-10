use std::collections::BTreeSet;

use laravel::Enum;
use serde::{Deserialize, Serialize};

pub type Permissions = BTreeSet<Permission>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Enum)]
pub enum Permission {
    #[serde(rename = "emulator.view")]
    EmulatorView,
    #[serde(rename = "emulator.power")]
    EmulatorPower,
    #[serde(rename = "emulator.reload")]
    EmulatorReload,
    #[serde(rename = "plugins.view")]
    PluginsView,
    #[serde(rename = "plugins.toggle")]
    PluginsToggle,
    #[serde(rename = "plugins.install")]
    PluginsInstall,
    #[serde(rename = "admins.view")]
    AdminsView,
    #[serde(rename = "admins.manage")]
    AdminsManage,
    #[serde(rename = "roles.manage")]
    RolesManage,
    #[serde(rename = "audit.view")]
    AuditView,
    #[serde(rename = "server.view")]
    ServerView,
    #[serde(rename = "services.power")]
    ServicesPower,
    #[serde(rename = "services.logs")]
    ServicesLogs,
    #[serde(rename = "webserver.view")]
    WebServerView,
    #[serde(rename = "webserver.manage")]
    WebServerManage,
    #[serde(rename = "firewall.view")]
    FirewallView,
    #[serde(rename = "firewall.manage")]
    FirewallManage,
    #[serde(rename = "assets.view")]
    AssetsView,
    #[serde(rename = "assets.manage")]
    AssetsManage,
    #[serde(rename = "themes.view")]
    ThemesView,
    #[serde(rename = "themes.manage")]
    ThemesManage,
}

pub struct PermissionInfo {
    pub permission: Permission,
    pub key: &'static str,
    pub group: &'static str,
    pub label: &'static str,
}

impl Permission {
    pub const ALL: [PermissionInfo; 21] = [
        PermissionInfo {
            permission: Self::EmulatorView,
            key: "emulator.view",
            group: "Emulator",
            label: "See the emulator status",
        },
        PermissionInfo {
            permission: Self::EmulatorPower,
            key: "emulator.power",
            group: "Emulator",
            label: "Start, stop and restart the emulator",
        },
        PermissionInfo {
            permission: Self::EmulatorReload,
            key: "emulator.reload",
            group: "Emulator",
            label: "Reload emulator data",
        },
        PermissionInfo {
            permission: Self::PluginsView,
            key: "plugins.view",
            group: "Plugins",
            label: "See the plugins",
        },
        PermissionInfo {
            permission: Self::PluginsToggle,
            key: "plugins.toggle",
            group: "Plugins",
            label: "Switch plugins on and off",
        },
        PermissionInfo {
            permission: Self::PluginsInstall,
            key: "plugins.install",
            group: "Plugins",
            label: "Upload and delete plugins. A plugin runs code on the server and in the client",
        },
        PermissionInfo {
            permission: Self::AdminsView,
            key: "admins.view",
            group: "Admins",
            label: "See the admins",
        },
        PermissionInfo {
            permission: Self::AdminsManage,
            key: "admins.manage",
            group: "Admins",
            label: "Create, change and delete admins",
        },
        PermissionInfo {
            permission: Self::RolesManage,
            key: "roles.manage",
            group: "Admins",
            label: "Create, change and delete roles",
        },
        PermissionInfo {
            permission: Self::AuditView,
            key: "audit.view",
            group: "Audit",
            label: "See the audit log",
        },
        PermissionInfo {
            permission: Self::ServerView,
            key: "server.view",
            group: "Server",
            label: "See the server resources and services",
        },
        PermissionInfo {
            permission: Self::ServicesPower,
            key: "services.power",
            group: "Server",
            label: "Start, stop and restart hotel services",
        },
        PermissionInfo {
            permission: Self::ServicesLogs,
            key: "services.logs",
            group: "Server",
            label: "Read service logs",
        },
        PermissionInfo {
            permission: Self::WebServerView,
            key: "webserver.view",
            group: "Web server",
            label: "See the web server sites and config",
        },
        PermissionInfo {
            permission: Self::WebServerManage,
            key: "webserver.manage",
            group: "Web server",
            label: "Change the web server config",
        },
        PermissionInfo {
            permission: Self::FirewallView,
            key: "firewall.view",
            group: "Firewall",
            label: "See the firewall rules",
        },
        PermissionInfo {
            permission: Self::FirewallManage,
            key: "firewall.manage",
            group: "Firewall",
            label: "Change the firewall rules and switch it on and off",
        },
        PermissionInfo {
            permission: Self::AssetsView,
            key: "assets.view",
            group: "Assets",
            label: "Browse the hotel assets",
        },
        PermissionInfo {
            permission: Self::AssetsManage,
            key: "assets.manage",
            group: "Assets",
            label: "Upload and delete hotel assets",
        },
        PermissionInfo {
            permission: Self::ThemesView,
            key: "themes.view",
            group: "Themes",
            label: "See the themes",
        },
        PermissionInfo {
            permission: Self::ThemesManage,
            key: "themes.manage",
            group: "Themes",
            label: "Upload, delete and choose themes",
        },
    ];

    pub fn info(self) -> &'static PermissionInfo {
        Self::ALL
            .iter()
            .find(|info| info.permission == self)
            .expect("every permission is in the table")
    }

    pub fn key(self) -> &'static str {
        self.info().key
    }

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
