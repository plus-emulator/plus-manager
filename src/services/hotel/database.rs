use serde::Serialize;
use sqlx::{FromRow, Row};

use super::{Hotel, HotelError, Result};

#[derive(Serialize)]
pub struct Database {
    version: String,
    name: String,
    tables: Vec<Table>,
    browser_enabled: bool,
}

#[derive(Serialize, FromRow)]
struct Table {
    name: String,
    engine: String,
    rows_estimate: i64,
    bytes: i64,
    #[sqlx(default)]
    maintainable: bool,
    #[sqlx(default)]
    browsable: bool,
    #[sqlx(default)]
    row_actions: bool,
}

fn statement(table: &str, analyze: bool) -> Option<&'static str> {
    match (table, analyze) {
        ("furniture", false) => Some("CHECK TABLE furniture QUICK"),
        ("furniture", true) => Some("ANALYZE TABLE furniture"),
        ("catalog_pages", false) => Some("CHECK TABLE catalog_pages QUICK"),
        ("catalog_pages", true) => Some("ANALYZE TABLE catalog_pages"),
        ("catalog_offers", false) => Some("CHECK TABLE catalog_offers QUICK"),
        ("catalog_offers", true) => Some("ANALYZE TABLE catalog_offers"),
        ("server_settings", false) => Some("CHECK TABLE server_settings QUICK"),
        ("server_settings", true) => Some("ANALYZE TABLE server_settings"),
        _ => None,
    }
}

pub fn supported(table: &str) -> bool {
    statement(table, false).is_some()
}

impl Hotel {
    pub async fn database(&self, browser: &super::browser::Browser) -> Result<Database> {
        let pool = match browser.pool.as_ref() {
            Some(pool) => pool,
            None => self.pool()?,
        };
        let (version, name) = sqlx::query_as("SELECT VERSION(), DATABASE()").fetch_one(pool).await?;
        let mut tables = sqlx::query_as::<_, Table>(
            "SELECT TABLE_NAME AS name, ENGINE AS engine,
                    CAST(COALESCE(TABLE_ROWS, 0) AS SIGNED) AS rows_estimate,
                    CAST(COALESCE(DATA_LENGTH + INDEX_LENGTH, 0) AS SIGNED) AS bytes
             FROM information_schema.TABLES
             WHERE TABLE_SCHEMA=DATABASE() AND TABLE_TYPE='BASE TABLE'
             ORDER BY bytes DESC, TABLE_NAME",
        )
        .fetch_all(pool)
        .await?;
        let readable = browser.readable_tables().await?;
        for table in &mut tables {
            table.row_actions = browser.pool.is_some() && super::browser::rows::reviewed(&table.name);
            table.maintainable = supported(&table.name);
            table.browsable = table.engine == "InnoDB" && readable.contains(&table.name);
        }
        Ok(Database {
            version,
            name,
            tables,
            browser_enabled: browser.pool.is_some(),
        })
    }

    pub async fn check(&self, table: &str, analyze: bool) -> Result<()> {
        let query = statement(table, analyze).ok_or(HotelError::Conflict)?;
        let results = sqlx::query(query).fetch_all(self.pool()?).await?;
        if results
            .last()
            .and_then(|row| row.try_get::<String, _>(3).ok())
            .as_deref()
            != Some("OK")
        {
            return Err(HotelError::Content(
                "MariaDB reported a table problem. Check the database logs before making changes.".into(),
            ));
        }
        Ok(())
    }
}
