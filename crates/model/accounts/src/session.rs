/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:54.502744
+ Revised: 	2026/12/24 13:03:03.911559
*/

//! How long a sign-in lasts.

use time::{Duration, OffsetDateTime};

use crate::Account;

/// A session ends this long after its last use.
pub const SESSION_LIFETIME: Duration = Duration::days(30);
/// The last use is written at most this often, not at every request.
const TOUCH_EVERY: Duration = Duration::hours(1);

/// A signed-in app and the account it belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    /// Its number.
    pub id: i64,
    /// Whose it is.
    pub account: Account,
    /// When it was last used, to the hour.
    pub last_used_at: OffsetDateTime,
}

/// Whether a session last used then has ended.
#[must_use]
pub fn is_expired(last_used_at: OffsetDateTime, now: OffsetDateTime) -> bool {
    now - last_used_at >= SESSION_LIFETIME
}

/// Whether the use now is worth writing down.
#[must_use]
pub fn needs_touch(last_used_at: OffsetDateTime, now: OffsetDateTime) -> bool {
    now - last_used_at >= TOUCH_EVERY
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_a_session_ends_30_days_after_its_last_use() {
        let used = OffsetDateTime::UNIX_EPOCH;
        assert!(!is_expired(used, used + SESSION_LIFETIME - Duration::SECOND));
        assert!(is_expired(used, used + SESSION_LIFETIME));
        assert!(!needs_touch(used, used + Duration::minutes(59)));
        assert!(needs_touch(used, used + Duration::hours(1)));
    }
}
