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
    let key = format!("login:{}|{ip}", login.username);

    // Count the tries before the password check, so parallel tries cannot all pass the limit.
    // The address limit is never cleared, so one address cannot try many usernames.
    throttle(
        &format!("login-ip:{ip}"),
        Limit::per_minute(20),
        "Too many logins from your address",
    )
    .await?;
    throttle(&key, Limit::per_minute(5), "Too many failed logins").await?;

    let user = auth
        .attempt(&login.username, &login.password)
        .remember(login.remember)
        .await?;

    rate_limit::clear(&key).await?;
    AuditLog::record(&user, AuditAction::Login, None, ip).await?;

    Ok(Redirect::intended(dashboard::show, ()))
}

async fn throttle(key: &str, limit: Limit, reason: &str) -> laravel::Result<()> {
    if let Err(throttled) = rate_limit::attempt(key, limit).await? {
        let seconds = throttled.retry_after().as_secs().max(1);

        invalid!(username => format!("{reason}. Try again in {seconds} seconds."));
    }

    Ok(())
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
