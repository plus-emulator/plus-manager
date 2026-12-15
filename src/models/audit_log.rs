use std::net::IpAddr;

use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use serde::Serialize;

use crate::models::User;

#[model]
pub struct AuditLog {
    pub id: u64,
    pub user_id: Option<u64>,
    pub username: String,
    pub action: String,
    pub target: Option<String>,
    pub ip: Option<String>,
    pub created_at: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuditAction {
    HotelUpdate,
    HotelRolesCreate,
    HotelRolesUpdate,
    HotelRolesDelete,
    HotelRolesAccess,
    DatabaseDenied,
    DatabasePending,
    DatabaseQuery,
    DatabaseCreate,
    DatabaseDelete,
    DatabaseEdit,
    DatabaseCheck,
    DatabaseAnalyze,
    FurnitureCreate,
    FurnitureUpdate,
    FurnitureImport,
    PageCreate,
    PageUpdate,
    OfferCreate,
    OfferUpdate,
    BundleCreate,
    PricesUpdate,
    OffersRemove,
    OffersMove,
    PageDelete,
    PageMove,
    PageSort,
    Login,
    Logout,
    AccountPassword,
    TwoFactorPolicy,
    TwoFactorEnrolled,
    TwoFactorVerified,
    TwoFactorRecovered,
    TwoFactorDenied,
    EmulatorStart,
    EmulatorStop,
    EmulatorRestart,
    EmulatorReload,
    PluginsEnable,
    PluginsDisable,
    AdminsCreate,
    AdminsUpdate,
    AdminsDelete,
    RolesCreate,
    RolesUpdate,
    RolesDelete,
    MaintenanceUnconfirmed,
    MaintenanceCheck,
    MaintenanceUpdate,
    MaintenanceBackup,
    MaintenanceRestore,
    MaintenanceAssets,
    BackupDelete,
    BackupRestore,
    ServiceStart,
    ServiceStop,
    ServiceRestart,
    WebServerUpdate,
    WebServerSiteCreate,
    WebServerSiteDelete,
    WebServerRestore,
    FirewallEnable,
    FirewallDisable,
    FirewallRuleCreate,
    FirewallRuleDelete,
    AssetUpload,
    AssetDelete,
    ThemeUpload,
    ClothingUpload,
    ClothingUpdate,
    ClothingSync,
    ThemeDelete,
    ThemeSettings,
    ClientPluginUpload,
    ClientPluginDelete,
    ClientPluginEnable,
    ClientPluginDisable,
    PluginsUpload,
    PluginsDelete,
}

impl AuditAction {
    pub fn key(self) -> &'static str {
        match self {
            Self::HotelUpdate => "hotel.update",
            Self::HotelRolesCreate => "hotel_roles.create",
            Self::HotelRolesUpdate => "hotel_roles.update",
            Self::HotelRolesDelete => "hotel_roles.delete",
            Self::HotelRolesAccess => "hotel_roles.access",
            Self::DatabaseDenied => "database.denied",
            Self::DatabasePending => "database.pending",
            Self::DatabaseQuery => "database.query",
            Self::DatabaseCreate => "database.create",
            Self::DatabaseDelete => "database.delete",
            Self::DatabaseEdit => "database.edit",
            Self::DatabaseCheck => "database.check",
            Self::DatabaseAnalyze => "database.analyze",
            Self::FurnitureCreate => "furniture.create",
            Self::FurnitureUpdate => "furniture.update",
            Self::FurnitureImport => "furniture.import",
            Self::PageCreate => "catalogue.page_create",
            Self::PageUpdate => "catalogue.page_update",
            Self::OfferCreate => "catalogue.offer_create",
            Self::OfferUpdate => "catalogue.offer_update",
            Self::BundleCreate => "catalogue.bundle_create",
            Self::PricesUpdate => "catalogue.prices_update",
            Self::OffersRemove => "catalogue.offers_remove",
            Self::OffersMove => "catalogue.offers_move",
            Self::PageDelete => "catalogue.page_delete",
            Self::PageMove => "catalogue.page_move",
            Self::PageSort => "catalogue.page_sort",
            Self::Login => "auth.login",
            Self::Logout => "auth.logout",
            Self::AccountPassword => "account.password",
            Self::TwoFactorPolicy => "auth.two_factor_policy",
            Self::TwoFactorEnrolled => "auth.two_factor_enrolled",
            Self::TwoFactorVerified => "auth.two_factor_verified",
            Self::TwoFactorRecovered => "auth.two_factor_recovered",
            Self::TwoFactorDenied => "auth.two_factor_denied",
            Self::EmulatorStart => "emulator.start",
            Self::EmulatorStop => "emulator.stop",
            Self::EmulatorRestart => "emulator.restart",
            Self::EmulatorReload => "emulator.reload",
            Self::PluginsEnable => "plugins.enable",
            Self::PluginsDisable => "plugins.disable",
            Self::AdminsCreate => "admins.create",
            Self::AdminsUpdate => "admins.update",
            Self::AdminsDelete => "admins.delete",
            Self::RolesCreate => "roles.create",
            Self::RolesUpdate => "roles.update",
            Self::RolesDelete => "roles.delete",
            Self::MaintenanceUnconfirmed => "maintenance.unconfirmed",
            Self::MaintenanceCheck => "maintenance.check",
            Self::MaintenanceUpdate => "maintenance.update",
            Self::MaintenanceBackup => "maintenance.backup",
            Self::MaintenanceRestore => "maintenance.restore",
            Self::MaintenanceAssets => "maintenance.assets",
            Self::BackupDelete => "backups.delete",
            Self::BackupRestore => "backups.restore",
            Self::ServiceStart => "service.start",
            Self::ServiceStop => "service.stop",
            Self::ServiceRestart => "service.restart",
            Self::WebServerUpdate => "webserver.update",
            Self::WebServerSiteCreate => "webserver.site_create",
            Self::WebServerSiteDelete => "webserver.site_delete",
            Self::WebServerRestore => "webserver.restore",
            Self::FirewallEnable => "firewall.enable",
            Self::FirewallDisable => "firewall.disable",
            Self::FirewallRuleCreate => "firewall.rule_create",
            Self::FirewallRuleDelete => "firewall.rule_delete",
            Self::AssetUpload => "asset.upload",
            Self::AssetDelete => "asset.delete",
            Self::ThemeUpload => "theme.upload",
            Self::ClothingUpload => "clothing.upload",
            Self::ClothingUpdate => "clothing.update",
            Self::ClothingSync => "clothing.sync",
            Self::ThemeDelete => "theme.delete",
            Self::ThemeSettings => "theme.settings",
            Self::ClientPluginUpload => "client_plugin.upload",
            Self::ClientPluginDelete => "client_plugin.delete",
            Self::ClientPluginEnable => "client_plugin.enable",
            Self::ClientPluginDisable => "client_plugin.disable",
            Self::PluginsUpload => "plugins.upload",
            Self::PluginsDelete => "plugins.delete",
        }
    }
}

