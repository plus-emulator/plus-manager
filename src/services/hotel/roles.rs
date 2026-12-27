use std::collections::{BTreeMap, BTreeSet, HashSet};

use serde::Serialize;
use sqlx::{FromRow, MySqlConnection};

use super::{Hotel, HotelError, Result};

pub struct LimitKey {
    pub key: &'static str,
    pub label: &'static str,
    pub fallback: i32,
}

pub const LIMIT_KEYS: [LimitKey; 10] = [
    LimitKey {
        key: "limit.daily_respects",
        label: "Respects a player can give each day",
        fallback: 10,
    },
    LimitKey {
        key: "limit.daily_pet_respects",
        label: "Pet respects a player can give each day",
        fallback: 10,
    },
    LimitKey {
        key: "limit.name_change_frequency",
        label: "Name changes each week",
        fallback: 0,
    },
    LimitKey {
        key: "limit.currency_credits",
        label: "Extra credits at each payout",
        fallback: 0,
    },
    LimitKey {
        key: "limit.currency_duckets",
        label: "Extra duckets at each payout",
        fallback: 0,
    },
    LimitKey {
        key: "limit.flood_tolerance",
        label: "Flood tolerance",
        fallback: 1,
    },
    LimitKey {
        key: "limit.staff_effect",
        label: "Highest staff effect ID",
        fallback: 0,
    },
    LimitKey {
        key: "limit.rooms",
        label: "Rooms a player can own",
        fallback: 50,
    },
    LimitKey {
        key: "limit.friends",
        label: "Friends a player can have",
        fallback: 300,
    },
    LimitKey {
        key: "limit.visitors",
        label: "Visitors in a room of the player",
        fallback: 50,
    },
];

#[derive(Serialize)]
pub struct HotelRoles {
    roles: Vec<HotelRole>,
    keys: Vec<PermissionKey>,
    limit_keys: Vec<LimitChoice>,
}

#[derive(Serialize, FromRow)]
struct HotelRole {
    id: i32,
    slug: String,
    name: String,
    description: String,
    weight: i32,
    security_level: u8,
    badge_code: String,
    is_staff: bool,
    is_hidden: bool,
    #[sqlx(skip)]
    members: i64,
    #[sqlx(skip)]
    permissions: Vec<String>,
    #[sqlx(skip)]
    limits: BTreeMap<String, i32>,
}

#[derive(Serialize, FromRow)]
struct PermissionKey {
    key: String,
    category: String,
    description: String,
}

#[derive(Serialize)]
struct LimitChoice {
    key: &'static str,
    label: &'static str,
    fallback: i32,
}

pub struct RoleDetails<'a> {
    pub name: &'a str,
    pub description: &'a str,
    pub weight: i32,
    pub security_level: u8,
    pub badge_code: &'a str,
    pub is_staff: bool,
    pub is_hidden: bool,
}

pub struct AccessChange<'a> {
    pub original: &'a [String],
    pub permissions: &'a [String],
    pub limits: &'a [(String, i32)],
    pub wildcards_allowed: bool,
}

fn is_wildcard(key: &str) -> bool {
    key == "*" || (key.ends_with(".*") && key.matches('*').count() == 1)
}

fn role_keys(slug: &str) -> [String; 2] {
    [format!("catalog.pages.{slug}"), format!("navigator.searches.{slug}")]
}

impl Hotel {
    pub async fn hotel_roles(&self) -> Result<HotelRoles> {
        let pool = self.pool()?;
        let mut roles = sqlx::query_as::<_, HotelRole>(
            "SELECT id, slug, name, description, weight, security_level, badge_code, is_staff, is_hidden
             FROM roles ORDER BY weight, id",
        )
        .fetch_all(pool)
        .await?;
        let members: BTreeMap<i32, i64> =
            sqlx::query_as("SELECT role_id, COUNT(role_id) FROM user_roles GROUP BY role_id")
                .fetch_all(pool)
                .await?
                .into_iter()
                .collect();
        let grants: Vec<(i32, String)> =
            sqlx::query_as("SELECT role_id, permission_key FROM role_permissions ORDER BY permission_key")
                .fetch_all(pool)
                .await?;
        let limits: Vec<(i32, String, i32)> =
            sqlx::query_as("SELECT role_id, limit_key, value FROM role_limits ORDER BY limit_key")
                .fetch_all(pool)
                .await?;
        for role in &mut roles {
            role.members = members.get(&role.id).copied().unwrap_or_default();
            role.permissions = grants
                .iter()
                .filter(|(id, _)| *id == role.id)
                .map(|(_, key)| key.clone())
                .collect();
            role.limits = limits
                .iter()
                .filter(|(id, _, _)| *id == role.id)
                .map(|(_, key, value)| (key.clone(), *value))
                .collect();
        }
        let keys = sqlx::query_as::<_, PermissionKey>(
            "SELECT `key`, category, description FROM acl_permissions WHERE is_orphan=0 ORDER BY category, `key`",
        )
        .fetch_all(pool)
        .await?;
        let limit_keys = LIMIT_KEYS
            .iter()
            .map(|limit| LimitChoice {
                key: limit.key,
                label: limit.label,
                fallback: limit.fallback,
            })
            .collect();
        Ok(HotelRoles {
            roles,
            keys,
            limit_keys,
        })
    }

