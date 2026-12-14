mod edit;
mod product;
pub(super) mod rows;
pub use rows::Action;
mod query;
mod schema;
pub use query::{Preview, Query, parse};

use crate::config::hotel::HotelConfig;
use laravel::{config::Section, container::singleton};
use serde::Serialize;
use sqlx::{FromRow, MySql, MySqlConnection, MySqlPool, QueryBuilder, Row};

use super::{HotelError, Result, connection_pool};
pub use edit::{Change, PendingEdit};

const POLICY: &str = include_str!("../../../database/browser-columns.txt");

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
    create_fields: Vec<rows::CreateField>,
    deletable: bool,
}

#[derive(Serialize, FromRow)]
struct Column {
    name: String,
    primary: bool,
    editable: bool,
    #[serde(skip)]
    readable: bool,
    integer: bool,
    #[serde(skip)]
    insertable: bool,
    #[serde(skip)]
    extra: String,
    #[serde(skip)]
    data_type: String,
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
    pub(super) fn supports(&self, name: &str) -> bool {
        self.pool.is_some()
            && POLICY
                .lines()
                .any(|line| line.split_ascii_whitespace().next() == Some(name))
    }

    fn connection(&self) -> Result<&MySqlPool> {
        self.pool
            .as_ref()
            .ok_or_else(|| HotelError::Content("Set up the restricted browser account in BROWSER_DATABASE_URL.".into()))
    }

