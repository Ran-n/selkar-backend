/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:54.502744
+ Revised: 	2026/12/24 16:39:05.459962
*/

//! How long a sign-in lasts.

use time::{Duration, OffsetDateTime};

use crate::Account;

/// A session ends this long after its last use.
pub const SESSION_LIFETIME: Duration = Duration::days(30);
/// One on a phone that gets pushes lasts longer: units can take many months to arrive, and whoever waits for a push
/// doesn't open the app meanwhile.
pub const PHONE_LIFETIME: Duration = Duration::days(365);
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
    /// How long after that it ends.
    pub lifetime: Duration,
}

impl Session {
    /// Whether it has ended.
    #[must_use]
    pub fn is_expired(&self, now: OffsetDateTime) -> bool {
        now - self.last_used_at >= self.lifetime
    }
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
    fn unit_the_last_use_is_written_at_most_once_an_hour() {
        let used = OffsetDateTime::UNIX_EPOCH;
        assert!(!needs_touch(used, used + Duration::minutes(59)));
        assert!(needs_touch(used, used + Duration::hours(1)));
    }
}
