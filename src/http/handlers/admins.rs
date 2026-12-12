use std::collections::BTreeSet;

use laravel::db;
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde::Serialize;

use crate::models::{AdminPolicy, AuditAction, AuditLog, Role, User, Username};
use crate::support::permissions::Permission;

#[laravel::input]
#[validate(authenticated)]
pub struct NewAdmin {
    #[validate(required, max_length(255))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, Username, unique(User::username))]
    username: String,
    #[validate(required, password(min = 12), confirmed)]
    password: Password,
    #[serde(default)]
    is_super_admin: bool,
    #[serde(default)]
    #[validate(bail, max_items(100), each(exists(Role::id)))]
    roles: Vec<u64>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct EditAdmin {
    #[validate(required, max_length(255))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, Username, unique(User::username, ignore = route("user")))]
    username: String,
    #[validate(password(min = 12), confirmed)]
    password: Option<Password>,
    #[serde(default)]
    is_super_admin: bool,
    #[serde(default)]
    #[validate(bail, max_items(100), each(exists(Role::id)))]
    roles: Vec<u64>,
}

#[derive(Serialize)]
struct Admin {
    id: u64,
    name: String,
    username: String,
    is_super_admin: bool,
    editable: bool,
    login_editable: bool,
    super_admin_editable: bool,
    deletable: bool,
    roles: Vec<RoleName>,
}

#[derive(Serialize)]
struct RoleName {
    id: u64,
    name: String,
}

#[derive(Serialize)]
struct RoleOption {
    id: u64,
    name: String,
    assignable: bool,
}

pub async fn index(Authenticated(actor): Authenticated<User>) -> laravel::Result<Page> {
    let permissions = actor.permissions().await?;
    let manage = permissions.contains(&Permission::AdminsManage);
    let users = User::query().with(User::roles).order_by(User::username).get().await?;
    let super_admins = users.iter().filter(|user| user.is_super_admin).count();
    let roles = Role::query().order_by(Role::name).get().await?;
    let ids: Vec<u64> = roles.iter().map(|role| role.id).collect();
    let role_permissions = Role::permissions_of(&ids).await?;

    let admins: Vec<Admin> = users
        .into_iter()
        .map(|user| {
            let editable = manage && AdminPolicy::can_update(&actor, &user, user.is_super_admin);
            let login_editable = editable
                && user.roles.iter().all(|role| {
                    role_permissions
                        .get(&role.id)
                        .is_some_and(|role| AdminPolicy::can_take_over(&permissions, role))
                });

            Admin {
                editable,
                login_editable,
                super_admin_editable: editable && actor.is_super_admin && (!user.is_super_admin || super_admins > 1),
                deletable: login_editable && AdminPolicy::can_delete(&actor, &user),
                id: user.id,
                name: user.name,
                username: user.username,
                is_super_admin: user.is_super_admin,
                roles: user
                    .roles
                    .iter()
                    .map(|role| RoleName {
                        id: role.id,
                        name: role.name.clone(),
                    })
                    .collect(),
            }
        })
        .collect();

    let roles: Vec<RoleOption> = roles
        .into_iter()
        .map(|role| RoleOption {
            assignable: AdminPolicy::can_assign(&permissions, &role_permissions[&role.id]),
            id: role.id,
            name: role.name,
        })
        .collect();

    Ok(inertia::render("Admins/Index", props! { admins, roles }))
}

pub async fn store(
    Authenticated(actor): Authenticated<User>,
    input: ValidRequest<NewAdmin>,
) -> laravel::Result<Redirect> {
    let roles: BTreeSet<u64> = input.roles.iter().copied().collect();

    db::transaction(async |_| {
        let (actor, actor_permissions) = super::authorize_write(actor.id, Permission::AdminsManage).await?;
        if !AdminPolicy::can_create(&actor, input.is_super_admin)
            || !AdminPolicy::can_change_roles(&actor_permissions, &BTreeSet::new(), &roles).await?
        {
            laravel::abort!(403);
        }

        let admin = create!(User {
            name: &input.name,
            username: &input.username,
            password: &input.password,
            is_super_admin: input.is_super_admin,
        })
        .await?;
        admin.roles().attach(roles.iter().copied().collect::<Vec<_>>()).await?;

        AuditLog::record(
            &actor,
            AuditAction::AdminsCreate,
            Some(&admin.username),
            input.request().ip(),
        )
        .await
    })
    .await?;

    Ok(Redirect::back().with("status", "The admin is created."))
}

pub async fn update(
    Authenticated(actor): Authenticated<User>,
    admin: User,
    input: ValidRequest<EditAdmin>,
) -> laravel::Result<Redirect> {
    db::transaction(async |_| {
        let (actor, actor_permissions) = super::authorize_write(actor.id, Permission::AdminsManage).await?;
        let mut admin = User::find_or_fail(admin.id).await?;
        let before: BTreeSet<u64> = admin.roles().get().await?.iter().map(|role| role.id).collect();
        let after: BTreeSet<u64> = input.roles.iter().copied().collect();

        let is_self = actor.id == admin.id;
        let changes_login = input.username != admin.username || input.password.is_some();

        if !AdminPolicy::can_update(&actor, &admin, input.is_super_admin)
            || (is_self && input.password.is_some())
            || !AdminPolicy::can_change_roles(&actor_permissions, &before, &after).await?
            || (changes_login
                && !is_self
                && !AdminPolicy::can_take_over(&actor_permissions, &admin.permissions().await?))
        {
            laravel::abort!(403);
        }

        let was_super_admin = admin.is_super_admin;

        let mut update = admin
            .update()
            .name(&input.name)
            .username(&input.username)
            .is_super_admin(input.is_super_admin);
        if let Some(password) = &input.password {
            update = update.password(password);
        }
        update.await?;
        admin.roles().sync(after.iter().copied().collect::<Vec<_>>()).await?;

        if was_super_admin {
            User::ensure_a_super_admin_remains().await?;
        }

        AuditLog::record(
            &actor,
            AuditAction::AdminsUpdate,
            Some(&admin.username),
            input.request().ip(),
        )
        .await
    })
    .await?;

    Ok(Redirect::back().with("status", "The admin is saved."))
}

pub async fn destroy(
    Authenticated(actor): Authenticated<User>,
    admin: User,
    request: Request,
) -> laravel::Result<Redirect> {
    db::transaction(async |_| {
        let (actor, actor_permissions) = super::authorize_write(actor.id, Permission::AdminsManage).await?;
        let admin = User::find_or_fail(admin.id).await?;
        if !AdminPolicy::can_delete(&actor, &admin)
            || !AdminPolicy::can_take_over(&actor_permissions, &admin.permissions().await?)
        {
            laravel::abort!(403);
        }

        let username = admin.username.clone();
        let was_super_admin = admin.is_super_admin;
        admin.delete().await?;

        if was_super_admin {
            User::ensure_a_super_admin_remains().await?;
        }

        AuditLog::record(&actor, AuditAction::AdminsDelete, Some(&username), request.ip()).await
    })
    .await?;

    Ok(Redirect::back().with("status", "The admin is deleted."))
}
