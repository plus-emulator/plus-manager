use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sqlx::{MySqlConnection, Row};

use super::schema::{self, Schema, VALUE_CHARS};
use super::{Browser, Column, HotelError, MySql, PendingEdit, QueryBuilder, Result, Table, unavailable};

type Values = BTreeMap<String, Option<String>>;
static RULES: LazyLock<BTreeMap<String, Vec<Field>>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../database/browser-rows.json")).expect("invalid row policy")
});
const GUARD_REUSE: Duration = Duration::from_secs(60);
static RECENT_GUARDS: LazyLock<Mutex<HashMap<String, (bool, Instant)>>> = LazyLock::new(Default::default);

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Auto,
    Timestamp,
    Number,
    Flag,
    Video,
    Image,
    Text,
}

#[derive(Deserialize, Serialize, Clone)]
struct Field {
    name: String,
    kind: Kind,
    #[serde(default)]
    max: u64,
    #[serde(default)]
    primary: bool,
}

#[derive(Serialize)]
pub(super) struct CreateField {
    #[serde(flatten)]
    rule: Field,
    schema: Schema,
}

impl Field {
    fn supplied(&self) -> bool {
        !matches!(self.kind, Kind::Auto | Kind::Timestamp)
    }

    fn matches(&self, column: &Column) -> bool {
        if self.name != column.name || self.primary != column.primary || !column.readable {
            return false;
        }
        let extra = if self.kind == Kind::Auto { "auto_increment" } else { "" };
        column.extra == extra
            && match self.kind {
                Kind::Auto | Kind::Number | Kind::Flag => column.integer,
                Kind::Timestamp => column.data_type == "timestamp",
                _ => {
                    matches!(column.data_type.as_str(), "varchar" | "text")
                        && column.schema.max_chars.is_some_and(|max| max >= self.max as i64)
                }
            }
    }

    fn validate(&self, value: &str) -> Result<()> {
        let valid = match self.kind {
            Kind::Number => value
                .parse::<u64>()
                .is_ok_and(|n| n.to_string() == value && n <= self.max && (n > 0 || self.name == "slot")),
            Kind::Flag => matches!(value, "0" | "1"),
            Kind::Video => {
                value.len() == 11
                    && value
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            }
            Kind::Image => {
                !value.is_empty()
                    && value.len() <= self.max as usize
                    && !value.starts_with('.')
                    && !value.contains("..")
                    && value
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
            }
            Kind::Text => !value.is_empty() && value.chars().count() <= self.max as usize,
            _ => false,
        };
        if !valid {
            return Err(HotelError::Content(format!("Check the value for {}.", self.name)));
        }
        Ok(())
    }
}

pub(super) fn apply_policy(table: &str, name: &str, schema: &mut Schema) {
    let Some(field) = RULES
        .get(table)
        .and_then(|fields| fields.iter().find(|f| f.name == name))
    else {
        return;
    };
    match (field.kind, schema.kind) {
        (Kind::Flag | Kind::Number, schema::Kind::Integer) => {
            if field.kind == Kind::Flag {
                schema.kind = schema::Kind::Flag;
            }
            schema.min = Some(i128::from(field.kind == Kind::Number && name != "slot"));
            schema.max = schema.max.map(|n| n.min(field.max.into()));
        }
        (Kind::Video | Kind::Image | Kind::Text, schema::Kind::Text) => {
            schema.kind = match field.kind {
                Kind::Video => schema::Kind::Video,
                Kind::Image => schema::Kind::Image,
                _ => schema::Kind::Text,
            };
            schema.limit = schema.limit.map(|n| n.min(field.max as i64));
        }
        _ => {}
    }
}

pub(super) fn validate_edit(table: &str, column: &str, value: &str) -> Result<()> {
    let rule = RULES
        .get(table)
        .and_then(|fields| fields.iter().find(|field| field.name == column));
    match rule {
        Some(field) if field.supplied() && field.kind != Kind::Text => field.validate(value),
        _ => Ok(()),
    }
}

