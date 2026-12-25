/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 15:27:15.808788
+ Revised: 	2026/12/25 17:55:33.380073
*/

//! Pushes against a stand-in for Google and Firebase. `key.der` was made for these tests and opens nothing.

use data_encoding::{BASE64, BASE64URL_NOPAD};
use ring::signature::{KeyPair, RSA_PKCS1_2048_8192_SHA256, RsaKeyPair, UnparsedPublicKey};
use selkar_backend_accounts::AccountId;
use selkar_backend_notifications::{NotificationKind, Push, PushError, PushSender};
use selkar_backend_push::{BadCredentials, Credentials, Firebase};
use serde_json::{Value, json};
use time::OffsetDateTime;
use wiremock::matchers::{header, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const KEY: &[u8] = include_bytes!("key.der");

fn file(google: &str) -> String {
    let label = ["PRIVATE", "KEY"].join(" ");
    let key = format!(
        "-----BEGIN {label}-----\n{}\n-----END {label}-----\n",
        BASE64.encode(KEY)
    );
    let uri = format!("{google}/token");
    json!({ "project_id": "test", "client_email": "a@example.org", "private_key": key, "token_uri": uri }).to_string()
}

fn push(preorder: Option<(i64, String)>) -> Push {
    Push {
        id: 1,
        notification: 5,
        token: "phone".into(),
        account: AccountId(3),
        kind: NotificationKind::Arrived,
        quantity: preorder.as_ref().map(|_| 2),
        preorder,
        attempts: 0,
    }
}

async fn firebase(reply: ResponseTemplate, keys: u64) -> (MockServer, Firebase) {
    let server = MockServer::start().await;
    let granted = json!({ "access_token": "k3y", "expires_in": 3600 });
    let token = Mock::given(path("/token")).respond_with(ResponseTemplate::new(200).set_body_json(granted));
    token.expect(keys).mount(&server).await;
    let send = Mock::given(path("/v1/projects/test/messages:send")).and(header("Authorization", "Bearer k3y"));
    send.respond_with(reply).mount(&server).await;
    let firebase = Firebase::at(server.uri(), Credentials::parse(&file(&server.uri())).unwrap()).unwrap();
    (server, firebase)
}

#[tokio::test]
async fn pushes_carry_no_text_and_share_one_key() {
    let (server, firebase) = firebase(ResponseTemplate::new(200), 1).await;
    assert_eq!(firebase.send(&push(Some((7, "Caixa".into())))).await, Ok(()));
    assert_eq!(firebase.send(&push(None)).await, Ok(()));
    let asked = server.received_requests().await.unwrap();
    let data = json!({
        "notification": "5", "account": "3", "kind": "arrived", "preorder": "7", "title": "Caixa", "quantity": "2"
    });
    let message =
        json!({ "message": { "token": "phone", "data": data, "android": { "priority": "high", "ttl": "86400s" } } });
    assert_eq!(asked[1].body_json::<Value>().unwrap(), message);
    assert_eq!(
        asked[2].body_json::<Value>().unwrap()["message"]["data"],
        json!({ "notification": "5", "account": "3", "kind": "arrived" })
    );
}

#[tokio::test]
async fn a_phone_without_the_app_is_told_from_a_failure() {
    let details = json!({ "error": { "details": [{ "errorCode": "UNREGISTERED" }] } });
    let (_server, gone) = firebase(ResponseTemplate::new(404).set_body_json(details), 1).await;
    assert_eq!(gone.send(&push(None)).await, Err(PushError::Gone));
    let (_server, down) = firebase(ResponseTemplate::new(503), 1).await;
    assert!(matches!(down.send(&push(None)).await, Err(PushError::Failed(_))));
}

#[tokio::test]
async fn a_refused_key_is_replaced() {
    let (_server, firebase) = firebase(ResponseTemplate::new(401), 2).await;
    for _ in 0..2 {
        assert!(matches!(firebase.send(&push(None)).await, Err(PushError::Failed(_))));
    }
}

#[test]
fn the_request_for_a_key_is_signed_by_the_account() {
    let credentials = Credentials::parse(&file("https://example.org")).unwrap();
    let assertion = credentials.assertion(OffsetDateTime::UNIX_EPOCH).unwrap();
    let (body, signature) = assertion.rsplit_once('.').unwrap();
    let pair = RsaKeyPair::from_pkcs8(KEY).unwrap();
    let public = UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, pair.public_key().as_ref());
    let signature = BASE64URL_NOPAD.decode(signature.as_bytes()).unwrap();
    assert!(public.verify(body.as_bytes(), &signature).is_ok());
    let claims = BASE64URL_NOPAD
        .decode(body.split_once('.').unwrap().1.as_bytes())
        .unwrap();
    let claims: Value = serde_json::from_slice(&claims).unwrap();
    assert_eq!(
        (&claims["iss"], &claims["exp"]),
        (&json!("a@example.org"), &json!(3600))
    );
}

#[test]
fn a_wrong_file_is_refused_without_showing_it() {
    assert!(matches!(Credentials::parse("{}").err(), Some(BadCredentials::File(_))));
    let broken = file("https://example.org").replace("MII", "!!!");
    assert_eq!(Credentials::parse(&broken).err(), Some(BadCredentials::Key));
}

#[tokio::test]
async fn google_is_not_asked_again_at_once_when_it_gives_no_key() {
    let server = MockServer::start().await;
    let down = Mock::given(path("/token")).respond_with(ResponseTemplate::new(503));
    down.expect(1).mount(&server).await;
    let firebase = Firebase::at(server.uri(), Credentials::parse(&file(&server.uri())).unwrap()).unwrap();
    for _ in 0..3 {
        assert!(matches!(firebase.send(&push(None)).await, Err(PushError::Failed(_))));
    }
}
