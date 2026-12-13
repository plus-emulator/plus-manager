use serde::Serialize;

use super::{Hotel, HotelError, Result};

#[derive(Serialize)]
pub struct Setting {
    pub key: &'static str,
    label: &'static str,
    pub max: u32,
    value: String,
}

const SETTINGS: &[(&str, &str, u32)] = &[
    ("catalog.enabled", "Open the catalogue", 1),
    ("catalog.group.purchase.cost", "Group price in credits", 100000),
    ("camera.enabled", "Enable the camera", 1),
    ("camera.price.credits", "Photo price in credits", 100000),
    ("room.item.gifts.enabled", "Allow gifts", 1),
    ("global_home_room", "Home room ID (0 disables it)", i32::MAX as u32),
    ("room.item.placement_limit", "Furniture per room", 30000),
    ("room.pets.placement_limit", "Pets per room", 100),
    ("club.limit.friends.normal", "Friends per player", 5000),
    ("club.limit.friends.member", "Friends per club member", 5000),
    ("club.limit.rooms.normal", "Rooms per player", 1000),
    ("club.limit.rooms.member", "Rooms per club member", 1000),
    ("user.currency_scheduler.credit_reward", "Credits per payout", 100000),
    ("user.currency_scheduler.ducket_reward", "Duckets per payout", 100000),
    ("user.login.message.enabled", "Show the login message", 1),
];

pub fn limit(key: &str) -> Option<u32> {
    SETTINGS
        .iter()
        .find(|setting| setting.0 == key)
        .map(|setting| setting.2)
}

impl Hotel {
    pub async fn settings(&self) -> Result<Vec<Setting>> {
        let rows: Vec<(String, String)> =
            sqlx::query_as("SELECT `key`,value FROM server_settings WHERE LENGTH(value)<=10")
                .fetch_all(self.pool()?)
                .await?;
        Ok(SETTINGS
            .iter()
            .filter_map(|&(key, label, max)| {
                let (_, value) = rows.iter().find(|row| row.0 == key)?;
                Some(Setting {
                    key,
                    label,
                    max,
                    value: value.clone(),
                })
            })
            .collect())
    }

    pub async fn save_setting(&self, key: &str, value: u32, previous: &str) -> Result<()> {
        if !limit(key).is_some_and(|max| value <= max) {
            return Err(HotelError::Conflict);
        }
        let result = sqlx::query("UPDATE server_settings SET value=? WHERE `key`=? AND value=?")
            .bind(value.to_string())
            .bind(key)
            .bind(previous)
            .execute(self.pool()?)
            .await?;
        if result.rows_affected() != 1 {
            return Err(HotelError::Conflict);
        }
        Ok(())
    }
}
