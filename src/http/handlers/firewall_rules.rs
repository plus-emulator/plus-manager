use laravel::prelude::*;
use laravel::validation::{InvalidInput, ValidRequest};

use crate::models::{AuditAction, AuditLog, User};
use crate::services::firewall::{
    Firewall, NewRule, Protocol, RuleAction, is_range, valid_comment, valid_ports, valid_source,
};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreRule {
    action: RuleAction,
    #[validate(required, max_length(64))]
    port: String,
    protocol: Protocol,
    from: Option<String>,
    comment: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DestroyRule {
    #[validate(required, max_length(500))]
    spec: String,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    firewall: Inject<Firewall>,
    input: ValidRequest<StoreRule>,
) -> laravel::Result<Redirect> {
    let present = |value: &Option<String>| {
        value
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    let rule = NewRule {
        action: input.action,
        port: input.port.trim().to_owned(),
        protocol: input.protocol,
        from: present(&input.from),
        comment: present(&input.comment),
    };

    let mut errors = InvalidInput::new();
    if !valid_ports(&rule.port) {
        errors.add(
            "port",
            "Use a port from 1 to 65535, a range such as 6000:6007, or a list such as 80,443.",
        );
    } else if let Some(port) = firewall.blocks_protected_port(&rule) {
        errors.add(
            "port",
            format!("Port {port} must stay open, so nobody is locked out. Block one address instead."),
        );
    }
    if is_range(&rule.port) && rule.protocol == Protocol::Any {
        errors.add("protocol", "A port range or list needs TCP or UDP.");
    }
    if rule.from.as_deref().is_some_and(|from| !valid_source(from)) {
        errors.add(
            "from",
            "Use an IP address such as 203.0.113.7, or a network such as 203.0.113.0/24.",
        );
    }
    if rule.comment.as_deref().is_some_and(|comment| !valid_comment(comment)) {
        errors.add(
            "comment",
            "Use at most 60 letters, digits, spaces and . _ - : ( ) /. Quotes are not allowed.",
        );
    }
    if !errors.is_empty() {
        return Err(errors.into());
    }

    let spec = match firewall.add(&rule).await {
        Ok(spec) => spec,
        Err(error) => return Ok(Redirect::back().with("error", error.to_string())),
    };

    AuditLog::record(
        &user,
        AuditAction::FirewallRuleCreate,
        Some(&spec),
        input.request().ip(),
    )
    .await?;

    Ok(Redirect::back().with("status", "The firewall rule is added."))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    firewall: Inject<Firewall>,
    input: ValidRequest<DestroyRule>,
) -> laravel::Result<Redirect> {
    if let Err(error) = firewall.delete(&input.spec).await {
        return Ok(Redirect::back().with("error", error.to_string()));
    }

    AuditLog::record(
        &user,
        AuditAction::FirewallRuleDelete,
        Some(&input.spec),
        input.request().ip(),
    )
    .await?;

    Ok(Redirect::back().with("status", "The firewall rule is deleted."))
}
