/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:51.965008
+ Revised: 	2026/12/24 13:02:59.375020
*/

//! Failed sign-ins per email, so a password can't be guessed by trying many. Kept in memory: a restart
//! forgets them, which costs an attacker nothing worth having.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use selkar_backend_accounts::Email;
use time::{Duration, OffsetDateTime};

/// This many wrong passwords for one email…
const MAX_FAILURES: u32 = 10;
/// …within this long stop more tries until it is over.
const WINDOW: Duration = Duration::minutes(15);
/// Past this many emails, the finished ones are forgotten.
const SWEEP_AT: usize = 10_000;

/// Counts the failures.
#[derive(Default)]
pub struct Attempts {
    failures: Mutex<HashMap<Email, (u32, OffsetDateTime)>>,
}

impl Attempts {
    /// Whether another try for `email` is refused now.
    pub fn blocked(&self, email: &Email, now: OffsetDateTime) -> bool {
        self.lock()
            .get(email)
            .is_some_and(|(count, since)| *count >= MAX_FAILURES && now - *since < WINDOW)
    }

    /// Counts a wrong password. Emails without an account count too, so a block tells nothing.
    pub fn failed(&self, email: Email, now: OffsetDateTime) {
        let mut failures = self.lock();
        if failures.len() >= SWEEP_AT {
            failures.retain(|_, (_, since)| now - *since < WINDOW);
        }
        let entry = failures.entry(email).or_insert((0, now));
        if now - entry.1 >= WINDOW {
            *entry = (0, now);
        }
        entry.0 += 1;
    }

    /// Forgets the failures after a right password.
    pub fn succeeded(&self, email: &Email) {
        self.lock().remove(email);
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<Email, (u32, OffsetDateTime)>> {
        self.failures.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_ten_failures_block_one_email_for_a_while() {
        let (attempts, start) = (Attempts::default(), OffsetDateTime::UNIX_EPOCH);
        let (one, other) = (
            Email::parse("a@example.org").unwrap(),
            Email::parse("b@example.org").unwrap(),
        );
        for _ in 0..MAX_FAILURES {
            assert!(!attempts.blocked(&one, start));
            attempts.failed(one.clone(), start);
        }
        assert!(attempts.blocked(&one, start));
        assert!(!attempts.blocked(&other, start));
        assert!(!attempts.blocked(&one, start + WINDOW));
        attempts.failed(one.clone(), start + WINDOW);
        assert!(!attempts.blocked(&one, start + WINDOW));
    }

    #[test]
    fn unit_a_right_password_forgets_the_failures() {
        let (attempts, now) = (Attempts::default(), OffsetDateTime::UNIX_EPOCH);
        let email = Email::parse("a@example.org").unwrap();
        (0..MAX_FAILURES).for_each(|_| attempts.failed(email.clone(), now));
        attempts.succeeded(&email);
        assert!(!attempts.blocked(&email, now));
    }
}
