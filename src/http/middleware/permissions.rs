use laravel::auth::Auth;
use laravel::http::{Next, Request, Response, middleware};

use crate::models::User;
use crate::support::permissions::Permission;

#[middleware]
pub async fn require_permission(
    _auth: Auth<User>,
    request: Request,
    next: Next,
    _permission: Permission,
) -> laravel::Result<Response> {
    Ok(next.run(request).await)
}
