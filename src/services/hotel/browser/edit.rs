use std::collections::BTreeMap;

use serde::Deserialize;

use super::schema::VALUE_CHARS;
use super::{Browser, HotelError, MySql, QueryBuilder, Result, Table, product, unavailable};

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
    #[serde(deserialize_with = "Option::deserialize")]
    original: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    value: Option<String>,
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

pub(super) fn rejected(error: sqlx::Error) -> HotelError {
    match error.as_database_error() {
        Some(database) => HotelError::Content(format!(
            "MariaDB did not accept the change: {}. Nothing was saved.",
            database.message().trim_end_matches('.')
        )),
        None => error.into(),
    }
}

pub(super) fn online_player() -> HotelError {
    HotelError::Content("This player is online. Wait for them to log out, then refresh the row.".into())
}

fn offline(owner: &str) -> String {
    format!("EXISTS (SELECT 1 FROM users u WHERE u.id={owner} AND u.online=0)")
}

fn empty(room: &str) -> String {
    format!("({room}=0 OR EXISTS (SELECT 1 FROM rooms r WHERE r.id={room} AND r.users_now=0))")
}

fn inactive(source: &str) -> String {
    format!(
        "({source}.user_id=0 OR {}) AND {}",
        offline(&format!("{source}.user_id")),
        empty(&format!("{source}.room_id"))
    )
}

#[derive(Clone, Copy)]
enum Parent {
    OnlinePlayer,
    OccupiedRoom,
    Player,
    Item,
    Bot,
    Poll,
}

impl Parent {
    fn guard(self) -> (String, String) {
        let row = |source: &str| {
            (
                format!("EXISTS (SELECT 1 FROM {source} parent WHERE parent.id="),
                format!(" AND {})", inactive("parent")),
            )
        };
        match self {
            Self::OnlinePlayer => (
                "NOT EXISTS (SELECT 1 FROM users u WHERE u.id=".into(),
                " AND NOT (u.online <=> 0))".into(),
            ),
            Self::OccupiedRoom => (
                "NOT EXISTS (SELECT 1 FROM rooms r WHERE r.id=".into(),
                " AND NOT (r.users_now <=> 0))".into(),
            ),
            Self::Player => (
                "EXISTS (SELECT 1 FROM users u WHERE u.id=".into(),
                " AND u.online=0)".into(),
            ),
            Self::Item => row("items"),
            Self::Bot => row("bots"),
            Self::Poll => (
                "EXISTS (SELECT 1 FROM room_polls p WHERE p.id=".into(),
                format!(" AND {})", empty("p.room_id")),
            ),
        }
    }
}

fn parents(table: &str) -> &'static [(&'static str, Parent)] {
    match table {
        "user_statistics" => &[("id", Parent::Player)],
        "user_achievements" => &[("userid", Parent::Player)],
        "wired_link_networks" => &[("owner_id", Parent::Player)],
        "user_presents"
        | "room_items_moodlight"
        | "room_music_players"
        | "items_builders_club"
        | "wired_chests"
        | "wired_contracts"
        | "wired_item_configurations"
        | "wired_labels"
        | "wired_link_endpoints"
        | "wired_reward_state"
        | "wired_web_api_keys" => &[("item_id", Parent::Item)],
        "room_items_toner" | "items_groups" => &[("id", Parent::Item)],
        "room_items_tele_links" => &[("tele_one_id", Parent::Item), ("tele_two_id", Parent::Item)],
        "wired_shared_variable_addons" => &[("reference_item_id", Parent::Item)],
        "wired_variable_values" => &[("definition_id", Parent::Item)],
        "room_music_playlist" => &[("player_id", Parent::Item)],
        "bots_monsterplants" => &[("pet_id", Parent::Bot)],
        "bots_petdata" => &[("id", Parent::Bot)],
        "bots_speech" => &[("bot_id", Parent::Bot)],
        "room_poll_questions" => &[("poll_id", Parent::Poll)],
        _ => &[],
    }
}

