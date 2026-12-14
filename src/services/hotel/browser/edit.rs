use std::collections::BTreeMap;

use super::{Browser, Column, HotelError, MySql, QueryBuilder, Result, Table, unavailable};

pub struct Change<'a> {
    pub table: &'a str,
    pub column: &'a str,
    pub keys: &'a str,
    pub original: &'a str,
    pub value: &'a str,
    pub confirmation: &'a str,
}

pub struct PendingEdit {
    pub target: String,
    pub(super) tx: sqlx::Transaction<'static, MySql>,
}

impl PendingEdit {
    pub async fn commit(self) -> Result<()> {
        self.tx.commit().await?;
        Ok(())
    }
}

impl Column {
    fn validate_value(&self, table: &str, value: &str) -> Result<()> {
        if self.integer {
            let number = value
                .parse::<i128>()
                .ok()
                .filter(|n| n.to_string() == value)
                .ok_or_else(|| HotelError::Content("Enter a whole number without leading zeros.".into()))?;
            if number < 0
                && (matches!(
                    (table, self.name.as_str()),
                    ("users", "credits") | ("user_currencies", "amount")
                ) || matches!(
                    self.name.as_str(),
                    "price" | "cost_credits" | "cost_points" | "price_credits" | "price_points"
                ))
            {
                return Err(HotelError::Content("Prices and balances cannot be negative.".into()));
            }
            if table == "catalog_offer_products" && self.name == "amount" && !(1..=1000).contains(&number) {
                return Err(HotelError::Content("Enter a product quantity from 1 to 1000.".into()));
            }
        } else if matches!(self.data_type.as_str(), "decimal" | "float" | "double") {
            if !value.parse::<f64>().is_ok_and(f64::is_finite) {
                return Err(HotelError::Content("Enter a valid number.".into()));
            }
        } else if value.chars().count() as i64 > self.max_chars.unwrap_or(0) {
            return Err(HotelError::Content("The value is too long for this column.".into()));
        }
        Ok(())
    }
}

fn activity_guard(schema: &Table) -> Option<String> {
    let table = schema.name.as_str();
    let offline = |owner: &str| format!("EXISTS (SELECT 1 FROM users u WHERE u.id={owner} AND u.online=0)");
    let empty =
        |room: &str| format!("({room}=0 OR EXISTS (SELECT 1 FROM rooms r WHERE r.id={room} AND r.users_now=0))");
    let inactive = |source: &str| {
        format!(
            "({source}.user_id=0 OR {}) AND {}",
            offline(&format!("{source}.user_id")),
            empty(&format!("{source}.room_id"))
        )
    };
    let child = |source: &str, key: &str| {
        format!(
            "EXISTS (SELECT 1 FROM {source} parent WHERE parent.id=`{table}`.`{key}` AND {})",
            inactive("parent")
        )
    };
    Some(match table {
        "users" => "online=0".into(),
        "rooms" => "users_now=0".into(),
        "user_statistics" => offline("user_statistics.id"),
        "user_achievements" => offline("user_achievements.userid"),
        "user_presents" | "room_items_moodlight" | "room_music_players" | "wired_labels" | "wired_link_endpoints" => {
            child("items", "item_id")
        }
        "room_items_toner" => child("items", "id"),
        "room_music_playlist" => child("items", "player_id"),
        "bots_monsterplants" => child("bots", "pet_id"),
        "bots_petdata" => child("bots", "id"),
        "bots_speech" => child("bots", "bot_id"),
        "items" | "bots" => inactive(table),
        "groups" | "room_polls" | "room_promotions" | "room_wired_settings" => empty(&format!("`{table}`.room_id")),
        "room_poll_questions" => format!(
            "EXISTS (SELECT 1 FROM room_polls p WHERE p.id=room_poll_questions.poll_id AND {})",
            empty("p.room_id")
        ),
        "wired_link_networks" => offline("wired_link_networks.owner_id"),
        "camera_quota" | "snowwar_game_tokens" | "snowwar_scores" => offline(&format!("`{table}`.user_id")),
        _ if table.starts_with("user_") || table.starts_with("users_") => offline(&format!("`{table}`.user_id")),
        _ => return None,
    })
}

impl Browser {
    pub async fn prepare_edit(&self, change: Change<'_>) -> Result<PendingEdit> {
        let Change {
            table,
            column,
            keys,
            original,
            value,
            confirmation,
        } = change;
        super::rows::validate_edit(table, column, value)?;
        if confirmation != format!("{table}.{column}")
            || !plain_text(value)
            || value == original
            || original.ends_with('…')
            || original.chars().count() > 512
        {
            return Err(HotelError::Content(
                "Confirm one changed, nonempty plain text value of up to 512 characters.".into(),
            ));
        }
        let keys: BTreeMap<String, String> = serde_json::from_str(keys).map_err(|_| unavailable())?;
        let mut tx = self.connection()?.begin().await?;
        let schema = Table::load(&mut tx, table).await?;
        let field = schema.column(column)?;
        if !schema.full_key || !field.editable || keys.len() != schema.keys().count() {
            return Err(unavailable());
        }
        field.validate_value(table, value)?;
        let mut ids = Vec::new();
        for key in schema.keys() {
            let id = keys.get(&key.name).ok_or_else(unavailable)?;
            let number = id.parse::<u64>().map_err(|_| unavailable())?;
            if number.to_string() != *id {
                return Err(unavailable());
            }
            ids.push((&key.name, number));
        }
        let identify = |query: &mut QueryBuilder<MySql>| {
            for (name, id) in &ids {
                query.push(format!("`{name}`=")).push_bind(*id).push(" AND ");
            }
        };
        let matches_value = format!("BINARY CAST(`{}` AS CHAR CHARACTER SET utf8mb4)=BINARY ", field.name);
        let mut query = QueryBuilder::<MySql>::new(format!("UPDATE `{}` SET `{}`=", schema.name, field.name));
        query.push_bind(value).push(" WHERE ");
        identify(&mut query);
        if let Some(condition) = activity_guard(&schema) {
            query.push(condition).push(" AND ");
        }
        query.push(&matches_value).push_bind(original).push(" LIMIT 1");
        if query.build().persistent(false).execute(&mut *tx).await?.rows_affected() != 1 {
            return Err(HotelError::Conflict);
        }

        let mut verify = QueryBuilder::<MySql>::new(format!("SELECT COUNT(*) FROM `{}` WHERE ", schema.name));
        identify(&mut verify);
        verify.push(&matches_value).push_bind(value);
        let matches = verify
            .build_query_scalar::<i64>()
            .persistent(false)
            .fetch_one(&mut *tx)
            .await?;
        if matches != 1 {
            return Err(HotelError::Content(
                "The database changed the value. Nothing was saved. Use the exact format shown for this column.".into(),
            ));
        }
        let row = ids
            .iter()
            .map(|(key, id)| format!("{key}={id}"))
            .collect::<Vec<_>>()
            .join(", ");
        let mut target = format!("{}.{} ({row})", schema.name, field.name);
        if field.integer {
            target.push_str(&format!(" {original} -> {value}"));
        }
        Ok(PendingEdit { target, tx })
    }
}

pub(super) fn plain_text(value: &str) -> bool {
    !value.is_empty()
        && value.trim() == value
        && value.chars().count() <= 512
        && !value.contains(['<', '>'])
        && !value.chars().any(|c| {
            c.is_control()
                || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
        })
}
