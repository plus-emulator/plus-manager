use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::json;

use crate::services::resources::Resources;
use crate::services::system::ServiceManager;

pub async fn index(manager: Inject<ServiceManager>) -> Page {
    let mut services = Vec::new();
    for service in manager.services() {
        let state = manager.state(&service.name).await;
        services.push(json!({
            "name": service.name,
            "label": service.label,
            "state": state,
            "can_stop": service.can_stop,
        }));
    }
    let resources = Resources::read().await;

    inertia::render("Server/Index", props! { services, resources })
}