fn link(table: &str, column: &str) -> Option<Parent> {
    if let Some((_, parent)) = parents(table).iter().find(|(name, _)| *name == column) {
        return Some(*parent);
    }
    match column {
        "user_id" => Some(Parent::OnlinePlayer),
        "room_id" => Some(Parent::OccupiedRoom),
        _ => None,
    }
}

pub(super) fn activity_guard(schema: &Table) -> Option<String> {
    let table = schema.name.as_str();
    let current = |column: &str, parent: Parent| {
        let (before, after) = parent.guard();
        format!("{before}`{table}`.`{column}`{after}")
    };
    Some(match table {
        "users" => "online=0".into(),
        "rooms" => "users_now=0".into(),
        "items" | "bots" => inactive(table),
        "groups" | "room_polls" | "room_promotions" | "room_wired_settings" => empty(&format!("`{table}`.room_id")),
        _ if !parents(table).is_empty() => parents(table)
            .iter()
            .map(|(column, parent)| current(column, *parent))
            .collect::<Vec<_>>()
            .join(" AND "),
        _ => {
            let rules = schema
                .columns
                .iter()
                .filter_map(|column| Some(current(&column.name, link(table, &column.name)?)))
                .collect::<Vec<_>>();
            if rules.is_empty() {
                return None;
            }
            rules.join(" AND ")
        }
    })
}

async fn linked_rows(
    tx: &mut sqlx::Transaction<'static, MySql>,
    child: &str,
    column: &str,
    original: &Option<String>,
) -> Result<i64> {
    let schema = Table::load(tx, child).await?;
    let field = schema.column(column)?;
    let count = |condition: Option<&str>| {
        let mut query = QueryBuilder::<MySql>::new(format!("SELECT COUNT(*) FROM `{child}` WHERE {}=", field.quoted()));
        field.push_value(&mut query, original);
        if let Some(condition) = condition {
            query.push(format!(" AND ({condition}) IS NOT TRUE"));
        }
        query
    };
    if let Some(condition) = activity_guard(&schema) {
        let busy = count(Some(&condition))
            .build_query_scalar::<i64>()
            .persistent(false)
            .fetch_one(&mut **tx)
            .await?;
        if busy > 0 {
            return Err(HotelError::Content(format!(
                "Rows in {child} change with this key and belong to online players or occupied rooms. Try again when they are free."
            )));
        }
    }
    Ok(count(None)
        .build_query_scalar::<i64>()
        .persistent(false)
        .fetch_one(&mut **tx)
        .await?)
}

