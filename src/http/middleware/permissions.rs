use laravel::auth::Authenticated;
use laravel::http::{Next, Request, Response, middleware};

use crate::models::User;
use crate::support::permissions::Permission;

#[middleware]
pub async fn require_permission(
    Authenticated(user): Authenticated<User>,
    request: Request,
    next: Next,
    permission: Permission,
) -> laravel::Result<Response> {
    if !user.permissions().await?.contains(&permission) {
        tracing::warn!(actor_id = user.id, permission = permission.key(), "permission denied");
        laravel::abort!(403);
    }

    Ok(next.run(request).await)
}
