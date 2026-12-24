/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:54.399583
+ Revised: 	2026/12/24 14:03:06.725882
*/

//! What accounts need from the outside: a store, a hasher and a clock.

use selkar_backend_health::Later;
use time::OffsetDateTime;

use crate::{Account, AccountId, AccountKind, DisplayName, Email, Password, Session, Token, TokenHash};

/// Why the store couldn't do it.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum StoreError {
    /// Something with that email or name exists already.
    #[error("it exists already")]
    Taken,
    /// The database failed.
    #[error("the store failed: {0}")]
    Failed(String),
}

/// Why the hasher couldn't do it.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CryptoError {
    /// Too many passwords are waiting to be hashed.
    #[error("too many passwords are being checked")]
    Busy,
    /// Hashing or randomness failed.
    #[error("hashing failed: {0}")]
    Failed(String),
}

/// What a new account is made of.
#[derive(Clone, Debug)]
pub struct NewAccount {
    /// Its address.
    pub email: Email,
    /// Its name.
    pub display_name: DisplayName,
    /// The hash of its password.
    pub password_hash: String,
}

/// Keeps accounts and sessions.
pub trait AccountStore: Send + Sync {
    /// Adds an account; [`StoreError::Taken`] when the email has one.
    fn add_account(&self, new: NewAccount, now: OffsetDateTime) -> Later<'_, Result<Account, StoreError>>;
    /// The account with that email.
    fn account_by_email(&self, email: Email) -> Later<'_, Result<Option<Account>, StoreError>>;
    /// The accounts with those numbers, in any order.
    fn accounts(&self, ids: Vec<AccountId>) -> Later<'_, Result<Vec<Account>, StoreError>>;
    /// The account's password hash.
    fn password_hash(&self, email: Email) -> Later<'_, Result<Option<(AccountId, String)>, StoreError>>;
    /// Replaces the password hash, when hashing got stronger.
    fn set_password_hash(&self, account: AccountId, hash: String) -> Later<'_, Result<(), StoreError>>;
    /// Starts a session.
    fn add_session(
        &self,
        account: AccountId,
        token: TokenHash,
        now: OffsetDateTime,
    ) -> Later<'_, Result<(), StoreError>>;
    /// The session with that token, expired or not.
    fn session(&self, token: TokenHash) -> Later<'_, Result<Option<Session>, StoreError>>;
    /// Writes down that the session was used.
    fn touch_session(&self, session: i64, now: OffsetDateTime) -> Later<'_, Result<(), StoreError>>;
    /// Ends one session.
    fn end_session(&self, session: i64) -> Later<'_, Result<(), StoreError>>;
    /// Ends every session of the account.
    fn end_sessions(&self, account: AccountId) -> Later<'_, Result<(), StoreError>>;
    /// Deletes the sessions last used before `limit`; answers how many.
    fn purge_sessions(&self, limit: OffsetDateTime) -> Later<'_, Result<u64, StoreError>>;
    /// Changes the account's type and records who did it; `None` when there is no such account.
    fn set_kind(
        &self,
        admin: AccountId,
        target: AccountId,
        change: (AccountKind, OffsetDateTime),
    ) -> Later<'_, Result<Option<Account>, StoreError>>;
    /// Makes the account an admin, from the server itself; `false` when there is no such account.
    fn grant_admin(&self, email: Email, now: OffsetDateTime) -> Later<'_, Result<bool, StoreError>>;
}

/// Hashes passwords and makes tokens.
pub trait Crypto: Send + Sync {
    /// The hash to keep for a password.
    fn hash_password(&self, password: Password) -> Later<'_, Result<String, CryptoError>>;
    /// Whether `candidate` has that hash. Without a hash it takes as long and says no, so the time
    /// doesn't tell whether an account exists.
    fn verify_password(&self, candidate: String, hash: Option<String>) -> Later<'_, Result<bool, CryptoError>>;
    /// Whether the hash was made with weaker settings than today's.
    fn is_outdated(&self, hash: &str) -> bool;
    /// A new random token.
    fn new_token(&self) -> Result<Token, CryptoError>;
}

/// Tells the time.
pub trait Clock: Send + Sync {
    /// Now, in UTC.
    fn now(&self) -> OffsetDateTime;
}
