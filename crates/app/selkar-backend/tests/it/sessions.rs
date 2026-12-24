/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:53.825698
+ Revised: 	2026/12/24 14:03:06.547089
*/

//! Signing in and out, on apps and on the web, and when a sign-in ends.

use argon2::{Algorithm, Argon2, Params, PasswordHasher, Version};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use proptest::prelude::*;
use serde_json::{Value, json};
use sqlx::PgPool;
use time::Duration;

use crate::support::{PASSWORD, Service};

const EMAIL: &str = "someone@example.org";

/// PASSWORD's hash with 8 MiB of memory instead of today's 19.
fn weaker_hash() -> String {
    let params = Params::new(8 * 1024, 2, 1, None).unwrap();
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    argon2
        .hash_password_with_salt(PASSWORD.as_bytes(), &[7; 16])
        .unwrap()
        .to_string()
}

async fn me(service: &Service, token: &str) -> StatusCode {
    service.ask("GET /api/v1/me", token, Value::Null).await.status
}

#[sqlx::test(migrations = false)]
async fn a_wrong_password_and_an_unknown_email_look_the_same(pool: PgPool) {
    let service = Service::new(pool).await;
    service.sign_up(EMAIL).await.expect(StatusCode::CREATED);
    let wrong = service.sign_in(EMAIL, "wrong password").await;
    let unknown = service.sign_in("nobody@example.org", PASSWORD).await;
    let nonsense = service.sign_in("nonsense", PASSWORD).await;
    assert_eq!((wrong.status, &wrong.body), (unknown.status, &unknown.body));
    assert_eq!(wrong.body, nonsense.body);
    wrong.refused(StatusCode::UNAUTHORIZED, "wrong_credentials");
}

#[sqlx::test(migrations = false)]
async fn many_wrong_passwords_stop_their_sender_and_not_the_owner(pool: PgPool) {
    let service = Service::new(pool).await;
    service.sign_up(EMAIL).await.expect(StatusCode::CREATED);
    let (stranger, owner) = ("203.0.113.1", "203.0.113.2");
    for _ in 0..10 {
        let reply = service.sign_in_from(stranger, EMAIL, "wrong password").await;
        reply.expect(StatusCode::UNAUTHORIZED);
    }
    let blocked = service.sign_in_from(stranger, EMAIL, PASSWORD).await;
    blocked.refused(StatusCode::TOO_MANY_REQUESTS, "too_many_attempts");
    let reply = service.sign_in_from(owner, EMAIL, PASSWORD).await;
    reply.expect(StatusCode::CREATED);
    service.wait(Duration::minutes(15));
    let reply = service.sign_in_from(stranger, EMAIL, PASSWORD).await;
    reply.expect(StatusCode::CREATED);
}

#[sqlx::test(migrations = false)]
async fn parallel_wrong_passwords_are_all_counted(pool: PgPool) {
    let service = Service::new(pool).await;
    service.sign_up(EMAIL).await.expect(StatusCode::CREATED);
    for _ in 0..7 {
        let reply = service.sign_in(EMAIL, "wrong password").await;
        reply.expect(StatusCode::UNAUTHORIZED);
    }
    let one = || service.sign_in(EMAIL, "wrong password");
    let replies = tokio::join!(one(), one(), one(), one(), one(), one());
    let replies = [replies.0, replies.1, replies.2, replies.3, replies.4, replies.5];
    let checked = replies.iter().filter(|reply| reply.status == StatusCode::UNAUTHORIZED);
    assert_eq!(checked.count(), 3);
}