    pub async fn create_hotel_role(&self, slug: &str, details: &RoleDetails<'_>) -> Result<String> {
        let created = sqlx::query(
            "INSERT INTO roles (slug, name, description, weight, security_level, badge_code, is_staff, is_hidden)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(slug)
        .bind(details.name)
        .bind(details.description)
        .bind(details.weight)
        .bind(details.security_level)
        .bind(details.badge_code)
        .bind(details.is_staff)
        .bind(details.is_hidden)
        .execute(self.pool()?)
        .await;
        match created {
            Err(sqlx::Error::Database(error)) if error.is_unique_violation() => Err(HotelError::Content(format!(
                "A role with the slug {slug} exists already. Choose another slug."
            ))),
            Err(error) => Err(error.into()),
            Ok(_) => Ok(format!("{slug}: {}", summary(details))),
        }
    }

    pub async fn edit_hotel_role(&self, id: i32, details: &RoleDetails<'_>) -> Result<String> {
        let mut tx = self.pool()?.begin().await?;
        let slug = locked_slug(&mut tx, id).await?;
        sqlx::query(
            "UPDATE roles SET name=?, description=?, weight=?, security_level=?, badge_code=?, is_staff=?, is_hidden=?
             WHERE id=?",
        )
        .bind(details.name)
        .bind(details.description)
        .bind(details.weight)
        .bind(details.security_level)
        .bind(details.badge_code)
        .bind(details.is_staff)
        .bind(details.is_hidden)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(format!("{slug}: {}", summary(details)))
    }

    pub async fn delete_hotel_role(&self, id: i32) -> Result<String> {
        let mut tx = self.pool()?.begin().await?;
        let slug = locked_slug(&mut tx, id).await?;
        if slug == "default" {
            return Err(HotelError::Content(
                "The default role cannot be deleted. Every player holds it.".into(),
            ));
        }
        let [catalogue, navigator] = role_keys(&slug);
        let users: i64 = sqlx::query_scalar(
            "SELECT (SELECT COUNT(*) FROM catalog_pages WHERE required_permission IN (?, ?))
                  + (SELECT COUNT(*) FROM navigator_categories WHERE required_permission IN (?, ?))
                  + (SELECT COUNT(*) FROM room_models WHERE required_permission IN (?, ?))",
        )
        .bind(&catalogue)
        .bind(&navigator)
        .bind(&catalogue)
        .bind(&navigator)
        .bind(&catalogue)
        .bind(&navigator)
        .fetch_one(&mut *tx)
        .await?;
        if users > 0 {
            return Err(HotelError::Content(format!(
                "Catalogue pages, navigator categories or room models need the {slug} role. Choose another role for them first."
            )));
        }
        sqlx::query("DELETE FROM roles WHERE id=?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(slug)
    }

    pub async fn change_hotel_role_access(&self, id: i32, change: &AccessChange<'_>) -> Result<String> {
        let mut tx = self.pool()?.begin().await?;
        let slug = locked_slug(&mut tx, id).await?;
        let current: BTreeSet<String> =
            sqlx::query_scalar("SELECT permission_key FROM role_permissions WHERE role_id=? FOR UPDATE")
                .bind(id)
                .fetch_all(&mut *tx)
                .await?
                .into_iter()
                .collect();
        let original: BTreeSet<String> = change.original.iter().cloned().collect();
        if original != current {
            return Err(HotelError::Content(
                "Someone changed this role in the meantime. Refresh the page and try again.".into(),
            ));
        }
        let wanted: BTreeSet<String> = change.permissions.iter().cloned().collect();
        let known: HashSet<String> = sqlx::query_scalar("SELECT `key` FROM acl_permissions WHERE is_orphan=0")
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .collect();
        let added: Vec<&String> = wanted.difference(&current).collect();
        let removed: Vec<&String> = current.difference(&wanted).collect();
        if !change.wildcards_allowed
            && let Some(key) = added.iter().chain(&removed).find(|key| is_wildcard(key))
        {
            return Err(HotelError::Content(format!(
                "Only a super admin can add or remove {key}. A pattern with * gives every matching key, also future ones."
            )));
        }
        if let Some(key) = added.iter().find(|key| !is_wildcard(key) && !known.contains(**key)) {
            return Err(HotelError::Content(format!(
                "{key} is not a permission of the emulator. Start the emulator or reload ranks, then refresh the page."
            )));
        }
        let limits = self::limits(&mut tx, id).await?;
        for (key, _) in change.limits {
            let allowed =
                LIMIT_KEYS.iter().any(|limit| limit.key == key) || known.contains(key) || limits.contains_key(key);
            if !allowed {
                return Err(HotelError::Content(format!(
                    "{key} is not a number the emulator reads."
                )));
            }
        }
        for key in &removed {
            sqlx::query("DELETE FROM role_permissions WHERE role_id=? AND permission_key=?")
                .bind(id)
                .bind(key)
                .execute(&mut *tx)
                .await?;
        }
        for key in &added {
            sqlx::query("INSERT INTO role_permissions (role_id, permission_key) VALUES (?, ?)")
                .bind(id)
                .bind(key)
                .execute(&mut *tx)
                .await?;
        }
        let wanted_limits: BTreeMap<&str, i32> = change
            .limits
            .iter()
            .map(|(key, value)| (key.as_str(), *value))
            .collect();
        let mut changes: Vec<String> = added.iter().map(|key| format!("+{key}")).collect();
        changes.extend(removed.iter().map(|key| format!("-{key}")));
        for (key, value) in &limits {
            if !wanted_limits.contains_key(key.as_str()) {
                sqlx::query("DELETE FROM role_limits WHERE role_id=? AND limit_key=?")
                    .bind(id)
                    .bind(key)
                    .execute(&mut *tx)
                    .await?;
                changes.push(format!("{key} unset (was {value})"));
            }
        }
        for (key, value) in wanted_limits {
            if limits.get(key) == Some(&value) {
                continue;
            }
            let save = if limits.contains_key(key) {
                "UPDATE role_limits SET value=? WHERE role_id=? AND limit_key=?"
            } else {
                "INSERT INTO role_limits (value, role_id, limit_key) VALUES (?, ?, ?)"
            };
            sqlx::query(save)
                .bind(value)
                .bind(id)
                .bind(key)
                .execute(&mut *tx)
                .await?;
            changes.push(format!("{key}={value}"));
        }
        tx.commit().await?;
        if changes.is_empty() {
            return Ok(format!("{slug}: no changes"));
        }
        Ok(format!("{slug}: {}", changes.join(", ")))
    }
}

async fn locked_slug(tx: &mut MySqlConnection, id: i32) -> Result<String> {
    sqlx::query_scalar("SELECT slug FROM roles WHERE id=? FOR UPDATE")
        .bind(id)
        .fetch_optional(tx)
        .await?
        .ok_or(HotelError::Conflict)
}

async fn limits(tx: &mut MySqlConnection, id: i32) -> Result<BTreeMap<String, i32>> {
    Ok(
        sqlx::query_as("SELECT limit_key, value FROM role_limits WHERE role_id=? FOR UPDATE")
            .bind(id)
            .fetch_all(tx)
            .await?
            .into_iter()
            .collect(),
    )
}

fn summary(details: &RoleDetails) -> String {
    format!(
        "name {}, weight {}, security level {}, badge {}, staff {}, hidden {}",
        details.name,
        details.weight,
        details.security_level,
        if details.badge_code.is_empty() {
            "none"
        } else {
            details.badge_code
        },
        if details.is_staff { "yes" } else { "no" },
        if details.is_hidden { "yes" } else { "no" },
    )
}
