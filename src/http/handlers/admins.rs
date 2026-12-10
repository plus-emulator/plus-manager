use std::collections::BTreeSet;

use laravel::db;
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde::Serialize;

use crate::models::{AdminPolicy, AuditAction, AuditLog, Role, User, Username};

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

    let admins: Vec<Admin> = User::query()
        .with(User::roles)
        .order_by(User::username)
        .get()
        .await?
        .into_iter()
        .map(|user| Admin {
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
        })
        .collect();

    let roles = Role::query().order_by(Role::name).get().await?;
    let ids: Vec<u64> = roles.iter().map(|role| role.id).collect();
    let role_permissions = Role::permissions_of(&ids).await?;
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

    if !AdminPolicy::can_create(&actor, input.is_super_admin)
        || !AdminPolicy::can_change_roles(&actor.permissions().await?, &BTreeSet::new(), &roles).await?
    {
        laravel::abort!(403);
    }

    db::transaction(async |_| {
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
    mut admin: User,
    input: ValidRequest<EditAdmin>,
) -> laravel::Result<Redirect> {
    let before: BTreeSet<u64> = admin.roles().get().await?.iter().map(|role| role.id).collect();
    let after: BTreeSet<u64> = input.roles.iter().copied().collect();

    let permissions = actor.permissions().await?;
    let changes_login = input.username != admin.username || input.password.is_some();

    if !AdminPolicy::can_update(&actor, &admin, input.is_super_admin)
        || !AdminPolicy::can_change_roles(&permissions, &before, &after).await?
        || (changes_login && !AdminPolicy::can_take_over(&permissions, &admin).await?)
    {
        laravel::abort!(403);
    }

    let was_super_admin = admin.is_super_admin;

    db::transaction(async |_| {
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
    if !AdminPolicy::can_delete(&actor, &admin)
        || !AdminPolicy::can_take_over(&actor.permissions().await?, &admin).await?
    {
        laravel::abort!(403);
    }

    db::transaction(async |_| {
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