impl Browser {
    pub async fn prepare_edit(&self, change: Change<'_>) -> Result<PendingEdit> {
        if change.confirmation != format!("{}.{}", change.table, change.column) {
            return Err(unavailable());
        }
        let field = FieldChange {
            column: change.column.to_owned(),
            original: Some(change.original.to_owned()),
            value: Some(change.value.to_owned()),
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
            if change.value.is_none() && !field.schema.allow_null {
                return Err(HotelError::Content(format!("{} cannot be NULL.", field.name)));
            }
            if change.value == change.original {
                return Err(HotelError::Content(format!(
                    "Enter a different value for {}.",
                    field.name
                )));
            }
            if change
                .original
                .as_deref()
                .is_some_and(|original| original.chars().count() > VALUE_CHARS)
            {
                return Err(HotelError::Content(format!(
                    "{} is longer than {VALUE_CHARS} characters. Change it with a database client.",
                    field.name
                )));
            }
            if let Some(value) = &change.value {
                field.schema.validate(value)?;
                super::rows::validate_edit(table, &field.name, value)?;
            }
            fields.push((field, change));
        }
        let mut ids = Vec::new();
        for key in schema.keys() {
            let original = keys.get(&key.name).ok_or_else(unavailable)?;
            let saved = match changes.iter().find(|change| change.column == key.name) {
                Some(change) => change.value.clone(),
                None => Some(original.clone()),
            };
            ids.push((key, Some(original.clone()), saved));
        }
        let offers = if table == product::TABLE {
            let destination = changes
                .iter()
                .find(|c| c.column == "offer_id")
                .and_then(|c| c.value.as_deref());
            let moving = fields.iter().any(|(field, _)| field.primary);
            Some(product::Offers::lock(&mut tx, &keys, destination, moving).await?)
        } else {
            None
        };
        let mut linked = Vec::new();
        for (field, change) in &fields {
            if change.original.is_none() {
                continue;
            }
            for link in &field.cascades {
                let (child, column) = link.split_once('.').ok_or_else(unavailable)?;
                let rows = linked_rows(&mut tx, child, column, &change.original).await?;
                linked.push((field.name.as_str(), link.as_str(), rows));
            }
        }
        let mut query = QueryBuilder::<MySql>::new(format!("UPDATE `{}` SET ", schema.name));
        for (index, (field, change)) in fields.iter().enumerate() {
            if index > 0 {
                query.push(", ");
            }
            query.push(format!("{}=", field.quoted()));
            field.push_value(&mut query, &change.value);
        }
        query.push(" WHERE ");
        if let Some(condition) = activity_guard(&schema) {
            query.push(condition).push(" AND ");
        }
        for (field, change) in &fields {
            if let Some(parent) = link(table, &field.name)
                && change.value.is_some()
            {
                let (before, after) = parent.guard();
                query.push(before);
                field.push_value(&mut query, &change.value);
                query.push(after).push(" AND ");
            }
        }
        for (key, original, _) in &ids {
            query.push(format!("{}=", key.quoted()));
            key.push_value(&mut query, original);
            query.push(" AND ");
            key.push_exact_match(&mut query, original);
            query.push(" AND ");
        }
        for (index, (field, change)) in fields.iter().enumerate() {
            if index > 0 {
                query.push(" AND ");
            }
            field.push_exact_match(&mut query, &change.original);
        }
        query.push(" LIMIT 1");
        let result = query
            .build()
            .persistent(false)
            .execute(&mut *tx)
            .await
            .map_err(|error| {
                if offers.is_some() {
                    product::save_error(error)
                } else {
                    rejected(error)
                }
            })?;
        if result.rows_affected() != 1 {
            if table == "users"
                && let [(_, id, _)] = ids.as_slice()
                && sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM users WHERE id=? AND NOT (online <=> 0))")
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await?
            {
                return Err(online_player());
            }
            return Err(HotelError::Conflict);
        }
        if let Some(offers) = offers {
            offers.verify(&mut tx).await?;
        }

        let mut verify = QueryBuilder::<MySql>::new(format!("SELECT COUNT(*) FROM `{}` WHERE ", schema.name));
        for (key, _, saved) in &ids {
            verify.push(format!("{}=", key.quoted()));
            key.push_value(&mut verify, saved);
            verify.push(" AND ");
        }
        for (index, (field, change)) in fields.iter().enumerate() {
            if index > 0 {
                verify.push(" AND ");
            }
            field.push_exact_match(&mut verify, &change.value);
        }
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
            .map(|(key, id, _)| format!("{}={}", key.name, key.audit_label(id.as_deref().unwrap_or_default())))
            .collect::<Vec<_>>()
            .join(", ");
        let target = fields
            .iter()
            .map(|(field, change)| {
                let mut label = format!("{}.{} ({row})", schema.name, field.name);
                if field.integer
                    && let (Some(original), Some(value)) = (&change.original, &change.value)
                {
                    label.push_str(&format!(" {original} -> {value}"));
                }
                for (_, link, rows) in linked.iter().filter(|(name, _, rows)| *name == field.name && *rows > 0) {
                    let unit = if *rows == 1 { "row" } else { "rows" };
                    label.push_str(&format!(", also changes {link} ({rows} {unit})"));
                }
                label
            })
            .collect::<Vec<_>>()
            .join(", ");
        Ok(PendingEdit { target, tx })
    }
}
