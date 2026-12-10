use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::prelude::*;
use laravel::validation::ValidRequest;

use crate::models::{AuditAction, AuditLog, User};

#[laravel::input]
#[validate(authenticated)]
pub struct UpdatePassword {
    #[validate(required, current_password)]
    current_password: Password,
    #[validate(required, password(min = 12), confirmed)]
    password: Password,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    auth: Auth<User>,
    input: ValidRequest<UpdatePassword>,
) -> laravel::Result<Redirect> {
    auth.update_password(&input.password).await?;
    AuditLog::record(&user, AuditAction::AccountPassword, None, input.request().ip()).await?;

    Ok(Redirect::back().with("status", "Your password is changed."))
}
