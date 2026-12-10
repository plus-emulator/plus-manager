use std::collections::BTreeSet;

use laravel::auth::{Authenticatable, RememberToken};
use laravel::hash::PasswordHash;
use laravel::model::{BelongsToMany, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::Role;
use crate::support::permissions::Permission;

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

impl User {
    pub async fn permissions(&self) -> laravel::Result<BTreeSet<Permission>> {
        Ok(BTreeSet::new())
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
