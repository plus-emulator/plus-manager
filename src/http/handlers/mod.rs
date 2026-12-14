use crate::models::User;
use crate::support::permissions::{Permission, Permissions};

pub mod account;
pub mod account_passwords;
pub mod admins;
pub mod asset_files;
pub mod assets;
pub mod audit;
pub mod backup_restores;
pub mod backups;
pub mod client_plugins;
pub mod clothing;
pub mod clothing_sync;
pub mod dashboard;
pub mod emulator;
pub mod emulator_power;
pub mod emulator_reloads;
pub mod firewall;
pub mod firewall_rules;
pub mod firewall_switch;
pub mod hotel;
mod inputs;
pub mod maintenance;
pub mod plugins;
pub mod roles;
pub mod server;
pub mod service_logs;
pub mod service_power;
pub mod sessions;
pub mod theme_settings;
pub mod themes;
pub mod two_factor;
pub mod web_server;
pub mod web_server_config;
pub mod web_server_restores;
pub mod web_server_sites;

async fn authorize_write(user_id: u64, required: Permission) -> laravel::Result<(User, Permissions)> {
    let actor = User::find_or_fail(user_id).await?;
    let permissions = actor.permissions().await?;
    if !permissions.contains(&required) {
        laravel::abort!(403);
    }
    Ok((actor, permissions))
}
