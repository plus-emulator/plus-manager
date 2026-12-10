use laravel::db::{self, values};
use laravel::model::{BelongsToMany, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::User;
use crate::support::permissions::Permission;

#[model]
pub struct Role {
    pub id: u64,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to_many]
    pub users: BelongsToMany<User>,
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
