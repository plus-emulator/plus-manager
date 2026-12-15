mod edit;
mod product;
pub(super) mod rows;
pub use rows::Action;
mod query;
mod schema;
pub use query::{Order, Preview, Query, parse};

use std::collections::{BTreeMap, HashSet};

use crate::config::hotel::HotelConfig;
use laravel::{config::Section, container::singleton};
use serde::Serialize;
use sqlx::{FromRow, MySql, MySqlConnection, MySqlPool, QueryBuilder, Row};

use super::{HotelError, Result, connection_pool};
pub use edit::{Change, PendingEdit};

const LIST_VALUE_CHARS: usize = 512;
const AUDIT_KEY_CHARS: usize = 16;
const QUERY_INTERRUPTED: &str = "70100";

pub struct Browser {
    pub(super) pool: Option<MySqlPool>,
}

#[singleton]
async fn browser(config: Section<HotelConfig>) -> laravel::Result<Browser> {
    let pool = connection_pool(config.browser_url.as_deref(), true);
    if let Some(browser) = &pool {
        let options = browser.connect_options();
        let same_database = config
            .url
            .as_deref()
            .and_then(|url| url.parse::<sqlx::mysql::MySqlConnectOptions>().ok())
            .is_some_and(|hotel| {
                hotel.get_host() == options.get_host()
                    && hotel.get_port() == options.get_port()
                    && hotel.get_database().is_some()
                    && hotel.get_database() == options.get_database()
            });
        if !same_database {
            laravel::abort!(503);
        }
    }
    Ok(Browser { pool })
}

#[derive(Serialize)]
pub struct Page {
    preview: Option<Preview>,
    pub table: String,
    columns: Vec<Column>,
    rows: Vec<Vec<Option<String>>>,
    online_rows: Vec<usize>,
    more: bool,
    order: Option<Order>,
    create_fields: Vec<rows::CreateField>,
    deletable: bool,
}

#[derive(Serialize, FromRow)]
struct Column {
    name: String,
    primary: bool,
    editable: bool,
    generated: bool,
    #[serde(skip)]
    readable: bool,
    integer: bool,
    #[serde(skip)]
    insertable: bool,
    #[serde(skip)]
    extra: String,
    #[serde(skip)]
    data_type: String,
    #[sqlx(skip)]
    cascades: Vec<String>,
    #[sqlx(flatten)]
    schema: schema::Schema,
}

struct Table {
    name: String,
    columns: Vec<Column>,
    full_key: bool,
    row_actions: bool,
}

fn unavailable() -> HotelError {
    HotelError::Content("This table or column is protected or unavailable. Choose a readable column.".into())
}

impl Browser {
    pub(super) async fn readable_tables(&self) -> Result<HashSet<String>> {
        let Some(pool) = &self.pool else {
            return Ok(HashSet::new());
        };
        let names = sqlx::query_scalar::<_, String>(
            "SELECT DISTINCT TABLE_NAME FROM information_schema.COLUMNS
             WHERE TABLE_SCHEMA=DATABASE() AND FIND_IN_SET('select', PRIVILEGES)>0",
        )
        .fetch_all(pool)
        .await?;
        Ok(names.into_iter().collect())
    }

    fn connection(&self) -> Result<&MySqlPool> {
        self.pool
            .as_ref()
            .ok_or_else(|| HotelError::Content("Set up the restricted browser account in BROWSER_DATABASE_URL.".into()))
    }

    pub async fn row(&self, table: &str, keys: &str) -> Result<Page> {
        let keys: BTreeMap<String, String> = serde_json::from_str(keys).map_err(|_| unavailable())?;
        self.query(Query::row(table, keys), 1).await
    }

