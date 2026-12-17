use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::services::firewall::Firewall;

pub async fn index(firewall: Inject<Firewall>) -> Page {
    let configured = firewall.configured();
    let windows = firewall.windows();
    let protected_ports = firewall.protected_ports().to_vec();
    let (firewall_status, rules, read_error) = if configured {
        match tokio::join!(firewall.status(), firewall.rules()) {
            (Ok(status), Ok(rules)) => (Some(status), rules, None),
            (Err(error), _) | (_, Err(error)) => (None, Vec::new(), Some(error.to_string())),
        }
    } else {
        (None, Vec::new(), None)
    };
    let ports = firewall.listening(&rules).await;

    inertia::render(
        "Firewall/Index",
        props! { configured, firewall_status, rules, ports, protected_ports, read_error, windows },
    )
}
