use laravel::inertia::{self, Props, props};
use laravel::prelude::*;
use serde_json::json;

use crate::models::User;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let user: Option<User> = request.user().await?;
        let permissions: Vec<&str> = match &user {
            Some(user) => user
                .permissions()
                .await?
                .into_iter()
                .map(|permission| permission.key())
                .collect(),
            None => Vec::new(),
        };
        let session = request.session().ok();

        Ok(props! {
            name => laravel::config().app.name.clone(),
            status => session.and_then(|session| session.get::<String>("status")),
            error => session.and_then(|session| session.get::<String>("error")),
            auth => json!({
                "user": user.as_ref().map(User::summary),
                "permissions": permissions,
            }),
        })
    }

    fn configure(&self, config: inertia::Config) -> inertia::Config {
        config.encrypt_history(true)
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
