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
    #[serde(rename = "admins.view")]
    AdminsView,
    #[serde(rename = "admins.manage")]
    AdminsManage,
    #[serde(rename = "roles.manage")]
    RolesManage,
    #[serde(rename = "audit.view")]
    AuditView,
}

pub struct PermissionInfo {
    pub permission: Permission,
    pub key: &'static str,
    pub group: &'static str,
    pub label: &'static str,
}

impl Permission {
    pub const ALL: [PermissionInfo; 9] = [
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
