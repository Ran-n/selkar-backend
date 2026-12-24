/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:54.293286
+ Revised: 	2026/12/24 13:03:03.583672
*/

//! Passwords and session tokens. Neither is ever printed: their `Debug` hides them.

use std::fmt;

use data_encoding::BASE64URL_NOPAD;

const PASSWORD_MIN: usize = 12;
/// Far over any real password; it only stops megabytes from being hashed.
const PASSWORD_MAX_BYTES: usize = 1024;
const TOKEN_BYTES: usize = 32;

/// A password that is too short or absurdly long.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("A password has at least 12 characters.")]
pub struct InvalidPassword;

/// Text that is no session token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("That isn't a session token.")]
pub struct InvalidToken;

/// A new account's password, taken exactly as typed.
#[derive(Clone, PartialEq, Eq)]
pub struct Password(String);

impl Password {
    /// Accepts a password of at least 12 characters.
    pub fn new(text: String) -> Result<Self, InvalidPassword> {
        if text.chars().count() < PASSWORD_MIN || text.len() > PASSWORD_MAX_BYTES {
            return Err(InvalidPassword);
        }
        Ok(Self(text))
    }

    /// The password itself, for the hasher.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Password {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Password(…)")
    }
}

/// What a signed-in app proves itself with. The store only ever sees its hash.
#[derive(Clone, PartialEq, Eq)]
pub struct Token([u8; TOKEN_BYTES]);

/// The BLAKE3 hash of a token.
pub type TokenHash = [u8; 32];

impl Token {
    /// A token of random bytes.
    #[must_use]
    pub fn from_bytes(bytes: [u8; TOKEN_BYTES]) -> Self {
        Self(bytes)
    }

    /// Reads a token as the app sends it.
    pub fn parse(text: &str) -> Result<Self, InvalidToken> {
        let bytes = BASE64URL_NOPAD.decode(text.as_bytes()).map_err(|_| InvalidToken)?;
        bytes.try_into().map(Self).map_err(|_| InvalidToken)
    }

    /// The token as the app keeps it, for the sign-in answer.
    #[must_use]
    pub fn expose(&self) -> String {
        BASE64URL_NOPAD.encode(&self.0)
    }

    /// What the store keeps. The token is random, so it needs no salt or slow hash.
    #[must_use]
    pub fn hash(&self) -> TokenHash {
        *blake3::hash(&self.0).as_bytes()
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token(…)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_passwords_count_characters_not_bytes() {
        assert!(Password::new("ñ".repeat(12)).is_ok());
        assert_eq!(Password::new("ñ".repeat(11)), Err(InvalidPassword));
        assert_eq!(Password::new("a".repeat(PASSWORD_MAX_BYTES + 1)), Err(InvalidPassword));
    }

    #[test]
    fn unit_tokens_round_trip_and_bad_ones_are_refused() {
        let token = Token::from_bytes([7; TOKEN_BYTES]);
        assert_eq!(Token::parse(&token.expose()).unwrap().hash(), token.hash());
        for text in ["", "short", &"!".repeat(43), &token.expose()[1..]] {
            assert_eq!(Token::parse(text), Err(InvalidToken));
        }
    }

    #[test]
    fn unit_debug_hides_secrets() {
        let token = Token::from_bytes([7; TOKEN_BYTES]);
        let password = Password::new("correct horse battery".into()).unwrap();
        assert_eq!(format!("{token:?} {password:?}"), "Token(…) Password(…)");
    }
}
