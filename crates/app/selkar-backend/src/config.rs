/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:49.547112
+ Revised: 	2026/12/24 17:56:00.211351
*/

//! The settings, from environment variables. A bad value stops the start with a sentence naming it.

use std::net::SocketAddr;
use std::path::PathBuf;

/// The PostgreSQL URL.
pub const DATABASE_URL: &str = "SELKAR_DATABASE_URL";
/// The address and port to listen on.
pub const LISTEN: &str = "SELKAR_LISTEN";
/// The path of the Firebase service account file; without it no pushes are sent.
pub const FIREBASE: &str = "SELKAR_FIREBASE_CREDENTIALS";
/// The folder of the built web app; without it only the API answers.
pub const SITE: &str = "SELKAR_SITE_DIR";
/// The tracing filter.
pub const LOG: &str = "LOG_LEVEL";

const DEFAULT_DATABASE_URL: &str = "postgres://localhost/selkar_dev";
const DEFAULT_LISTEN: &str = "127.0.0.1:8000";
const DEFAULT_LOG: &str = "info";

/// Every setting, checked.
#[derive(Clone, PartialEq, Eq)]
pub struct Config {
    /// The PostgreSQL URL. It can hold a password, so this type has no `Debug`.
    pub database_url: String,
    /// The address and port to listen on.
    pub listen: SocketAddr,
    /// The path of the Firebase service account file.
    pub firebase: Option<String>,
    /// The folder of the built web app.
    pub site: Option<PathBuf>,
    /// The tracing filter.
    pub log: String,
}

/// A setting that can't be used.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{LISTEN} must be an address and port such as 127.0.0.1:8000, not {0:?}.")]
pub struct BadListen(String);

impl Config {
    /// Reads the settings through `variable`, which returns a variable's value if it is set.
    pub fn read(variable: impl Fn(&str) -> Option<String>) -> Result<Self, BadListen> {
        let set = |name| variable(name).filter(|value| !value.trim().is_empty());
        let or = |name, default: &str| set(name).unwrap_or_else(|| default.into());
        let listen = or(LISTEN, DEFAULT_LISTEN);
        Ok(Self {
            database_url: or(DATABASE_URL, DEFAULT_DATABASE_URL),
            listen: listen.parse().map_err(|_| BadListen(listen))?,
            firebase: set(FIREBASE),
            site: set(SITE).map(PathBuf::from),
            log: or(LOG, DEFAULT_LOG),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_unset_and_blank_variables_use_the_defaults() {
        for value in [None, Some(String::from("  "))] {
            let config = Config::read(|_| value.clone()).unwrap_or_else(|error| panic!("{error}"));
            assert_eq!(config.database_url, DEFAULT_DATABASE_URL);
            assert_eq!(config.listen.to_string(), DEFAULT_LISTEN);
            assert_eq!(config.log, DEFAULT_LOG);
            assert_eq!((config.firebase, config.site), (None, None));
        }
    }

    #[test]
    fn unit_a_bad_address_names_its_variable() {
        let error = Config::read(|name| (name == LISTEN).then(|| "here".into())).err();
        assert!(error.is_some_and(|error| error.to_string().contains(LISTEN)));
    }
}