    pub async fn query(&self, select: Query, page: u32) -> Result<Page> {
        if select.whole_key && page != 1 {
            return Err(HotelError::Content("Row previews have one page.".into()));
        }
        if !(1..=10000).contains(&page) {
            return Err(HotelError::Content("Choose a page from 1 to 10000.".into()));
        }
        let mut tx = self.connection()?.begin_with("START TRANSACTION READ ONLY").await?;
        let mut table = Table::load(&mut tx, &select.table).await?;
        select.validate_target(&table)?;
        let projection = if select.columns.is_empty() {
            table.columns.iter().collect()
        } else {
            select
                .columns
                .iter()
                .map(|name| table.column(name))
                .collect::<Result<Vec<_>>>()?
        };
        let value_chars = if select.whole_key {
            schema::VALUE_CHARS
        } else {
            LIST_VALUE_CHARS
        };
        let mut query = QueryBuilder::<MySql>::new("SELECT ");
        for (i, column) in projection.iter().enumerate() {
            if projection[..i].iter().any(|c| c.name == column.name) {
                return Err(HotelError::Content("Choose each column once.".into()));
            }
            if i > 0 {
                query.push(", ");
            }
            query.push(format!("LEFT({}, {})", column.text(), value_chars + 1));
        }
        let players = table.name == "users";
        if players {
            query.push(", CAST(NOT (online <=> 0) AS SIGNED)");
        }
        query.push(format!(" FROM `{}`", table.name));
        for (i, filter) in select.filters.iter().enumerate() {
            let column = table.column(&filter.column)?;
            query.push(if i == 0 { " WHERE " } else { " AND " });
            query.push(format!("{} {} ", column.comparable(), filter.operator));
            if let Some(value) = &filter.value {
                query.push_bind(value);
            }
        }
        let mut order = Vec::new();
        if let Some(Order { column, descending }) = &select.order {
            order.push(format!(
                "{} {}",
                table.column(column)?.quoted(),
                if *descending { "DESC" } else { "ASC" }
            ));
        }
        for key in table.keys() {
            if select.order.as_ref().is_none_or(|order| order.column != key.name) {
                order.push(key.quoted());
            }
        }
        if !order.is_empty() {
            query.push(" ORDER BY ").push(order.join(", "));
        }
        query
            .push(" LIMIT ")
            .push_bind(select.limit + 1)
            .push(" OFFSET ")
            .push_bind((page - 1) * select.limit);
        let mut data = if matches!(select.preview, Some(Preview::Create(_))) {
            Vec::new()
        } else {
            query
                .build()
                .persistent(false)
                .fetch_all(&mut *tx)
                .await
                .map_err(interrupted)?
        };
        tx.commit().await?;
        let more = data.len() > select.limit as usize;
        data.truncate(select.limit as usize);
        let mut rows = Vec::with_capacity(data.len());
        let mut online_rows = Vec::new();
        for row in data {
            if players && row.try_get::<i64, _>(projection.len())? != 0 {
                if select.preview.is_some() {
                    return Err(edit::online_player());
                }
                online_rows.push(rows.len());
            }
            let mut cells = Vec::with_capacity(projection.len());
            for i in 0..projection.len() {
                let mut value: Option<String> = row.try_get(i)?;
                if let Some(text) = value.as_mut()
                    && let Some((at, _)) = text.char_indices().nth(value_chars)
                {
                    text.truncate(at);
                    text.push('…');
                }
                cells.push(value);
            }
            rows.push(cells);
        }
        select.validate_row(&table, &rows)?;
        let has_key = table.full_key && table.keys().all(|key| projection.iter().any(|c| c.name == key.name));
        let order = select.order.or_else(|| {
            let key = table.keys().next().filter(|_| !select.whole_key)?;
            Some(Order {
                column: key.name.clone(),
                descending: false,
            })
        });
        let deletable = table.row_actions && projection.len() == table.columns.len();
        let create_fields = table.create_fields();
        if !select.columns.is_empty() {
            table.columns.retain(|c| select.columns.contains(&c.name));
            table
                .columns
                .sort_by_key(|c| select.columns.iter().position(|name| name == &c.name));
        }
        for column in &mut table.columns {
            column.editable &= has_key;
            column.schema.allow_null &= has_key;
        }
        Ok(Page {
            preview: select.preview,
            table: table.name,
            columns: table.columns,
            rows,
            online_rows,
            more,
            order,
            create_fields,
            deletable,
        })
    }
}

fn interrupted(error: sqlx::Error) -> HotelError {
    let stopped = error
        .as_database_error()
        .is_some_and(|database| database.code().as_deref() == Some(QUERY_INTERRUPTED));
    if stopped {
        return HotelError::Content(
            "MariaDB stopped this query after 3 seconds. Add a filter or sort by an indexed column.".into(),
        );
    }
    error.into()
}

fn login_ticket(table: &str, column: &str) -> bool {
    table == "users" && matches!(column, "auth_ticket" | "auth_ticket_session")
}

impl Column {
    pub(super) fn quoted(&self) -> String {
        format!("`{}`", self.name.replace('`', "``"))
    }

    pub(super) fn text(&self) -> String {
        if self.schema.stores_bytes() {
            format!("HEX({})", self.quoted())
        } else {
            format!("CAST({} AS CHAR CHARACTER SET utf8mb4)", self.quoted())
        }
    }

    fn comparable(&self) -> String {
        if self.schema.stores_bytes() {
            self.text()
        } else {
            self.quoted()
        }
    }

    pub(super) fn audit_label(&self, value: &str) -> String {
        match value.char_indices().nth(AUDIT_KEY_CHARS) {
            Some((end, _)) if !self.integer => format!("{}…", &value[..end]),
            _ => value.to_owned(),
        }
    }

