use std::collections::BTreeSet;

use laravel::auth::{Authenticatable, RememberToken};
use laravel::db::{self, col};
use laravel::hash::PasswordHash;
use laravel::model::{BelongsToMany, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use laravel::validation::{Field, RuleError, ValidationRule, invalid};
use serde::Serialize;

use crate::models::Role;
use crate::support::permissions::{Permission, Permissions};

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: u64,
    pub name: String,
    #[auth(username)]
    pub username: String,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    #[default]
    pub is_super_admin: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to_many]
    pub roles: BelongsToMany<Role>,
}

#[derive(Serialize)]
pub struct UserSummary {
    pub id: u64,
    pub name: String,
    pub username: String,
    pub is_super_admin: bool,
}

impl User {
    pub async fn permissions(&self) -> laravel::Result<Permissions> {
        if self.is_super_admin {
            return Ok(Permission::every());
        }

        let keys: Vec<String> = db::table("role_permissions")
            .join(
                "role_user",
                col("role_user.role_id").eq(col("role_permissions.role_id")),
            )
            .filter(col("role_user.user_id").eq(self.id))
            .select(["role_permissions.permission"])
            .get()
            .await?;

        Ok(keys.iter().filter_map(|key| Permission::from_key(key)).collect())
    }

    /// Rule A7. Call it inside the write transaction, after the write. SQLite runs one write
    /// transaction at a time, so a request that runs second sees the change of the first.
    pub async fn ensure_a_super_admin_remains() -> laravel::Result<()> {
        if !User::query().filter(User::is_super_admin.eq(true)).exists().await? {
            invalid!(is_super_admin => "The last super admin must stay a super admin.");
        }

        Ok(())
    }

    /// A login name is 3 to 32 characters of `a-z`, `0-9`, `.`, `_` and `-`.
    pub fn is_valid_username(username: &str) -> bool {
        (3..=32).contains(&username.len())
            && username
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"._-".contains(&byte))
    }

    pub fn summary(&self) -> UserSummary {
        UserSummary {
            id: self.id,
            name: self.name.clone(),
            username: self.username.clone(),
            is_super_admin: self.is_super_admin,
        }
    }
}

pub struct Username;

impl ValidationRule for Username {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        match field.value.and_then(|value| value.as_str()) {
            Some(username) if User::is_valid_username(username) => Ok(()),
            _ => Err(field.reject(
                "The :attribute must be 3 to 32 characters: letters a-z, numbers, dots, underscores or dashes.",
            )),
        }
    }
}

/// Rules A5, A6, A7 and A9 for managing admins.
pub struct AdminPolicy;

impl AdminPolicy {
    pub fn can_assign(actor: &Permissions, role: &Permissions) -> bool {
        role.is_subset(actor)
    }

    /// Keeping a role the actor cannot assign is allowed, so only added and removed roles count.
    pub async fn can_change_roles(
        actor: &Permissions,
        before: &BTreeSet<u64>,
        after: &BTreeSet<u64>,
    ) -> laravel::Result<bool> {
        let changed: Vec<u64> = before.symmetric_difference(after).copied().collect();
        let roles = Role::permissions_of(&changed).await?;

        Ok(roles.values().all(|role| Self::can_assign(actor, role)))
    }

    pub fn can_create(actor: &User, is_super_admin: bool) -> bool {
        actor.is_super_admin || !is_super_admin
    }

    pub fn can_update(actor: &User, admin: &User, is_super_admin: bool) -> bool {
        actor.is_super_admin || !(admin.is_super_admin || is_super_admin)
    }

    pub fn can_delete(actor: &User, admin: &User) -> bool {
        actor.id != admin.id && (actor.is_super_admin || !admin.is_super_admin)
    }

    /// Rule A9: changing the login of an admin, or deleting one, gives the actor what that admin can do.
    pub async fn can_take_over(actor: &Permissions, admin: &User) -> laravel::Result<bool> {
        Ok(admin.permissions().await?.is_subset(actor))
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            name: fake.name(),
            username: fake.unique().user_name().to_lowercase(),
            password: "password",
        })
    }

    pub fn super_admin(self) -> Self {
        self.state(|user, _| user.is_super_admin(true))
    }

    pub fn with_roles(self, roles: &[Role]) -> Self {
        let ids: Vec<u64> = roles.iter().map(|role| role.id).collect();

        self.after_creating(move |user| {
            let ids = ids.clone();
            async move {
                user.roles().attach(&ids).await?;

                Ok(())
            }
        })
    }
}