    pub async fn query(&self, select: Query, page: u32) -> Result<Page> {
        if select.preview.is_some() && page != 1 {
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
        let mut query = QueryBuilder::<MySql>::new("SELECT ");
        for (i, column) in projection.iter().enumerate() {
            if projection[..i].iter().any(|c| c.name == column.name) {
                return Err(HotelError::Content("Choose each column once.".into()));
            }
            if i > 0 {
                query.push(", ");
            }
            query.push(format!(
                "LEFT(CAST(`{}` AS CHAR CHARACTER SET utf8mb4), 513)",
                column.name
            ));
        }
        let players = table.name == "users";
        if players {
            query.push(", CAST(NOT (online <=> 0) AS SIGNED)");
        }
        query.push(format!(" FROM `{}`", table.name));
        for (i, filter) in select.filters.iter().enumerate() {
            let column = table.column(&filter.column)?;
            query.push(if i == 0 { " WHERE " } else { " AND " });
            query.push(format!("`{}` {} ", column.name, filter.operator));
            if let Some(value) = &filter.value {
                query.push_bind(value);
            }
        }
        let mut order = Vec::new();
        if let Some((name, desc)) = &select.order {
            order.push(format!(
                "`{}` {}",
                table.column(name)?.name,
                if *desc { "DESC" } else { "ASC" }
            ));
        }
        for key in table.keys() {
            if select.order.as_ref().is_none_or(|(name, _)| name != &key.name) {
                order.push(format!("`{}`", key.name));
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
            query.build().persistent(false).fetch_all(&mut *tx).await?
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
                    && let Some((at, _)) = text.char_indices().nth(512)
                {
                    text.truncate(at);
                    text.push('…');
                }
                cells.push(value);
            }
            rows.push(cells);
        }
        select.validate_row(&table, &rows)?;
        let keyed = table.full_key && table.keys().all(|key| projection.iter().any(|c| c.name == key.name));
        let deletable = table.row_actions && projection.len() == table.columns.len();
        let create_fields = table.create_fields();
        if !select.columns.is_empty() {
            table.columns.retain(|c| select.columns.contains(&c.name));
            table
                .columns
                .sort_by_key(|c| select.columns.iter().position(|name| name == &c.name));
        }
        for column in &mut table.columns {
            column.editable &= keyed;
            column.schema.allow_null &= keyed;
        }
        Ok(Page {
            preview: select.preview,
            table: table.name,
            columns: table.columns,
            rows,
            online_rows,
            more,
            create_fields,
            deletable,
        })
    }
}

impl Table {
    async fn load(conn: &mut MySqlConnection, name: &str) -> Result<Self> {
        let mut fields = POLICY
            .lines()
            .map(str::split_ascii_whitespace)
            .find(|fields| fields.clone().next() == Some(name))
            .ok_or_else(unavailable)?;
        let name = fields.next().ok_or_else(unavailable)?.to_owned();
        QueryBuilder::<MySql>::new(format!("SELECT 1 FROM `{name}` LIMIT 0"))
            .build()
            .persistent(false)
            .execute(&mut *conn)
            .await?;
        let mut columns = sqlx::query_as::<_, Column>(
            "SELECT c.COLUMN_NAME AS name, c.COLUMN_KEY='PRI' AS `primary`,
                c.DATA_TYPE IN ('tinyint','smallint','mediumint','int','bigint') AS `integer`,
                c.EXTRA AS extra, c.DATA_TYPE AS data_type, c.COLUMN_TYPE AS sql_type,
                c.IS_NULLABLE='YES' AS nullable,
                c.COLUMN_KEY='' AND c.COLUMN_NAME NOT IN (
                    SELECT COLUMN_NAME FROM information_schema.STATISTICS WHERE TABLE_SCHEMA=DATABASE() AND TABLE_NAME=?
                    UNION
                    SELECT COLUMN_NAME FROM information_schema.KEY_COLUMN_USAGE WHERE TABLE_SCHEMA=DATABASE() AND TABLE_NAME=?
                ) AS allow_null,
                FIND_IN_SET('insert', c.PRIVILEGES)>0 AS insertable,
                FIND_IN_SET('select', c.PRIVILEGES)>0 AND c.IS_GENERATED='NEVER'
                  AND c.DATA_TYPE NOT IN ('blob','tinyblob','mediumblob','longblob','binary','varbinary','bit') AS readable,
                FIND_IN_SET('update', c.PRIVILEGES)>0 AND c.EXTRA=''
                  AND (c.COLUMN_KEY <> 'PRI' OR (BINARY c.TABLE_NAME='catalog_offer_products'
                    AND c.COLUMN_KEY='PRI' AND c.COLUMN_NAME IN ('offer_id','position')))
                  AND (c.DATA_TYPE IN ('tinyint','smallint','mediumint','int','bigint','decimal','float','double','date','datetime','timestamp','time')
                    OR (c.DATA_TYPE IN ('char','varchar','tinytext','text','mediumtext','longtext','enum')
                      AND c.CHARACTER_SET_NAME IN ('utf8mb4','utf8mb3','utf8'))) AS editable,
                CAST(c.CHARACTER_MAXIMUM_LENGTH AS SIGNED) AS max_chars
             FROM information_schema.COLUMNS c
             JOIN information_schema.TABLES t USING(TABLE_SCHEMA,TABLE_NAME)
             WHERE c.TABLE_SCHEMA=DATABASE() AND BINARY c.TABLE_NAME=BINARY ?
               AND t.TABLE_TYPE='BASE TABLE' AND t.ENGINE='InnoDB' ORDER BY c.ORDINAL_POSITION"
        )
        .bind(&name)
        .bind(&name)
        .bind(&name)
        .fetch_all(&mut *conn)
        .await?;
        let column_count = columns.len();
        let key_count = columns.iter().filter(|c| c.primary).count();
        columns.retain(|column| column.readable && fields.clone().any(|f| f.trim_start_matches('+') == column.name));
        if columns.is_empty() {
            return Err(unavailable());
        }
        let full_key = key_count > 0 && columns.iter().filter(|c| c.primary).count() == key_count;
        let row_actions = full_key && column_count == columns.len() && rows::allowed(conn, &name, &columns).await?;
        let safe = full_key
            && columns.iter().filter(|c| c.primary).all(|c| c.integer)
            && columns.iter().any(|column| column.editable)
            && sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS(SELECT 1 FROM plus_manager_guard.editable_tables
             WHERE db_name=DATABASE() AND table_name=?)",
            )
            .bind(&name)
            .fetch_one(&mut *conn)
            .await?;
        let move_keys = safe
            && name == product::TABLE
            && key_count == 2
            && columns.iter().filter(|c| c.primary).all(|c| c.editable)
            && rows::independent(conn, &name).await?;
        let optional_text = !rows::reviewed(&name) && name != product::TABLE && edit::activity_guard(&name).is_none();
        for column in &mut columns {
            column.editable &= safe && (!column.primary || move_keys);
            column.apply_schema(&name, optional_text);
        }
        Ok(Self {
            name,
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
