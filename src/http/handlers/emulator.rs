use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::json;

use crate::services::rcon::{RELOADS, Rcon};
use crate::services::system::{EmulatorStatus, ServiceManager};

pub async fn show(service: Inject<ServiceManager>, rcon: Inject<Rcon>) -> Page {
    let emulator = EmulatorStatus::check(&service, &rcon).await;
    let reloads: Vec<_> = RELOADS
        .iter()
        .map(|reload| json!({ "key": reload.key, "label": reload.label }))
        .collect();

    inertia::render("Emulator/Show", props! { emulator, reloads })
}
