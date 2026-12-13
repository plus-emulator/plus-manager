pub mod catalogue;
pub mod database;
pub mod furniture;
pub mod settings;

use crate::config::hotel::HotelConfig;
use laravel::{config::Section, container::singleton};
use sqlx::{
    MySqlPool,
    mysql::{MySqlConnectOptions, MySqlPoolOptions, MySqlSslMode},
};
use std::time::Duration;

pub struct Hotel {
    pool: Option<MySqlPool>,
    pub imports: tokio::sync::Mutex<()>,
}

#[derive(Debug, thiserror::Error)]
pub enum HotelError {
    #[error("Connect the hotel database in the Manager settings using HOTEL_DATABASE_URL.")]
    Unconfigured,
    #[error("The database did not accept the request. Check the connection, permissions and PlusEMU schema.")]
    Database(#[from] sqlx::Error),
    #[error("{0}")]
    Content(String),
    #[error("The hotel files could not be saved. Check the folder permissions and free space.")]
    Storage(#[from] std::io::Error),
    #[error("This record has changed or no longer exists. Refresh the page and try again.")]
    Conflict,
}

pub type Result<T> = std::result::Result<T, HotelError>;

#[singleton]
async fn hotel(config: Section<HotelConfig>) -> laravel::Result<Hotel> {
    let pool = config
        .url
        .as_deref()
        .filter(|url| url.starts_with("mysql://"))
        .and_then(|url| url.parse::<MySqlConnectOptions>().ok())
        .map(|mut options| {
            if !matches!(options.get_host(), "127.0.0.1" | "localhost" | "::1") {
                options = options.ssl_mode(MySqlSslMode::VerifyIdentity);
            }
            MySqlPoolOptions::new()
                .max_connections(5)
                .acquire_timeout(Duration::from_secs(5))
                .after_connect(|connection, _| {
                    Box::pin(async move {
                        sqlx::query(
                            "SET SESSION innodb_lock_wait_timeout=5, lock_wait_timeout=5, max_statement_time=15",
                        )
                        .execute(connection)
                        .await?;
                        Ok(())
                    })
                })
                .connect_lazy_with(options)
        });
    Ok(Hotel {
        pool,
        imports: tokio::sync::Mutex::new(()),
    })
}

impl Hotel {
    fn pool(&self) -> Result<&MySqlPool> {
        self.pool.as_ref().ok_or(HotelError::Unconfigured)
    }
}
