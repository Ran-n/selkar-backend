/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:50.135066
+ Revised: 	2026/12/24 12:21:50.135066
*/

//! The composition root: settings, logging, wiring the database into the routes, and running until
//! stopped.

pub mod config;
pub mod logging;
pub mod server;

use std::future::Future;
use std::sync::Arc;

use selkar_backend_api_shared::AppState;
use selkar_backend_database::Database;
use tokio::net::TcpListener;

use crate::config::Config;

/// The state every route reads, on `database`.
pub fn state(database: Database) -> AppState {
    AppState {
        health: Arc::new(database),
    }
}

/// Migrates, serves until `stop` resolves, then closes the pool.
pub async fn run(config: Config, stop: impl Future<Output = ()> + Send + 'static) -> Result<(), String> {
    let database =
        Database::connect(&config.database_url).map_err(|error| format!("The database URL is wrong: {error}"))?;
    database
        .migrate()
        .await
        .map_err(|error| format!("The migrations failed: {error}"))?;
    let listener = TcpListener::bind(config.listen)
        .await
        .map_err(|error| format!("Can't listen on {}: {error}", config.listen))?;
    tracing::info!(target: "selkar_backend", listen = %config.listen, version = env!("CARGO_PKG_VERSION"), "listening");
    let served = server::serve(listener, server::router(state(database.clone())), stop, server::GRACE).await;
    database.close().await;
    tracing::info!(target: "selkar_backend", "stopped");
    served.map_err(|error| format!("The server failed: {error}"))
}
