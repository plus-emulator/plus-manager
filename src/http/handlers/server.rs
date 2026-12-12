use std::convert::Infallible;

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::task;
use serde_json::json;

use crate::services::resources::Resources;
use crate::services::system::ServiceManager;

pub async fn index(manager: Inject<ServiceManager>) -> Page {
    let list = manager.services();
    let states = task::map(list, list.len().max(1), async |service| {
        let state = manager.state(&service.name).await;

        Ok::<_, Infallible>(json!({
            "name": service.name,
            "label": service.label,
            "state": state,
            "can_stop": service.can_stop,
            "is_emulator": manager.is_emulator(&service.name),
        }))
    });
    let (services, resources) = tokio::join!(states, Resources::read());
    let Ok(services) = services;

    inertia::render("Server/Index", props! { services, resources })
}
