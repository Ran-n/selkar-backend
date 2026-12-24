/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:53.678340
+ Revised: 	2026/12/24 14:03:06.465300
*/

//! Nothing secret or personal reaches the log.

use std::io::Write;
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use serde_json::Value;
use sqlx::PgPool;
use tracing::instrument::WithSubscriber;

use crate::support::{PASSWORD, Service};

#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<u8>>>);

impl Write for Lines {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[sqlx::test(migrations = false)]
async fn the_log_names_no_password_token_hash_or_email(pool: PgPool) {
    // with a single subscriber alive, tracing asks the thread that meets a log line first, and another test's thread has
    // none and switches the line off for everyone; with two it asks both
    let _second = tracing::Dispatch::new(tracing_subscriber::registry());
    let lines = Lines::default();
    let writer = lines.clone();
    let log = tracing_subscriber::fmt()
        .with_env_filter("trace")
        .with_writer(move || writer.clone())
        .finish();
    let secrets = async {
        let service = Service::new(pool).await;
        let token = service.someone("someone@example.org").await;
        service
            .sign_in("someone@example.org", "wrong password")
            .await
            .expect(StatusCode::UNAUTHORIZED);
        service
            .ask("DELETE /api/v1/sessions", &token, Value::Null)
            .await
            .expect(StatusCode::NO_CONTENT);
        let sql = "SELECT password_hash FROM account";
        let hash: String = sqlx::query_scalar(sql).fetch_one(&service.pool).await.unwrap();
        vec![
            token,
            hash,
            PASSWORD.into(),
            "wrong password".into(),
            "someone@example.org".into(),
        ]
    };
    let secrets = secrets.with_subscriber(log).await;
    let log = String::from_utf8(lines.0.lock().unwrap().clone()).unwrap();
    assert!(log.contains("signed in"), "the log was read: {log}");
    for secret in secrets {
        assert!(!log.contains(&secret), "the log has {secret:?}");
    }
}
