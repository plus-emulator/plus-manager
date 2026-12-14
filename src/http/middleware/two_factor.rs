use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::models::User;
use crate::services::two_factor::Access;

#[middleware]
pub async fn require_two_factor(
    Authenticated(user): Authenticated<User>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    if Access::for_user(user.id, request.session()?).await?.blocked() {
        return Ok(Redirect::to("/two-factor").into_response());
    }
    Ok(next.run(request).await)
}
