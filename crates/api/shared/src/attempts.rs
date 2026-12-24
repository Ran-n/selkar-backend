/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:07:23.403199
+ Revised: 	2026/12/24 14:07:23.403199
*/

//! How often sign-in and sign-up may be tried. Each try is counted before its password is hashed, so parallel tries
//! can't slip past, and hashing can't be kept busy from one place. Kept in memory: a restart forgets the counts.

use std::collections::HashMap;
use std::hash::Hash;
use std::net::IpAddr;
use std::sync::{Mutex, MutexGuard, PoisonError};

use selkar_backend_accounts::Email;
use time::{Duration, OffsetDateTime};

/// Counts start again this long after their first try.
const WINDOW: Duration = Duration::minutes(15);
/// Wrong passwords for one email from one place. A stranger elsewhere can't use it up for the owner.
const PER_EMAIL_AND_PLACE: u32 = 10;
/// Tries from one place, whatever the email.
const PER_PLACE: u32 = 60;
/// Wrong passwords for one email from everywhere, against guessing from many computers at once.
const PER_EMAIL: u32 = 200;
/// Past this many entries, the finished ones are forgotten.
const SWEEP_AT: usize = 10_000;

/// Where a request comes from: an IPv4 address, or an IPv6 network, because one home has a whole network of addresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Place(IpAddr);

impl From<IpAddr> for Place {
    fn from(address: IpAddr) -> Self {
        Self(match address.to_canonical() {
            IpAddr::V6(v6) => IpAddr::V6((u128::from(v6) >> 64 << 64).into()),
            v4 => v4,
        })
    }
}

/// Counts the tries.
#[derive(Default)]
pub struct Attempts {
    counts: Mutex<Counts>,
}

#[derive(Default)]
struct Counts {
    both: Window<(Email, Place)>,
    places: Window<Place>,
    emails: Window<Email>,
}

impl Attempts {
    /// Counts a sign-in; `false` when it may not go on.
    pub fn try_sign_in(&self, email: &Email, place: Place, now: OffsetDateTime) -> bool {
        let both = (email.clone(), place);
        let mut counts = self.lock();
        let is_free = counts.both.count(&both, now) < PER_EMAIL_AND_PLACE
            && counts.places.count(&place, now) < PER_PLACE
            && counts.emails.count(email, now) < PER_EMAIL;
        if is_free {
            counts.both.add(both, now);
            counts.places.add(place, now);
            counts.emails.add(email.clone(), now);
        }
        is_free
    }

    /// Takes back what [`Attempts::try_sign_in`] counted: the password was right, or wasn't checked at all.
    pub fn take_back(&self, email: &Email, place: Place) {
        let mut counts = self.lock();
        counts.both.take(&(email.clone(), place));
        counts.places.take(&place);
        counts.emails.take(email);
    }

    /// Counts a sign-up; `false` when it may not go on.
    pub fn try_sign_up(&self, place: Place, now: OffsetDateTime) -> bool {
        let mut counts = self.lock();
        let is_free = counts.places.count(&place, now) < PER_PLACE;
        if is_free {
            counts.places.add(place, now);
        }
        is_free
    }

    fn lock(&self) -> MutexGuard<'_, Counts> {
        self.counts.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// How many times each key came since its first time in the window.
struct Window<K>(HashMap<K, (u32, OffsetDateTime)>);

impl<K> Default for Window<K> {
    fn default() -> Self {
        Self(HashMap::new())
    }
}

impl<K: Eq + Hash> Window<K> {
    fn count(&self, key: &K, now: OffsetDateTime) -> u32 {
        self.0
            .get(key)
            .filter(|(_, since)| now - *since < WINDOW)
            .map_or(0, |(count, _)| *count)
    }

    fn add(&mut self, key: K, now: OffsetDateTime) {
        if self.0.len() >= SWEEP_AT {
            self.0.retain(|_, (_, since)| now - *since < WINDOW);
        }
        let count = self.count(&key, now);
        let entry = self.0.entry(key).or_insert((0, now));
        if count == 0 {
            entry.1 = now;
        }
        entry.0 = count + 1;
    }

    fn take(&mut self, key: &K) {
        if let Some((count, _)) = self.0.get_mut(key) {
            *count = count.saturating_sub(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: OffsetDateTime = OffsetDateTime::UNIX_EPOCH;

    fn email(text: &str) -> Email {
        Email::parse(text).unwrap()
    }

    fn place(last: u8) -> Place {
        IpAddr::from([203, 0, 113, last]).into()
    }

    #[test]
    fn unit_a_stranger_uses_up_only_their_own_tries() {
        let (attempts, one) = (Attempts::default(), email("a@example.org"));
        for _ in 0..PER_EMAIL_AND_PLACE {
            assert!(attempts.try_sign_in(&one, place(1), START));
        }
        assert!(!attempts.try_sign_in(&one, place(1), START));
        assert!(attempts.try_sign_in(&one, place(2), START), "the owner, elsewhere");
        assert!(attempts.try_sign_in(&email("b@example.org"), place(1), START));
        assert!(attempts.try_sign_in(&one, place(1), START + WINDOW));
    }

    #[test]
    fn unit_right_passwords_cost_nothing() {
        let (attempts, one) = (Attempts::default(), email("a@example.org"));
        for _ in 0..PER_EMAIL * 2 {
            assert!(attempts.try_sign_in(&one, place(1), START));
            attempts.take_back(&one, place(1));
        }
    }

    #[test]
    fn unit_one_place_cannot_keep_the_hashing_busy() {
        let attempts = Attempts::default();
        for number in 0..PER_PLACE / 2 {
            assert!(attempts.try_sign_in(&email(&format!("{number}@example.org")), place(1), START));
            assert!(attempts.try_sign_up(place(1), START));
        }
        assert!(!attempts.try_sign_up(place(1), START));
        assert!(!attempts.try_sign_in(&email("new@example.org"), place(1), START));
        assert!(attempts.try_sign_up(place(2), START));
    }

    #[test]
    fn unit_many_places_together_reach_the_limit_of_one_email() {
        let (attempts, one) = (Attempts::default(), email("a@example.org"));
        for number in 0..PER_EMAIL {
            assert!(attempts.try_sign_in(&one, place(u8::try_from(number).unwrap()), START));
        }
        assert!(!attempts.try_sign_in(&one, place(250), START));
    }

    #[test]
    fn unit_one_ipv6_network_is_one_place() {
        let at = |text: &str| Place::from(text.parse::<IpAddr>().unwrap());
        assert_eq!(at("2001:db8:1:2::1"), at("2001:db8:1:2:ffff::9"));
        assert_ne!(at("2001:db8:1:2::1"), at("2001:db8:1:3::1"));
        assert_eq!(at("::ffff:203.0.113.1"), place(1));
    }
}
