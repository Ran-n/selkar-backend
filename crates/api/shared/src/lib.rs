/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:52.583099
+ Revised: 	2026/12/25 17:55:32.139934
*/

//! What every route shares: the state, who is asking, JSON bodies and the shape of an error answer.

pub mod access;
mod account;
mod attempts;
mod auth;
mod client;
mod cookie;
mod error;
mod json;
mod parts;
mod preorder;
mod vendor;

pub use account::WholeAccount;
pub use attempts::{Attempts, Place};
pub use auth::{Admin, CurrentAccount, Viewer};
pub use client::From;
pub use cookie::{ended_cookie, renew_cookie, session_cookie};
pub use error::ApiError;
pub use json::Json;
pub use parts::{Expand, Paging, Path, Query};
pub use preorder::{Asker, PreorderShown, own_preorder, preorders_shown};
pub use vendor::PublicVendor;

use std::sync::Arc;

use selkar_backend_accounts::{AccountStore, Clock, Crypto};
use selkar_backend_health::HealthCheck;
use selkar_backend_notifications::NotificationStore;
use selkar_backend_preorders::PreorderStore;
use selkar_backend_reservations::ReservationStore;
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
    /// Preorders and their history.
    pub preorders: Arc<dyn PreorderStore>,
    /// Sign-ups for preorders.
    pub reservations: Arc<dyn ReservationStore>,
    /// What people are told.
    pub notifications: Arc<dyn NotificationStore>,
    /// Hashes passwords and makes tokens.
    pub crypto: Arc<dyn Crypto>,
    /// Tells the time.
    pub clock: Arc<dyn Clock>,
    /// Counts sign-ins and sign-ups.
    pub attempts: Arc<Attempts>,
}