#[derive(Serialize)]
pub struct AuditEntry {
    pub id: u64,
    pub username: String,
    pub action: String,
    pub target: Option<String>,
    pub ip: Option<String>,
    pub created_at: Timestamp,
}

impl AuditLog {
    pub async fn record(actor: &User, action: AuditAction, target: Option<&str>, ip: IpAddr) -> laravel::Result<()> {
        create!(AuditLog {
            user_id: Some(actor.id),
            username: &actor.username,
            action: action.key(),
            target: target.map(str::to_owned),
            ip: Some(ip.to_string()),
        })
        .await
        .inspect_err(|_| {
            tracing::error!(
                actor_id = actor.id,
                action = action.key(),
                "could not record audit event"
            )
        })?;

        Ok(())
    }

    pub fn entry(self) -> AuditEntry {
        AuditEntry {
            id: self.id,
            username: self.username,
            action: self.action,
            target: self.target,
            ip: self.ip,
            created_at: self.created_at,
        }
    }
}

#[factory(AuditLog)]
pub struct AuditLogFactory;

impl AuditLogFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<AuditLog> {
        create!(AuditLog {
            user_id: None::<u64>,
            username: fake.user_name().to_lowercase(),
            action: "auth.login",
            target: None::<String>,
            ip: Some("127.0.0.1"),
        })
    }
}
