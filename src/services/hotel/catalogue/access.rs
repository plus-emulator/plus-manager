use super::{Hotel, HotelError, MySqlConnection, PageDetails, Result};
use serde::Serialize;

#[derive(Serialize)]
pub struct CatalogueRole {
    key: String,
    name: String,
    granted_to: Vec<String>,
}

impl Hotel {
    pub async fn catalogue_roles(&self) -> Result<Vec<CatalogueRole>> {
        let grants = sqlx::query_as::<_, (String, String, String)>(
            "SELECT own.permission_key, r.name, grantee.name
             FROM roles r
             JOIN role_permissions own ON own.role_id=r.id AND own.permission_key=CONCAT('catalog.pages.',r.slug)
             JOIN role_permissions granted ON granted.permission_key=own.permission_key
             JOIN roles grantee ON grantee.id=granted.role_id
             ORDER BY r.weight,r.id,grantee.weight,grantee.id",
        )
        .fetch_all(self.pool()?)
        .await?;
        let mut roles: Vec<CatalogueRole> = Vec::new();
        for (key, name, grantee) in grants {
            if let Some(role) = roles.last_mut().filter(|role| role.key == key) {
                role.granted_to.push(grantee);
            } else {
                roles.push(CatalogueRole {
                    key,
                    name,
                    granted_to: vec![grantee],
                });
            }
        }
        Ok(roles)
    }
}

impl PageDetails {
    pub(super) async fn permission(
        &self,
        conn: &mut MySqlConnection,
        fallback: Option<String>,
    ) -> Result<Option<String>> {
        let key = match self.minimum_role.as_deref() {
            None => return Ok(fallback),
            Some("everyone") => return Ok(None),
            Some(key) => key,
        };
        let granted = sqlx::query_scalar::<_, String>(
            "SELECT own.permission_key FROM roles r JOIN role_permissions own ON own.role_id=r.id
             WHERE own.permission_key=? AND own.permission_key=CONCAT('catalog.pages.',r.slug) LOCK IN SHARE MODE",
        )
        .bind(key)
        .fetch_optional(conn)
        .await?;
        if granted.as_deref() != Some(key) {
            return Err(HotelError::Content(
                "Choose a role that has a catalogue page permission.".into(),
            ));
        }
        Ok(granted)
    }
}
