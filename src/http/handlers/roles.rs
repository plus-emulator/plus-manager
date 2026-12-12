use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde::Serialize;

use crate::models::{AuditAction, AuditLog, Role, RolePolicy, User};
use crate::support::permissions::{Permission, Permissions};

#[laravel::input]
#[validate(authenticated)]
pub struct NewRole {
    #[validate(required, max_length(255), unique(Role::name))]
    name: String,
    #[serde(default)]
    #[validate(max_items(50))]
    permissions: Vec<Permission>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct EditRole {
    #[validate(required, max_length(255), unique(Role::name, ignore = route("role")))]
    name: String,
    #[serde(default)]
    #[validate(max_items(50))]
    permissions: Vec<Permission>,
}

#[derive(Serialize)]
struct RoleRow {
    id: u64,
    name: String,
    permissions: Vec<&'static str>,
    editable: bool,
}

#[derive(Serialize)]
struct PermissionOption {
    key: &'static str,
    group: &'static str,
    label: &'static str,
    grantable: bool,
}

pub async fn index(Authenticated(actor): Authenticated<User>) -> laravel::Result<Page> {
    let actor_permissions = actor.permissions().await?;

    let roles = Role::query().order_by(Role::name).get().await?;
    let ids: Vec<u64> = roles.iter().map(|role| role.id).collect();
    let mut role_permissions = Role::permissions_of(&ids).await?;
    let roles: Vec<RoleRow> = roles
        .into_iter()
        .map(|role| {
            let permissions = role_permissions.remove(&role.id).unwrap_or_default();

            RoleRow {
                id: role.id,
                name: role.name,
                editable: RolePolicy::can_edit(&actor_permissions, &permissions),
                permissions: permissions.into_iter().map(Permission::key).collect(),
            }
        })
        .collect();

    let permissions: Vec<PermissionOption> = Permission::ALL
        .iter()
        .map(|info| PermissionOption {
            key: info.key,
            group: info.group,
            label: info.label,
            grantable: actor_permissions.contains(&info.permission),
        })
        .collect();

    Ok(inertia::render("Roles/Index", props! { roles, permissions }))
}

pub async fn store(
    Authenticated(actor): Authenticated<User>,
    input: ValidRequest<NewRole>,
) -> laravel::Result<Redirect> {
    let permissions: Permissions = input.permissions.iter().copied().collect();

    db::transaction(async |_| {
        let (actor, actor_permissions) = super::authorize_write(actor.id, Permission::RolesManage).await?;
        if !RolePolicy::can_change(&actor_permissions, &Permissions::new(), &permissions) {
            laravel::abort!(403);
        }

        let role = create!(Role { name: &input.name }).await?;
        role.set_permissions(&permissions).await?;

        AuditLog::record(&actor, AuditAction::RolesCreate, Some(&role.name), input.request().ip()).await
    })
    .await?;

    Ok(Redirect::back().with("status", "The role is created."))
}

pub async fn update(
    Authenticated(actor): Authenticated<User>,
    role: Role,
    input: ValidRequest<EditRole>,
) -> laravel::Result<Redirect> {
    let permissions: Permissions = input.permissions.iter().copied().collect();

    db::transaction(async |_| {
        let (actor, actor_permissions) = super::authorize_write(actor.id, Permission::RolesManage).await?;
        let mut role = Role::find_or_fail(role.id).await?;
        if !RolePolicy::can_change(&actor_permissions, &role.permissions().await?, &permissions) {
            laravel::abort!(403);
        }

        role.update().name(&input.name).await?;
        role.set_permissions(&permissions).await?;

        AuditLog::record(&actor, AuditAction::RolesUpdate, Some(&role.name), input.request().ip()).await
    })
    .await?;

    Ok(Redirect::back().with("status", "The role is saved."))
}

pub async fn destroy(
    Authenticated(actor): Authenticated<User>,
    role: Role,
    request: Request,
) -> laravel::Result<Redirect> {
    db::transaction(async |_| {
        let (actor, actor_permissions) = super::authorize_write(actor.id, Permission::RolesManage).await?;
        let role = Role::find_or_fail(role.id).await?;
        if !RolePolicy::can_edit(&actor_permissions, &role.permissions().await?) {
            laravel::abort!(403);
        }

        let name = role.name.clone();
        role.delete().await?;

        AuditLog::record(&actor, AuditAction::RolesDelete, Some(&name), request.ip()).await
    })
    .await?;

    Ok(Redirect::back().with("status", "The role is deleted."))
}
