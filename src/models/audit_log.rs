use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

#[model]
pub struct AuditLog {
    pub id: u64,
    pub user_id: Option<u64>,
    pub username: String,
    pub action: String,
    pub target: Option<String>,
    pub ip: Option<String>,
    pub created_at: Timestamp,
}

#[factory(AuditLog)]
pub struct AuditLogFactory;

impl AuditLogFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<AuditLog> {
        create!(AuditLog {
            user_id: None::<u64>,
            username: fake.user_name().to_lowercase(),
            action: "auth.login",
            target: None::<String>,
            ip: Some("127.0.0.1"),
        })
    }
}