pub(in crate::services::hotel) fn reviewed(name: &str) -> bool {
    RULES.contains_key(name)
}

pub(super) async fn allowed(conn: &mut MySqlConnection, name: &str, columns: &[Column]) -> Result<bool> {
    let Some(fields) = RULES.get(name) else {
        return Ok(false);
    };
    if fields.len() != columns.len()
        || !fields.iter().any(|f| f.primary)
        || fields
            .iter()
            .any(|f| !columns.iter().any(|c| f.matches(c) && (!f.supplied() || c.insertable)))
    {
        return Ok(false);
    }
    let grant: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM information_schema.TABLE_PRIVILEGES
         WHERE TABLE_SCHEMA=DATABASE() AND TABLE_NAME=? AND PRIVILEGE_TYPE='DELETE')",
    )
    .bind(name)
    .fetch_one(&mut *conn)
    .await?;
    if !grant {
        return Ok(false);
    }
    recently_independent(conn, name).await
}

async fn recently_independent(conn: &mut MySqlConnection, name: &str) -> Result<bool> {
    let recent = RECENT_GUARDS
        .lock()
        .expect("guard cache poisoned")
        .get(name)
        .filter(|(_, checked)| checked.elapsed() < GUARD_REUSE)
        .map(|(independent, _)| *independent);
    match recent {
        Some(independent) => Ok(independent),
        None => independent(conn, name).await,
    }
}

async fn independent(conn: &mut MySqlConnection, name: &str) -> Result<bool> {
    let independent = sqlx::query_scalar(
        "SET STATEMENT max_statement_time=30 FOR
         SELECT EXISTS(SELECT 1 FROM plus_manager_guard.row_tables WHERE db_name=DATABASE() AND table_name=?)",
    )
    .bind(name)
    .fetch_one(conn)
    .await?;
    RECENT_GUARDS
        .lock()
        .expect("guard cache poisoned")
        .insert(name.to_owned(), (independent, Instant::now()));
    Ok(independent)
}

impl Table {
    pub(super) fn create_fields(&self) -> Vec<CreateField> {
        if !self.row_actions {
            return Vec::new();
        }
        self.columns
            .iter()
            .filter_map(|column| {
                let rule = RULES[&self.name]
                    .iter()
                    .find(|f| f.name == column.name && f.supplied())?;
                Some(CreateField {
                    rule: rule.clone(),
                    schema: column.schema.clone(),
                })
            })
            .collect()
    }
}

fn key_label(fields: &[Field], values: &Values) -> Result<String> {
    let mut keys = Vec::new();
    for field in fields.iter().filter(|field| field.primary) {
        let id = values
            .get(&field.name)
            .and_then(Option::as_deref)
            .ok_or_else(unavailable)?;
        if !id.parse::<u64>().is_ok_and(|number| number.to_string() == id) {
            return Err(unavailable());
        }
        keys.push(format!("{}={id}", field.name));
    }
    keys.sort();
    Ok(keys.join(", "))
}

pub enum Action {
    Create,
    Delete,
}

impl Browser {
    pub async fn prepare_row(&self, action: Action, name: &str, data: &str, confirmation: &str) -> Result<PendingEdit> {
        let fields = RULES.get(name).ok_or_else(unavailable)?;
        let values: Values = serde_json::from_str(data).map_err(|_| unavailable())?;
        let mut tx = self.connection()?.begin().await?;
        let table = Table::load(&mut tx, name).await?;
        if !table.row_actions || !independent(&mut tx, name).await? {
            return Err(unavailable());
        }
        let target = match action {
            Action::Create => {
                if confirmation != format!("CREATE {name}") {
                    return Err(unavailable());
                }
                let inserted = insert(&mut tx, &table, &values).await?;
                format!("CREATE {name} {}", key_label(fields, &inserted)?)
            }
            Action::Delete => {
                let target = format!("DELETE {name} {}", key_label(fields, &values)?);
                if confirmation != target {
                    return Err(unavailable());
                }
                delete(&mut tx, &table, &values).await?;
                target
            }
        };
        Ok(PendingEdit { target, tx })
    }
}