    pub(super) fn push_value(&self, query: &mut QueryBuilder<MySql>, value: &Option<String>) {
        if self.schema.stores_bytes() {
            query.push("UNHEX(").push_bind(value).push(")");
        } else {
            query.push_bind(value);
        }
    }

    pub(super) fn push_exact_match(&self, query: &mut QueryBuilder<MySql>, value: &Option<String>) {
        query
            .push(format!("BINARY {} <=> BINARY ", self.text()))
            .push_bind(value);
    }
}

impl Table {
    async fn load(conn: &mut MySqlConnection, name: &str) -> Result<Self> {
        if name.is_empty() || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
            return Err(unavailable());
        }
        let mut columns = sqlx::query_as::<_, Column>(
            "SELECT c.COLUMN_NAME AS name, c.COLUMN_KEY='PRI' AS `primary`,
                c.DATA_TYPE IN ('tinyint','smallint','mediumint','int','bigint') AS `integer`,
                c.EXTRA AS extra, c.DATA_TYPE AS data_type, c.COLUMN_TYPE AS sql_type,
                c.IS_NULLABLE='YES' AS nullable,
                FIND_IN_SET('insert', c.PRIVILEGES)>0 AS insertable,
                FIND_IN_SET('select', c.PRIVILEGES)>0 AS readable,
                FIND_IN_SET('update', c.PRIVILEGES)>0 AND c.IS_GENERATED='NEVER' AS editable,
                c.IS_GENERATED<>'NEVER' AS `generated`,
                CAST(c.CHARACTER_MAXIMUM_LENGTH AS SIGNED) AS max_chars
             FROM information_schema.COLUMNS c
             JOIN information_schema.TABLES t USING(TABLE_SCHEMA,TABLE_NAME)
             WHERE c.TABLE_SCHEMA=DATABASE() AND BINARY c.TABLE_NAME=BINARY ?
               AND t.TABLE_TYPE='BASE TABLE' AND t.ENGINE='InnoDB' ORDER BY c.ORDINAL_POSITION",
        )
        .bind(name)
        .fetch_all(&mut *conn)
        .await?;
        let column_count = columns.len();
        let key_count = columns.iter().filter(|c| c.primary).count();
        columns.retain(|column| column.readable && !login_ticket(name, &column.name));
        if columns.is_empty() {
            return Err(unavailable());
        }
        let full_key = key_count > 0 && columns.iter().filter(|c| c.primary).count() == key_count;
        let row_actions = full_key && column_count == columns.len() && rows::allowed(conn, name, &columns).await?;
        let links = sqlx::query_as::<_, (String, String)>(
            "SELECT k.REFERENCED_COLUMN_NAME, CONCAT(k.TABLE_NAME, '.', k.COLUMN_NAME)
             FROM information_schema.KEY_COLUMN_USAGE k
             JOIN information_schema.REFERENTIAL_CONSTRAINTS r
               ON r.CONSTRAINT_SCHEMA=k.CONSTRAINT_SCHEMA AND r.CONSTRAINT_NAME=k.CONSTRAINT_NAME
              AND r.TABLE_NAME=k.TABLE_NAME
             WHERE k.TABLE_SCHEMA=DATABASE() AND k.REFERENCED_TABLE_SCHEMA=DATABASE()
               AND BINARY k.REFERENCED_TABLE_NAME=BINARY ? AND r.UPDATE_RULE NOT IN ('RESTRICT','NO ACTION')
             ORDER BY k.TABLE_NAME, k.COLUMN_NAME",
        )
        .bind(name)
        .fetch_all(&mut *conn)
        .await?;
        for column in &mut columns {
            column.editable &= full_key;
            column.apply_schema(name);
            column.cascades = links
                .iter()
                .filter(|(parent, _)| *parent == column.name)
                .map(|(_, child)| child.clone())
                .collect();
        }
        Ok(Self {
            name: name.to_owned(),
            columns,
            full_key,
            row_actions,
        })
    }

    fn column(&self, name: &str) -> Result<&Column> {
        self.columns.iter().find(|c| c.name == name).ok_or_else(|| {
            HotelError::Content(format!(
                "Choose a readable column in {}. {}",
                self.name,
                self.key_hint()
            ))
        })
    }

    fn key_hint(&self) -> String {
        if !self.full_key {
            return "Check Structure for available columns.".into();
        }
        let keys = self.keys().map(|key| key.name.as_str()).collect::<Vec<_>>().join(", ");
        format!("The primary key uses {keys}.")
    }

    fn keys(&self) -> impl Iterator<Item = &Column> {
        self.columns.iter().filter(|c| c.primary)
    }
}
