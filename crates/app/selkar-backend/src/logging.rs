/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:50.848036
+ Revised: 	2026/12/24 12:21:50.848036
*/

//! JSON log lines on standard error, filtered by `LOG_LEVEL`. Lines name account ids, never
//! names, emails, secrets or addresses.

use tracing_subscriber::EnvFilter;

/// Starts logging at `filter` (such as `info` or `selkar_backend=debug`).
pub fn start(filter: &str) -> Result<(), String> {
    let filter = EnvFilter::try_new(filter).map_err(|error| format!("LOG_LEVEL is not a filter: {error}"))?;
    tracing_subscriber::fmt()
        .json()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .try_init()
        .map_err(|error| format!("Logging didn't start: {error}"))
}
