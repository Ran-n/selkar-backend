/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:56.258070
+ Revised: 	2026/12/24 13:03:05.531064
*/

//! Argon2id password hashing and random tokens. The server is small, so it runs one hash at a time and
//! never holds more than 19 MiB for them. At most 8 more wait; past that the caller is told it is busy.

use std::sync::Arc;

use argon2::{Algorithm, Argon2, Params, PasswordHasher, PasswordVerifier, Version};
use selkar_backend_accounts::{Crypto, CryptoError, Password, Token};
use selkar_backend_health::Later;
use tokio::sync::Semaphore;

/// OWASP's minimum for Argon2id, which is also the crate's default: 19 MiB, 2 iterations, 1 lane.
const MEMORY_KIB: u32 = 19 * 1024;
const ITERATIONS: u32 = 2;
const LANES: u32 = 1;
/// One hash runs and this many more may wait.
const MAX_WAITING: usize = 8;

/// The server's [`Crypto`].
pub struct Argon2Crypto {
    running: Arc<Semaphore>,
    places: Arc<Semaphore>,
    dummy: Arc<str>,
}

impl Argon2Crypto {
    /// Builds the hasher, and the dummy hash that unknown emails are checked against.
    pub fn new() -> Result<Self, CryptoError> {
        Ok(Self {
            running: Arc::new(Semaphore::new(1)),
            places: Arc::new(Semaphore::new(MAX_WAITING + 1)),
            dummy: hash_now("no account has this password")?.into(),
        })
    }

    /// Runs `work` off the async threads once it is this caller's turn.
    async fn in_turn<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> Result<T, CryptoError> + Send + 'static,
    ) -> Result<T, CryptoError> {
        let _place = self.places.try_acquire().map_err(|_| {
            tracing::warn!(target: "selkar_backend::passwords", "the password queue is full");
            CryptoError::Busy
        })?;
        let turn = self.running.clone().acquire_owned().await.map_err(failed)?;
        // The turn goes with the work: a caller that gives up doesn't let a second hash start beside it.
        let done = tokio::task::spawn_blocking(move || {
            let _turn = turn;
            work()
        });
        done.await.map_err(failed)?
    }
}

impl Crypto for Argon2Crypto {
    fn hash_password(&self, password: Password) -> Later<'_, Result<String, CryptoError>> {
        Box::pin(self.in_turn(move || hash_now(password.expose())))
    }

    fn verify_password(&self, candidate: String, hash: Option<String>) -> Later<'_, Result<bool, CryptoError>> {
        let known = hash.is_some();
        let hash = hash.unwrap_or_else(|| self.dummy.to_string());
        Box::pin(self.in_turn(move || Ok(verify_now(&candidate, &hash)? && known)))
    }

    fn is_outdated(&self, hash: &str) -> bool {
        !hash.starts_with(&format!("$argon2id$v=19$m={MEMORY_KIB},t={ITERATIONS},p={LANES}$"))
    }

    fn new_token(&self) -> Result<Token, CryptoError> {
        random().map(Token::from_bytes)
    }
}

fn argon2() -> Result<Argon2<'static>, CryptoError> {
    let params = Params::new(MEMORY_KIB, ITERATIONS, LANES, None).map_err(failed)?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

fn hash_now(password: &str) -> Result<String, CryptoError> {
    let salt: [u8; 16] = random()?;
    let hash = argon2()?
        .hash_password_with_salt(password.as_bytes(), &salt)
        .map_err(failed)?;
    Ok(hash.to_string())
}

fn verify_now(candidate: &str, hash: &str) -> Result<bool, CryptoError> {
    match argon2()?.verify_password(candidate.as_bytes(), hash) {
        Ok(()) => Ok(true),
        Err(argon2::password_hash::Error::PasswordInvalid) => Ok(false),
        Err(error) => Err(failed(error)),
    }
}

fn random<const N: usize>() -> Result<[u8; N], CryptoError> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(failed)?;
    Ok(bytes)
}

fn failed(error: impl std::fmt::Display) -> CryptoError {
    CryptoError::Failed(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWORD: &str = "correct horse battery";

    #[tokio::test]
    async fn unit_only_the_password_matches_its_hash() {
        let crypto = Argon2Crypto::new().unwrap();
        let hash = crypto
            .hash_password(Password::new(PASSWORD.into()).unwrap())
            .await
            .unwrap();
        assert!(!crypto.is_outdated(&hash));
        assert!(
            crypto
                .verify_password(PASSWORD.into(), Some(hash.clone()))
                .await
                .unwrap()
        );
        assert!(!crypto.verify_password("wrong".into(), Some(hash)).await.unwrap());
        assert!(
            crypto
                .verify_password(PASSWORD.into(), Some("not a hash".into()))
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn unit_without_a_hash_nothing_matches_not_even_the_dummy() {
        let crypto = Argon2Crypto::new().unwrap();
        let dummy = "no account has this password";
        assert!(!crypto.verify_password(dummy.into(), None).await.unwrap());
    }

    #[tokio::test]
    async fn unit_past_the_queue_callers_are_told_it_is_busy() {
        let crypto = Argon2Crypto::new().unwrap();
        let taken = crypto.places.clone().acquire_many_owned(9).await.unwrap();
        assert_eq!(crypto.verify_password("x".into(), None).await, Err(CryptoError::Busy));
        drop(taken);
        assert_eq!(crypto.verify_password("x".into(), None).await, Ok(false));
    }

    #[test]
    fn unit_tokens_differ_and_weaker_hashes_are_outdated() {
        let crypto = Argon2Crypto::new().unwrap();
        assert_ne!(crypto.new_token().unwrap(), crypto.new_token().unwrap());
        assert!(crypto.is_outdated("$argon2id$v=19$m=4096,t=2,p=1$c2FsdA$aGFzaA"));
    }
}
