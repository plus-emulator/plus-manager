use laravel::inertia::{self, Page};
use serde_json::json;

use crate::services::two_factor;

pub async fn edit() -> laravel::Result<Page> {
    Ok(inertia::render(
        "Account/Edit",
        json!({ "twoFactorRequired": two_factor::required().await? }),
    ))
}
