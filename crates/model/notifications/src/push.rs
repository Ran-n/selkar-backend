/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 15:27:15.225131
+ Revised: 	2026/12/25 17:55:32.791457
*/

//! Pushes to phones: what one says, and when it is tried again.

use selkar_backend_accounts::{AccountId, StoreError};
use selkar_backend_health::Later;
use time::{Duration, OffsetDateTime};

use crate::NotificationKind;

/// A push that failed this often is given up; the list in the app has it anyway.
pub const MAX_ATTEMPTS: i32 = 6;
/// Nobody wants yesterday's push. Firebase drops one for a phone that was off this long, too.
pub const MAX_AGE: Duration = Duration::days(1);

const FIRST_RETRY: Duration = Duration::minutes(1);
const SHORTEST_WAIT: Duration = Duration::seconds(1);
const LONGEST_WAIT: Duration = Duration::hours(1);

/// How long to wait after the attempt numbered `attempts` failed: 1, 2, 4… minutes.
#[must_use]
pub fn retry_after(attempts: i32) -> Duration {
    FIRST_RETRY * 2_i32.pow(u32::try_from(attempts.clamp(1, MAX_ATTEMPTS) - 1).unwrap_or(0))
}

/// How long the worker sleeps when the next thing is due at `next`. The database wakes it when something new comes, so
/// the longest wait only covers a wake-up that got lost.
#[must_use]
pub fn wait(next: Option<OffsetDateTime>, now: OffsetDateTime) -> Duration {
    next.map_or(LONGEST_WAIT, |next| (next - now).clamp(SHORTEST_WAIT, LONGEST_WAIT))
}

/// A push to one phone. It carries no text: the app writes it in the person's language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Push {
    /// Its number.
    pub id: i64,
    /// The entry of the list it tells about.
    pub notification: i64,
    /// The phone's token.
    pub token: String,
    /// Whom it is for, because the phone may have changed hands since.
    pub account: AccountId,
    /// What happened.
    pub kind: NotificationKind,
    /// To which preorder: its number and its title.
    pub preorder: Option<(i64, String)>,
    /// The units the account gets now, when that is the news.
    pub quantity: Option<i32>,
    /// How often it was tried.
    pub attempts: i32,
}

/// Why a push didn't go out.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PushError {
    /// The app is no longer on that phone.
    #[error("the phone is gone")]
    Gone,
    /// It may work later.
    #[error("the push failed: {0}")]
    Failed(String),
}

/// Sends pushes.
pub trait PushSender: Send + Sync {
    /// Sends one.
    fn send<'a>(&'a self, push: &'a Push) -> Later<'a, Result<(), PushError>>;
}

/// Whether pushes are sent at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pushes {
    /// They are.
    On,
    /// There is no sender.
    Off,
}

/// Keeps the pushes until they are sent.
pub trait PushStore: Send + Sync {
    /// Closes the preorders whose sign-ups have ended.
    fn close_ended(&self, now: OffsetDateTime) -> Later<'_, Result<(), StoreError>>;
    /// Some of the pushes to send now.
    fn due_pushes(&self, now: OffsetDateTime) -> Later<'_, Result<Vec<Push>, StoreError>>;
    /// Writes down that the push went out, or why not.
    fn push_done(
        &self,
        push: &Push,
        sent: Result<(), PushError>,
        now: OffsetDateTime,
    ) -> Later<'_, Result<(), StoreError>>;
    /// When the next preorder closes or, with pushes on, the next push is due.
    fn next_due(&self, now: OffsetDateTime, pushes: Pushes) -> Later<'_, Result<Option<OffsetDateTime>, StoreError>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_retries_wait_longer_each_time() {
        let minutes: Vec<_> = (1..=MAX_ATTEMPTS)
            .map(|attempts| retry_after(attempts).whole_minutes())
            .collect();
        assert_eq!(minutes, [1, 2, 4, 8, 16, 32]);
        assert_eq!(retry_after(0), FIRST_RETRY);
        assert_eq!(retry_after(99), retry_after(MAX_ATTEMPTS));
    }

    #[test]
    fn unit_the_worker_sleeps_until_the_next_thing_within_limits() {
        let now = OffsetDateTime::UNIX_EPOCH;
        assert_eq!(wait(Some(now + Duration::minutes(5)), now), Duration::minutes(5));
        assert_eq!(wait(Some(now - Duration::minutes(5)), now), SHORTEST_WAIT);
        assert_eq!(wait(Some(now + Duration::days(5)), now), LONGEST_WAIT);
        assert_eq!(wait(None, now), LONGEST_WAIT);
    }
}
