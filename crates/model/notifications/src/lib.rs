/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 15:27:15.007351
+ Revised: 	2026/12/25 17:55:32.733605
*/

//! What people are told about: a list each of them reads in the app, and pushes to their phones.

mod kind;
mod push;

pub use kind::NotificationKind;
pub use push::{MAX_AGE, MAX_ATTEMPTS, Push, PushError, PushSender, PushStore, Pushes, retry_after, wait};

use selkar_backend_accounts::{AccountId, StoreError};
use selkar_backend_health::Later;
use selkar_backend_vendors::Page;
use time::OffsetDateTime;

/// Something to tell somebody.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notice {
    /// Whom.
    pub account: AccountId,
    /// What happened.
    pub kind: NotificationKind,
    /// To which preorder.
    pub preorder: Option<i64>,
    /// The units the account gets now, when that is the news.
    pub quantity: Option<i32>,
}

/// One entry of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    /// Its number.
    pub id: i64,
    /// What happened.
    pub kind: NotificationKind,
    /// To which preorder.
    pub preorder: Option<i64>,
    /// The units the account got with it, when that was the news.
    pub quantity: Option<i32>,
    /// When.
    pub created_at: OffsetDateTime,
    /// When it was read, if it was.
    pub read_at: Option<OffsetDateTime>,
}

/// Which entries were read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Read {
    /// These.
    Some(Vec<i64>),
    /// Every one up to this number, so an entry that came meanwhile stays unread.
    Through(i64),
}

/// Keeps the lists. The entries are written by the change they tell about, in its transaction.
pub trait NotificationStore: Send + Sync {
    /// The account's entries, newest first.
    fn notifications(&self, account: AccountId, page: Page) -> Later<'_, Result<Vec<Notification>, StoreError>>;
    /// How many of them are unread.
    fn unread(&self, account: AccountId) -> Later<'_, Result<i64, StoreError>>;
    /// Marks the account's entries read.
    fn mark_read(&self, account: AccountId, read: Read, now: OffsetDateTime) -> Later<'_, Result<(), StoreError>>;
    /// Sends the session's pushes to the phone with that token, and to no other. They end with the session.
    fn set_device(&self, session: i64, token: String) -> Later<'_, Result<(), StoreError>>;
    /// The kinds the account doesn't want as pushes.
    fn muted(&self, account: AccountId) -> Later<'_, Result<Vec<NotificationKind>, StoreError>>;
    /// Replaces them.
    fn mute(&self, account: AccountId, kinds: Vec<NotificationKind>) -> Later<'_, Result<(), StoreError>>;
}
