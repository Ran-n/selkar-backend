/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:54.200657
+ Revised: 	2026/12/25 17:55:32.663384
*/

//! Accounts, passwords and sessions: what is valid, how long a sign-in lasts, and what the store and
//! the hasher must do. The database and password crates do it; the routes ask.

mod identity;
mod secrets;
mod services;
mod session;

pub use identity::{DisplayName, Email, InvalidIdentity};
pub use secrets::{InvalidPassword, InvalidToken, Password, Token, TokenHash};
pub use services::{AccountStore, Clock, Crypto, CryptoError, NewAccount, StoreError};
pub use session::{PHONE_LIFETIME, SESSION_LIFETIME, Session, needs_touch};

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// An account's number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AccountId(pub i64);

/// The type of an account. Only an admin changes it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountKind {
    /// Gets what the vendor grants.
    #[default]
    Standard,
    /// The first to get units and the last to lose them.
    Priority,
}

impl AccountKind {
    /// Its name in the database and the API.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Priority => "priority",
        }
    }

    /// The kind with that name.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        [Self::Standard, Self::Priority]
            .into_iter()
            .find(|kind| kind.as_str() == name)
    }
}

/// An account. Written out it is as its owner sees it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Account {
    /// Its number.
    pub id: AccountId,
    /// The address it signs in with.
    pub email: String,
    /// The name others see.
    pub display_name: String,
    /// Its type. Only admins are told.
    #[serde(skip_serializing)]
    pub kind: AccountKind,
    /// Whether it may approve vendors and change account types.
    pub is_admin: bool,
    /// When it was made.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}
