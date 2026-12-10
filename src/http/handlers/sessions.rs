use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::inertia::{self, Inertia, Page};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::{ValidRequest, invalid};

use crate::http::handlers::dashboard;
use crate::models::{AuditAction, AuditLog, User};

#[laravel::input]
#[validate(anyone)]
pub struct Login {
    #[transform(lowercase)]
    #[validate(required, max_length(255))]
    username: String,
    #[validate(required)]
    password: Password,
    #[serde(default)]
    remember: bool,
}

#[laravel::auth::page(login)]
pub async fn create() -> Page {
    inertia::render("Auth/Login", ())
}

pub async fn store(auth: Auth<User>, login: ValidRequest<Login>) -> laravel::Result<Redirect> {
    let ip = login.request().ip();
    let limit = Limit::per_minute(5);
    let key = format!("login:{}|{ip}", login.username);

    if let Err(throttled) = rate_limit::check(&key, limit).await? {
        let seconds = throttled.retry_after().as_secs().max(1);

        invalid!(username => format!("Too many failed logins. Try again in {seconds} seconds."));
    }

    let user = match auth
        .attempt(&login.username, &login.password)
        .remember(login.remember)
        .await
    {
        Ok(user) => user,
        Err(error) => {
            rate_limit::hit(&key, limit).await?;

            return Err(error);
        }
    };

    rate_limit::clear(&key).await?;
    AuditLog::record(&user, AuditAction::Login, None, ip).await?;

    Ok(Redirect::intended(dashboard::show, ()))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    auth: Auth<User>,
    inertia: Inertia,
    request: Request,
) -> laravel::Result<Redirect> {
    auth.logout().await?;
    inertia.clear_history();
    AuditLog::record(&user, AuditAction::Logout, None, request.ip()).await?;

    Ok(Redirect::to("/login"))
}
