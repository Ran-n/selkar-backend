/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:52.583099
+ Revised: 	2026/12/24 13:02:59.868923
*/

//! What every route shares: the state, who is asking, JSON bodies and the shape of an error answer.

mod attempts;
mod auth;
mod error;
mod json;
mod parts;

pub use attempts::Attempts;
pub use auth::{Admin, COOKIE, CurrentAccount};
pub use error::ApiError;
pub use json::Json;
pub use parts::{Path, Query};

use std::sync::Arc;

use selkar_backend_accounts::{AccountStore, Clock, Crypto};
use selkar_backend_health::HealthCheck;
use selkar_backend_vendors::VendorStore;

/// What the routes read; built once by the app crate.
#[derive(Clone)]
pub struct AppState {
    /// Tells whether the database answers.
    pub health: Arc<dyn HealthCheck>,
    /// Accounts and sessions.
    pub accounts: Arc<dyn AccountStore>,
    /// Vendor profiles.
    pub vendors: Arc<dyn VendorStore>,
    /// Hashes passwords and makes tokens.
    pub crypto: Arc<dyn Crypto>,
    /// Tells the time.
    pub clock: Arc<dyn Clock>,
    /// Counts failed sign-ins.
    pub attempts: Arc<Attempts>,
}
