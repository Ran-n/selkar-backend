/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:50.135066
+ Revised: 	2026/12/24 17:56:00.285345
*/

//! The composition root: settings, logging, wiring the database into the routes, and running until
//! stopped.

pub mod config;
pub mod logging;
pub mod server;
pub mod worker;

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use selkar_backend_accounts::{AccountStore, Clock, Email};
use selkar_backend_api_shared::{AppState, Attempts};
use selkar_backend_database::Database;
use selkar_backend_notifications::PushSender;
use selkar_backend_passwords::Argon2Crypto;
use selkar_backend_push::{Credentials, Firebase};
use time::OffsetDateTime;
use tokio::net::TcpListener;

use crate::config::Config;
use crate::worker::Worker;

/// Ended sessions are deleted this often.
const PURGE_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// The real clock.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::now_utc()
    }
}

/// The state every route reads, on `database`.
pub fn state(database: Database, clock: Arc<dyn Clock>) -> Result<AppState, String> {
    let crypto = Argon2Crypto::new().map_err(|error| error.to_string())?;
    let database = Arc::new(database);
    Ok(AppState {
        health: database.clone(),
        accounts: database.clone(),
        vendors: database.clone(),
        preorders: database.clone(),
        reservations: database.clone(),
        notifications: database,
        crypto: Arc::new(crypto),
        clock,
        attempts: Arc::new(Attempts::default()),
    })
}

/// The database `config` names, with every migration run.
async fn open(config: &Config) -> Result<Database, String> {
    let database =
        Database::connect(&config.database_url).map_err(|error| format!("The database URL is wrong: {error}"))?;
    database
        .migrate()
        .await
        .map_err(|error| format!("The migrations failed: {error}"))?;
    Ok(database)
}

/// Makes the account with `email` an admin.
pub async fn grant_admin(config: Config, email: &str) -> Result<(), String> {
    let email = Email::parse(email).map_err(|error| error.to_string())?;
    let database = open(&config).await?;
    let granted = database.grant_admin(email, SystemClock.now()).await;
    database.close().await;
    match granted {
        Ok(true) => Ok(()),
        Ok(false) => Err("No account has that email. Sign up in the app first.".into()),
        Err(error) => Err(error.to_string()),
    }
}

/// Deletes the sessions that have ended once a day, so tokens never used again don't stay forever.
async fn purge_sessions(database: Database) {
    let mut every = tokio::time::interval(PURGE_EVERY);
    loop {
        every.tick().await;
        match database.purge_sessions(SystemClock.now()).await {
            Ok(count) => tracing::info!(target: "selkar_backend", count, "ended sessions deleted"),
            Err(error) => tracing::error!(target: "selkar_backend", %error, "ended sessions not deleted"),
        }
    }
}

/// Firebase, when there are credentials for it.
fn push_sender(config: &Config) -> Result<Option<Arc<dyn PushSender>>, String> {
    let Some(path) = &config.firebase else {
        tracing::warn!(target: "selkar_backend", "no Firebase credentials: phones get no pushes");
        return Ok(None);
    };
    let text = std::fs::read_to_string(path).map_err(|error| format!("Can't read {path}: {error}"))?;
    let credentials = Credentials::parse(&text).map_err(|error| format!("{path} can't be used: {error}"))?;
    let firebase = Firebase::new(credentials).map_err(|error| error.to_string())?;
    Ok(Some(Arc::new(firebase)))
}

/// Migrates, serves until `stop` resolves, then closes the pool.
pub async fn run(config: Config, stop: impl Future<Output = ()> + Send + 'static) -> Result<(), String> {
    let database = open(&config).await?;
    let worker = Worker {
        database: database.clone(),
        sender: push_sender(&config)?,
        clock: Arc::new(SystemClock),
    };
    let state = state(database.clone(), Arc::new(SystemClock))?;
    let listener = TcpListener::bind(config.listen)
        .await
        .map_err(|error| format!("Can't listen on {}: {error}", config.listen))?;
    tracing::info!(target: "selkar_backend", listen = %config.listen, version = env!("CARGO_PKG_VERSION"), "listening");
    let purge = tokio::spawn(purge_sessions(database.clone()));
    let worker = tokio::spawn(worker.run());
    let served = server::serve(
        listener,
        server::router(state, config.site.as_deref()),
        stop,
        server::GRACE,
    )
    .await;
    purge.abort();
    worker.abort();
    database.close().await;
    tracing::info!(target: "selkar_backend", "stopped");
    served.map_err(|error| format!("The server failed: {error}"))
}