pub(super) fn validate_insert(fields: &[CreateField], values: &Values) -> Result<()> {
    if fields.is_empty() {
        return Err(HotelError::Content(
            "Creation is unavailable for this table. Check Row actions for supported tables.".into(),
        ));
    }
    if fields.len() != values.len() {
        return Err(HotelError::Content(
            "Supply every field shown in Create row once.".into(),
        ));
    }
    for CreateField { rule: field, schema } in fields {
        let value = values
            .get(&field.name)
            .and_then(Option::as_deref)
            .ok_or_else(unavailable)?;
        schema.validate(value)?;
        field.validate(value)?;
    }
    Ok(())
}

async fn insert(conn: &mut MySqlConnection, table: &Table, values: &Values) -> Result<Values> {
    let fields = table.create_fields();
    validate_insert(&fields, values)?;
    let names = fields
        .iter()
        .map(|f| format!("`{}`", f.rule.name))
        .collect::<Vec<_>>()
        .join(", ");
    let mut query = QueryBuilder::<MySql>::new(format!("INSERT INTO `{}` ({names}) VALUES (", table.name));
    let mut params = query.separated(", ");
    for field in &fields {
        params.push_bind(&values[&field.rule.name]);
    }
    query.push(")");
    let result = query.build().persistent(false).execute(&mut *conn).await?;
    if result.rows_affected() != 1 {
        return Err(HotelError::Conflict);
    }
    let mut verify = QueryBuilder::<MySql>::new("SELECT ");
    let mut returned = verify.separated(", ");
    for c in &table.columns {
        returned.push(format!("CAST(`{}` AS CHAR CHARACTER SET utf8mb4)", c.name));
    }
    verify.push(format!(" FROM `{}` WHERE ", table.name));
    let mut terms = verify.separated(" AND ");
    for key in table.keys() {
        terms.push(format!("`{}` = ", key.name));
        if key.extra == "auto_increment" {
            terms.push_bind_unseparated(result.last_insert_id());
        } else {
            terms.push_bind_unseparated(
                values
                    .get(&key.name)
                    .and_then(Option::as_deref)
                    .ok_or_else(unavailable)?,
            );
        }
    }
    let row = verify.build().persistent(false).fetch_one(conn).await?;
    let mut stored = Values::new();
    for (index, column) in table.columns.iter().enumerate() {
        stored.insert(column.name.clone(), row.try_get(index)?);
    }
    if values.iter().any(|(key, value)| stored.get(key) != Some(value)) {
        return Err(HotelError::Conflict);
    }
    Ok(stored)
}

async fn delete(conn: &mut MySqlConnection, table: &Table, values: &Values) -> Result<()> {
    if values.len() != table.columns.len() || !table.full_key {
        return Err(unavailable());
    }
    let mut query = QueryBuilder::<MySql>::new(format!("DELETE FROM `{}` WHERE ", table.name));
    let mut terms = query.separated(" AND ");
    for column in &table.columns {
        let value = values.get(&column.name).ok_or_else(unavailable)?.as_deref();
        if value.is_some_and(|s| s.chars().count() > VALUE_CHARS) {
            return Err(unavailable());
        }
        if column.primary {
            terms.push(format!("`{}` = ", column.name)).push_bind_unseparated(value);
        }
        terms
            .push(format!(
                "BINARY CAST(`{}` AS CHAR CHARACTER SET utf8mb4) <=> BINARY ",
                column.name
            ))
            .push_bind_unseparated(value);
    }
    query.push(" LIMIT 1");
    if query.build().persistent(false).execute(conn).await?.rows_affected() != 1 {
        return Err(HotelError::Conflict);
    }
    Ok(())
}
