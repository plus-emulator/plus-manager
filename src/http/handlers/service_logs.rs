use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::services::system::ServiceManager;

pub async fn show(Params(name): Params<String>, manager: Inject<ServiceManager>) -> laravel::Result<Page> {
    let Some(service) = manager.find(&name) else {
        laravel::abort!(404);
    };

    let (log, read_error) = match manager.logs(&service.name).await {
        Ok(log) => (log, None),
        Err(error) => (String::new(), Some(error.to_string())),
    };

    Ok(inertia::render(
        "Server/Logs",
        props! { service => service.clone(), log, read_error },
    ))
}
