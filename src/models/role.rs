use std::collections::BTreeMap;

use laravel::db::{self, col, values};
use laravel::model::{BelongsToMany, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::User;
use crate::support::permissions::{Permission, Permissions};

#[model]
pub struct Role {
    pub id: u64,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to_many]
    pub users: BelongsToMany<User>,
}

impl Role {
    pub async fn permissions(&self) -> laravel::Result<Permissions> {
        let mut map = Self::permissions_of(&[self.id]).await?;

        Ok(map.remove(&self.id).unwrap_or_default())
    }

    /// The permissions of each role, with an empty set for a role that has none.
    pub async fn permissions_of(ids: &[u64]) -> laravel::Result<BTreeMap<u64, Permissions>> {
        let rows: Vec<(u64, String)> = db::table("role_permissions")
            .filter(col("role_id").is_in(ids))
            .select(["role_id", "permission"])
            .get()
            .await?;

        let mut map: BTreeMap<u64, Permissions> = ids.iter().map(|id| (*id, Permissions::new())).collect();
        for (role_id, key) in rows {
            if let Some(permission) = Permission::from_key(&key) {
                map.entry(role_id).or_default().insert(permission);
            }
        }

        Ok(map)
    }

    pub async fn set_permissions(&self, permissions: &Permissions) -> laravel::Result<()> {
        db::table("role_permissions")
            .filter(col("role_id").eq(self.id))
            .delete()
            .await?;

        if !permissions.is_empty() {
            let rows: Vec<_> = permissions
                .iter()
                .map(|permission| values! { role_id: self.id, permission: permission.key() })
                .collect();
            db::table("role_permissions").insert(rows).await?;
        }

        Ok(())
    }
}

/// Rule A4: the actor must hold every permission a role has before and after a change.
pub struct RolePolicy;

impl RolePolicy {
    pub fn can_edit(actor: &Permissions, role: &Permissions) -> bool {
        role.is_subset(actor)
    }

    pub fn can_change(actor: &Permissions, before: &Permissions, after: &Permissions) -> bool {
        Self::can_edit(actor, before) && Self::can_edit(actor, after)
    }
}

#[factory(Role)]
pub struct RoleFactory;

impl RoleFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Role> {
        create!(Role {
            name: fake.unique().word(),
        })
    }

    pub fn with_permissions(self, permissions: &[Permission]) -> Self {
        let keys: Vec<&'static str> = permissions.iter().map(|permission| permission.key()).collect();

        self.after_creating(move |role| {
            let keys = keys.clone();
            async move {
                for key in keys {
                    db::table("role_permissions")
                        .insert(values! { role_id: role.id, permission: key })
                        .await?;
                }

                Ok(())
            }
        })
    }
}
