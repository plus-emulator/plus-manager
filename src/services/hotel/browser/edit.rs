use std::collections::BTreeMap;

use serde::Deserialize;

use super::{Browser, Column, HotelError, MySql, QueryBuilder, Result, Table, unavailable};

pub struct Change<'a> {
    pub table: &'a str,
    pub column: &'a str,
    pub keys: &'a str,
    pub original: &'a str,
    pub value: &'a str,
    pub confirmation: &'a str,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FieldChange {
    column: String,
    original: String,
    value: String,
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
        if change.confirmation != format!("{}.{}", change.table, change.column) {
            return Err(unavailable());
        }
        let field = FieldChange {
            column: change.column.to_owned(),
            original: change.original.to_owned(),
            value: change.value.to_owned(),
        };
        self.prepare_changes(change.table, change.keys, &[field]).await
    }

    pub async fn prepare_row_edit(
        &self,
        table: &str,
        keys: &str,
        changes: &str,
        confirmation: &str,
    ) -> Result<PendingEdit> {
        if table != confirmation {
            return Err(HotelError::Content("Confirm the table you want to edit.".into()));
        }
        let changes: Vec<FieldChange> = serde_json::from_str(changes).map_err(|_| unavailable())?;
        self.prepare_changes(table, keys, &changes).await
    }

    async fn prepare_changes(&self, table: &str, keys: &str, changes: &[FieldChange]) -> Result<PendingEdit> {
        if !(1..=64).contains(&changes.len()) {
            return Err(HotelError::Content("Change between 1 and 64 fields in one row.".into()));
        }
        let keys: BTreeMap<String, String> = serde_json::from_str(keys).map_err(|_| unavailable())?;
        let mut tx = self.connection()?.begin().await?;
        let schema = Table::load(&mut tx, table).await?;
        if !schema.full_key || keys.len() != schema.keys().count() {
            return Err(unavailable());
        }
        let mut fields = Vec::with_capacity(changes.len());
        for (index, change) in changes.iter().enumerate() {
            let field = schema.column(&change.column)?;
            if !field.editable || changes[..index].iter().any(|other| other.column == change.column) {
                return Err(unavailable());
            }
            if !plain_text(&change.value)
                || change.value == change.original
                || change.original.ends_with('…')
                || change.original.chars().count() > 512
            {
                return Err(HotelError::Content(format!(
                    "Enter a different, nonempty plain text value of up to 512 characters for {}.",
                    field.name
                )));
            }
            super::rows::validate_edit(table, &field.name, &change.value)?;
            field.validate_value(table, &change.value)?;
            fields.push((field, change));
        }
        let mut ids = Vec::new();
        for key in schema.keys() {
            let id = keys.get(&key.name).ok_or_else(unavailable)?;
            let number = id.parse::<u64>().map_err(|_| unavailable())?;
            if number.to_string() != *id {
                return Err(unavailable());
            }
            ids.push((&key.name, number));
        }
        let identify = |query: &mut QueryBuilder<MySql>, original: bool| {
            for (name, id) in &ids {
                query.push(format!("`{name}`=")).push_bind(*id).push(" AND ");
            }
            for (index, (field, change)) in fields.iter().enumerate() {
                if index > 0 {
                    query.push(" AND ");
                }
                let expected = if original { &change.original } else { &change.value };
                query
                    .push(format!(
                        "BINARY CAST(`{}` AS CHAR CHARACTER SET utf8mb4)=BINARY ",
                        field.name
                    ))
                    .push_bind(expected);
            }
        };
        let mut query = QueryBuilder::<MySql>::new(format!("UPDATE `{}` SET ", schema.name));
        for (index, (field, change)) in fields.iter().enumerate() {
            if index > 0 {
                query.push(", ");
            }
            query.push(format!("`{}`=", field.name)).push_bind(&change.value);
        }
        query.push(" WHERE ");
        if let Some(condition) = activity_guard(&schema) {
            query.push(condition).push(" AND ");
        }
        identify(&mut query, true);
        query.push(" LIMIT 1");
        if query.build().persistent(false).execute(&mut *tx).await?.rows_affected() != 1 {
            return Err(HotelError::Conflict);
        }

        let mut verify = QueryBuilder::<MySql>::new(format!("SELECT COUNT(*) FROM `{}` WHERE ", schema.name));
        identify(&mut verify, false);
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
        let target = fields
            .iter()
            .map(|(field, change)| {
                let mut label = format!("{}.{} ({row})", schema.name, field.name);
                if field.integer {
                    label.push_str(&format!(" {} -> {}", change.original, change.value));
                }
                label
            })
            .collect::<Vec<_>>()
            .join(", ");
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
