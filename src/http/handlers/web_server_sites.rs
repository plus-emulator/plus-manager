use laravel::prelude::*;
use laravel::validation::{InvalidInput, ValidRequest};

use crate::models::{AuditAction, AuditLog, User};
use crate::services::nginx::{WebServer, WebServerError, valid_domain};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreSite {
    #[validate(required, max_length(253))]
    domain: String,
    #[validate(required, min_value(1), max_value(65535))]
    port: u32,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DestroySite {
    #[validate(required)]
    name: String,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    web_server: Inject<WebServer>,
    input: ValidRequest<StoreSite>,
) -> laravel::Result<Redirect> {
    let domain = input.domain.trim();
    let mut errors = InvalidInput::new();
    if !valid_domain(domain) {
        errors.add("domain", "Use a domain name such as shop.example.com, in lowercase.");
    }
    let Ok(port) = u16::try_from(input.port) else {
        errors.add("port", "Use a port from 1 to 65535.");
        return Err(errors.into());
    };
    if !errors.is_empty() {
        return Err(errors.into());
    }

    match web_server.add_site(domain, port).await {
        Ok(()) => {}
        Err(error @ WebServerError::Exists) => {
            errors.add("domain", error.to_string());
            return Err(errors.into());
        }
        Err(error) => return Ok(Redirect::back().with("error", error.to_string())),
    }

    AuditLog::record(
        &user,
        AuditAction::WebServerSiteCreate,
        Some(domain),
        input.request().ip(),
    )
    .await?;

    Ok(Redirect::back().with("status", format!("The site {domain} is added.")))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    Params(index): Params<usize>,
    web_server: Inject<WebServer>,
    input: ValidRequest<DestroySite>,
) -> laravel::Result<Redirect> {
    if let Err(error) = web_server.delete_site(index, &input.name).await {
        return Ok(Redirect::back().with("error", error.to_string()));
    }

    AuditLog::record(
        &user,
        AuditAction::WebServerSiteDelete,
        Some(&input.name),
        input.request().ip(),
    )
    .await?;

    Ok(Redirect::back().with("status", format!("The site {} is deleted.", input.name)))
}
