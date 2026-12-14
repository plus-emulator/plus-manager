use laravel::hash::{self, Password};
use laravel::inertia::{self, Inertia, props};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::{ValidRequest, invalid};
use laravel::{crypt, db};

use crate::models::{AuditAction, AuditLog, User};
use crate::services::two_factor::{self, Access, Verification};

#[laravel::input]
#[validate(authenticated)]
pub struct Policy {
    #[validate(required)]
    required: bool,
    #[validate(required)]
    current_password: Password,
}

#[laravel::input]
#[validate(authenticated)]
pub struct Challenge {
    #[validate(required, max_length(20))]
    code: String,
    current_password: Option<Password>,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    session: Session,
    input: ValidRequest<Policy>,
) -> laravel::Result<Redirect> {
    if !user.is_super_admin {
        laravel::abort!(403);
    }
    let key = format!("two-factor-policy:{}", user.id);
    if rate_limit::attempt(&key, Limit::per_minute(5)).await?.is_err() {
        invalid!(current_password => "Too many attempts. Try again in a minute.");
    }
    check_password(&user, Some(&input.current_password)).await?;
    db::transaction(async |_| {
        let actor = User::find_or_fail(user.id).await?;
        if !actor.is_super_admin {
            laravel::abort!(403);
        }
        two_factor::set_required(input.required).await?;
        let target = if input.required { "required" } else { "optional" };
        AuditLog::record(&actor, AuditAction::TwoFactorPolicy, Some(target), input.request().ip()).await
    })
    .await?;
    rate_limit::clear(&key).await?;
    if Access::for_user(user.id, &session).await?.blocked() {
        return Ok(Redirect::to("/two-factor"));
    }
    Ok(Redirect::to("/account").with("status", "Two-factor policy updated."))
}

pub async fn show(Authenticated(user): Authenticated<User>, session: Session) -> laravel::Result<Response> {
    let setup = match Access::for_user(user.id, &session).await? {
        Access::Allowed => return Ok(Redirect::to("/").into_response()),
        Access::Enroll => Some(two_factor::setup(&user, &session)?),
        Access::Challenge(_) => None,
    };
    Ok(inertia::render("Auth/TwoFactor", props! { setup })
        .clear_history()
        .with_header("cache-control", "no-store")
        .into_response())
}

async fn check_password(user: &User, password: Option<&Password>) -> laravel::Result<()> {
    if let Some(password) = password
        && hash::check(password, &user.password).await
    {
        return Ok(());
    }
    invalid!(current_password => "Enter your current password.");
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    session: Session,
    inertia: Inertia,
    input: ValidRequest<Challenge>,
) -> laravel::Result<Redirect> {
    let key = format!("two-factor:{}", user.id);
    if rate_limit::attempt(&key, Limit::per_minute(5)).await?.is_err() {
        invalid!(code => "Too many attempts. Try again in a minute.");
    }
    let daily = format!("two-factor-day:{}", user.id);
    if rate_limit::attempt(&daily, Limit::per_day(20)).await?.is_err() {
        invalid!(code => "You reached the daily limit for verification attempts. Try again tomorrow.");
    }
    let ip = input.request().ip();
    let redirect = match Access::for_user(user.id, &session).await? {
        Access::Allowed => return Ok(Redirect::to("/")),
        Access::Enroll => {
            check_password(&user, input.current_password.as_ref()).await?;
            let (secret, codes) = two_factor::enroll(&user, &session, &input.code).await?;
            AuditLog::record(&user, AuditAction::TwoFactorEnrolled, None, ip).await?;
            two_factor::verified(&user, &session, &secret)?;
            session.flash("recovery_codes", crypt::encrypt((user.id, codes))?);
            Redirect::to("/two-factor/recovery-codes")
        }
        Access::Challenge(secret) => {
            let action = match two_factor::verify(&user, &secret, &input.code).await? {
                Verification::Authenticator => AuditAction::TwoFactorVerified,
                Verification::Recovery => AuditAction::TwoFactorRecovered,
                Verification::Denied => {
                    AuditLog::record(&user, AuditAction::TwoFactorDenied, None, ip).await?;
                    invalid!(code => "Use a new authenticator code or an unused recovery code.");
                }
            };
            AuditLog::record(&user, action, None, ip).await?;
            two_factor::verified(&user, &session, &secret)?;
            Redirect::to("/")
        }
    };
    inertia.clear_history();
    rate_limit::clear(&daily).await?;
    rate_limit::clear(&key).await?;
    Ok(redirect)
}

pub async fn recovery_codes(Authenticated(user): Authenticated<User>, session: Session) -> laravel::Result<Response> {
    let Some(payload) = session.pull::<String>("recovery_codes") else {
        return Ok(Redirect::to("/").into_response());
    };
    let (id, codes): (u64, Vec<String>) = crypt::decrypt(&payload)?;
    if id != user.id {
        laravel::abort!(403);
    }
    Ok(inertia::render("Auth/RecoveryCodes", props! { codes })
        .with_header("cache-control", "no-store")
        .into_response())
}
