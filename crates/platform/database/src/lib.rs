/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:56.125322
+ Revised: 	2026/12/24 15:30:02.826852
*/

//! PostgreSQL behind the model's traits, and the migrations that own the schema (`migrations/`).

mod accounts;
mod notifications;
mod preorders;
mod reservations;
mod vendors;

pub use notifications::Wakes;

use std::time::Duration;

use selkar_backend_accounts::StoreError;
use selkar_backend_health::{HealthCheck, Later, Unavailable};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

const MAX_CONNECTIONS: u32 = 10;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// The connection pool; clones share it.
#[derive(Clone)]
pub struct Database {
    pool: PgPool,
}

impl Database {
    /// A pool for `url`. It connects on first use, so only a malformed URL fails here.
    pub fn connect(url: &str) -> Result<Self, sqlx::Error> {
        let pool = PgPoolOptions::new()
            .max_connections(MAX_CONNECTIONS)
            .acquire_timeout(CONNECT_TIMEOUT)
            .connect_lazy(url)?;
        Ok(Self { pool })
    }

    /// Runs the migrations that haven't run yet.
    pub async fn migrate(&self) -> Result<(), sqlx::migrate::MigrateError> {
        sqlx::migrate!("../../../migrations").run(&self.pool).await
    }

    /// Closes every connection.
    pub async fn close(&self) {
        self.pool.close().await;
    }
}

/// A broken uniqueness rule is [`StoreError::Taken`]; anything else is the database failing.
fn store_error(error: sqlx::Error) -> StoreError {
    match error.as_database_error() {
        Some(database) if database.is_unique_violation() => StoreError::Taken,
        _ => StoreError::Failed(error.to_string()),
    }
}

impl From<PgPool> for Database {
    fn from(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl HealthCheck for Database {
    fn check(&self) -> Later<'_, Result<(), Unavailable>> {
        Box::pin(async move {
            sqlx::query("SELECT 1")
                .execute(&self.pool)
                .await
                .map(|_| ())
                .map_err(|error| Unavailable(error.to_string()))
        })
    }
}
