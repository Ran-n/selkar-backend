/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 15:27:15.580625
+ Revised: 	2026/12/24 15:27:15.580625
*/

//! A Firebase service account: the file Google gives, and the signed request that proves it.

use data_encoding::{BASE64, BASE64URL_NOPAD};
use ring::rand::SystemRandom;
use ring::signature::{RSA_PKCS1_SHA256, RsaKeyPair};
use serde::Deserialize;
use serde_json::json;
use time::OffsetDateTime;

const SCOPE: &str = "https://www.googleapis.com/auth/firebase.messaging";
const LIFETIME_SECONDS: i64 = 3600;

/// Why a service account can't be used.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum BadCredentials {
    /// It isn't the file Google gives.
    #[error("it isn't a Firebase service account file: {0}")]
    File(String),
    /// Its key can't be read.
    #[error("its private key can't be read")]
    Key,
    /// Signing failed.
    #[error("the request to Google couldn't be signed")]
    Signing,
}

#[derive(Deserialize)]
struct File {
    project_id: String,
    client_email: String,
    private_key: String,
    token_uri: String,
}

/// A service account. It has no `Debug`, because it holds the key.
pub struct Credentials {
    project: String,
    email: String,
    token_uri: String,
    key: RsaKeyPair,
}

impl Credentials {
    /// Reads the text of the file.
    pub fn parse(text: &str) -> Result<Self, BadCredentials> {
        let file: File = serde_json::from_str(text).map_err(|error| BadCredentials::File(error.to_string()))?;
        let lines = file.private_key.lines().filter(|line| !line.starts_with("-----"));
        let encoded: String = lines.map(str::trim).collect();
        let der = BASE64.decode(encoded.as_bytes()).map_err(|_| BadCredentials::Key)?;
        Ok(Self {
            project: file.project_id,
            email: file.client_email,
            token_uri: file.token_uri,
            key: RsaKeyPair::from_pkcs8(&der).map_err(|_| BadCredentials::Key)?,
        })
    }

    /// The Firebase project.
    #[must_use]
    pub fn project(&self) -> &str {
        &self.project
    }

    /// Where Google gives keys.
    #[must_use]
    pub fn token_uri(&self) -> &str {
        &self.token_uri
    }

    /// A request for a key, as a JWT signed with RS256.
    pub fn assertion(&self, now: OffsetDateTime) -> Result<String, BadCredentials> {
        let (issued, encode) = (now.unix_timestamp(), |part: &[u8]| BASE64URL_NOPAD.encode(part));
        let claims = json!({
            "iss": self.email, "scope": SCOPE, "aud": self.token_uri, "iat": issued, "exp": issued + LIFETIME_SECONDS
        });
        let head = encode(br#"{"alg":"RS256","typ":"JWT"}"#);
        let body = format!("{head}.{}", encode(claims.to_string().as_bytes()));
        let mut signature = vec![0; self.key.public().modulus_len()];
        let signed = self
            .key
            .sign(&RSA_PKCS1_SHA256, &SystemRandom::new(), body.as_bytes(), &mut signature);
        signed.map_err(|_| BadCredentials::Signing)?;
        Ok(format!("{body}.{}", encode(&signature)))
    }
}
