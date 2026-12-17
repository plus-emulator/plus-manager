use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::services::nginx::WebServer;

pub async fn index(web_server: Inject<WebServer>) -> Page {
    let configured = web_server.configured();
    let editable = web_server.editable();
    let (sites, read_error) = if configured {
        match web_server.sites().await {
            Ok(sites) => (sites, None),
            Err(error) => (Vec::new(), Some(error.to_string())),
        }
    } else {
        (Vec::new(), None)
    };

    inertia::render("WebServer/Index", props! { configured, editable, sites, read_error })
}
