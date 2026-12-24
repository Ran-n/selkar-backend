/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 15:27:15.689570
+ Revised: 	2026/12/24 15:53:01.802783
*/

//! Pushes to Android phones through Firebase Cloud Messaging's HTTP v1 API. A push carries what happened and the
//! preorder's title, never a finished text: the app writes it in the person's language.

mod credentials;

pub use credentials::{BadCredentials, Credentials};

use std::time::Duration;

use reqwest::StatusCode;
use selkar_backend_health::Later;
use selkar_backend_notifications::{Push, PushError, PushSender};
use serde::Deserialize;
use serde_json::{Value, json};
use time::OffsetDateTime;
use tokio::sync::Mutex;

const FCM: &str = "https://fcm.googleapis.com";
const TIMEOUT: Duration = Duration::from_secs(10);
/// A key this close to its end is replaced.
const SPARE: time::Duration = time::Duration::minutes(1);

/// Firebase, for one project.
pub struct Firebase {
    http: reqwest::Client,
    base: String,
    credentials: Credentials,
    access: Mutex<Option<Access>>,
}

/// A key Google gave for about an hour.
#[derive(Clone)]
struct Access {
    key: String,
    ends_at: OffsetDateTime,
}

#[derive(Deserialize)]
struct Granted {
    access_token: String,
    expires_in: i64,
}

fn failed(error: &reqwest::Error) -> PushError {
    PushError::Failed(error.to_string())
}

impl Firebase {
    /// A sender that signs in with `credentials`.
    pub fn new(credentials: Credentials) -> Result<Self, reqwest::Error> {
        Self::at(FCM.to_owned(), credentials)
    }

    /// The same with another server, for tests.
    pub fn at(base: String, credentials: Credentials) -> Result<Self, reqwest::Error> {
        Ok(Self {
            http: reqwest::Client::builder().timeout(TIMEOUT).build()?,
            base,
            credentials,
            access: Mutex::default(),
        })
    }

    /// The key to send with; pushes sent at once wait for the same one.
    async fn access(&self) -> Result<String, PushError> {
        let mut access = self.access.lock().await;
        let now = OffsetDateTime::now_utc();
        if let Some(access) = access.as_ref().filter(|access| access.ends_at - SPARE > now) {
            return Ok(access.key.clone());
        }
        let assertion = self
            .credentials
            .assertion(now)
            .map_err(|error| PushError::Failed(error.to_string()))?;
        let form = [
            ("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"),
            ("assertion", &assertion),
        ];
        let request = self.http.post(self.credentials.token_uri()).form(&form);
        let answer = request.send().await.and_then(reqwest::Response::error_for_status);
        let granted: Granted = answer
            .map_err(|error| failed(&error))?
            .json()
            .await
            .map_err(|error| failed(&error))?;
        let new = Access {
            key: granted.access_token,
            ends_at: now + time::Duration::seconds(granted.expires_in),
        };
        Ok(access.insert(new).key.clone())
    }
}

fn message(push: &Push) -> Value {
    let mut data = json!({ "notification": push.notification.to_string(), "kind": push.kind.as_str() });
    if let Some((id, title)) = &push.preorder {
        data["preorder"] = json!(id.to_string());
        data["title"] = json!(title);
    }
    json!({ "message": { "token": push.token, "data": data, "android": { "priority": "high" } } })
}

/// Whether Firebase says that the app is gone from the phone.
fn is_gone(answer: &Value) -> bool {
    let details = answer["error"]["details"].as_array();
    details.is_some_and(|details| details.iter().any(|detail| detail["errorCode"] == "UNREGISTERED"))
}

impl PushSender for Firebase {
    fn send<'a>(&'a self, push: &'a Push) -> Later<'a, Result<(), PushError>> {
        Box::pin(async move {
            let url = format!("{}/v1/projects/{}/messages:send", self.base, self.credentials.project());
            let request = self
                .http
                .post(url)
                .bearer_auth(self.access().await?)
                .json(&message(push));
            let answer = request.send().await.map_err(|error| failed(&error))?;
            let status = answer.status();
            if status.is_success() {
                return Ok(());
            }
            if status == StatusCode::UNAUTHORIZED {
                self.access.lock().await.take();
            }
            let body = answer.json::<Value>().await.unwrap_or_default();
            if is_gone(&body) {
                return Err(PushError::Gone);
            }
            Err(PushError::Failed(format!("Firebase answered {status}")))
        })
    }
}