#[sqlx::test(migrations = false)]
async fn a_session_ends_30_days_after_its_last_use(pool: PgPool) {
    let service = Service::new(pool).await;
    let token = service.someone(EMAIL).await;
    for _ in 0..2 {
        service.wait(Duration::days(29));
        assert_eq!(me(&service, &token).await, StatusCode::OK);
    }
    service.wait(Duration::days(30));
    assert_eq!(me(&service, &token).await, StatusCode::UNAUTHORIZED);
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM session")
        .fetch_one(&service.pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
}

#[sqlx::test(migrations = false)]
async fn signing_out_ends_one_session_or_all_of_them(pool: PgPool) {
    let service = Service::new(pool).await;
    let first = service.someone(EMAIL).await;
    let mut others = Vec::new();
    for _ in 0..2 {
        let body = service.sign_in(EMAIL, PASSWORD).await.expect(StatusCode::CREATED);
        others.push(body["token"].as_str().unwrap().to_owned());
    }
    service
        .ask("DELETE /api/v1/sessions/current", &first, Value::Null)
        .await
        .expect(StatusCode::NO_CONTENT);
    assert_eq!(me(&service, &first).await, StatusCode::UNAUTHORIZED);
    assert_eq!(me(&service, &others[0]).await, StatusCode::OK);
    service
        .ask("DELETE /api/v1/sessions", &others[0], Value::Null)
        .await
        .expect(StatusCode::NO_CONTENT);
    for token in &others {
        assert_eq!(me(&service, token).await, StatusCode::UNAUTHORIZED);
    }
}

#[sqlx::test(migrations = false)]
async fn the_web_gets_a_cookie_its_scripts_cannot_read(pool: PgPool) {
    let service = Service::new(pool).await;
    service.sign_up(EMAIL).await.expect(StatusCode::CREATED);
    let body = json!({ "email": EMAIL, "password": PASSWORD, "keep": "cookie" });
    let reply = service.ask("POST /api/v1/sessions", "", body).await;
    assert_eq!(reply.status, StatusCode::CREATED);
    assert_eq!(reply.body["account"]["email"], EMAIL);
    assert!(reply.body.get("token").is_none());
    let cookie = reply.headers["set-cookie"].to_str().unwrap().to_owned();
    for part in [
        "__Host-selkar=",
        "HttpOnly",
        "Secure",
        "SameSite=Strict",
        "Path=/",
        "Max-Age=2592000",
    ] {
        assert!(cookie.contains(part), "{part}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_web_session_in_use_keeps_its_cookie_alive(pool: PgPool) {
    let service = Service::new(pool).await;
    service.sign_up(EMAIL).await.expect(StatusCode::CREATED);
    let body = json!({ "email": EMAIL, "password": PASSWORD, "keep": "cookie" });
    let reply = service.ask("POST /api/v1/sessions", "", body).await;
    let cookie = reply.headers["set-cookie"].to_str().unwrap().to_owned();
    let pair = format!("other=1; {}", cookie.split(';').next().unwrap());
    let ask = |method: &str, path: &str| {
        let request = Request::builder().method(method).uri(path).header("Cookie", &pair);
        service.send(request.body(Body::empty()).unwrap())
    };
    for _ in 0..3 {
        service.wait(Duration::days(20));
        let reply = ask("GET", "/api/v1/me").await;
        assert_eq!(reply.headers["set-cookie"].to_str().unwrap(), cookie);
        reply.expect(StatusCode::OK);
    }
    let reply = ask("DELETE", "/api/v1/sessions/current").await;
    assert_eq!(reply.headers.get_all("set-cookie").iter().count(), 1);
    assert!(reply.headers["set-cookie"].to_str().unwrap().contains("Max-Age=0"));
    let reply = ask("GET", "/api/v1/me").await;
    assert!(
        !reply.headers.contains_key("set-cookie"),
        "an ended session stays ended"
    );
    reply.expect(StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrations = false)]
async fn a_weaker_hash_is_replaced_at_the_next_sign_in(pool: PgPool) {
    let service = Service::new(pool).await;
    service.sign_up(EMAIL).await.expect(StatusCode::CREATED);
    let weaker = weaker_hash();
    let write = "UPDATE account SET password_hash = $1";
    sqlx::query(write).bind(&weaker).execute(&service.pool).await.unwrap();
    service.sign_in(EMAIL, PASSWORD).await.expect(StatusCode::CREATED);
    let read = "SELECT password_hash FROM account";
    let now: String = sqlx::query_scalar(read).fetch_one(&service.pool).await.unwrap();
    assert_ne!(now, weaker);
    service.sign_in(EMAIL, PASSWORD).await.expect(StatusCode::CREATED);
}

#[sqlx::test(migrations = false)]
async fn any_valid_email_and_password_signs_up_and_in(pool: PgPool) {
    let service = Service::new(pool).await;
    let handle = tokio::runtime::Handle::current();
    let check = move || {
        let mut runner = proptest::test_runner::TestRunner::new(ProptestConfig::with_cases(24));
        let input = ("[a-zA-Z0-9._+-]{1,20}@[a-z0-9]{1,12}\\.[a-z]{2,6}", "\\PC{12,40}");
        runner.run(&input, |(email, password)| {
            let body = json!({ "email": email, "display_name": "Uxía", "password": password });
            let made = handle.block_on(service.ask("POST /api/v1/accounts", "", body));
            prop_assume!(made.status != StatusCode::CONFLICT);
            prop_assert_eq!(made.status, StatusCode::CREATED);
            let signed_in = handle.block_on(service.sign_in(&email.to_uppercase(), &password));
            prop_assert_eq!(signed_in.status, StatusCode::CREATED);
            Ok(())
        })
    };
    tokio::task::spawn_blocking(check).await.unwrap().unwrap();
}
