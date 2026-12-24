/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:53.892049
+ Revised: 	2026/12/24 17:56:01.426939
*/

//! The service on a scratch database with a clock the test moves, asked without a socket.

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode};
use http_body_util::BodyExt;
use selkar_backend::server;
use selkar_backend_accounts::Clock;
use selkar_backend_database::Database;
use serde_json::{Value, json};
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use tower::ServiceExt;

pub const PASSWORD: &str = "correct horse battery";

struct TestClock(Mutex<OffsetDateTime>);

impl Clock for TestClock {
    fn now(&self) -> OffsetDateTime {
        *self.0.lock().unwrap()
    }
}

pub struct Service {
    pub pool: PgPool,
    router: Router,
    clock: Arc<TestClock>,
}

pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Value,
}

impl Reply {
    /// The body, after checking the status.
    #[track_caller]
    pub fn expect(self, status: StatusCode) -> Value {
        assert_eq!(self.status, status, "{}", self.body);
        self.body
    }

    /// Checks the status and the code of an error.
    #[track_caller]
    pub fn refused(self, status: StatusCode, code: &str) {
        assert_eq!((self.status, &self.body["error"]["code"]), (status, &json!(code)));
    }
}

impl Service {
    pub async fn new(pool: PgPool) -> Self {
        let database = Database::from(pool.clone());
        database.migrate().await.unwrap();
        let clock = Arc::new(TestClock(Mutex::new(
            OffsetDateTime::UNIX_EPOCH + Duration::days(20_000),
        )));
        let router = server::router(selkar_backend::state(database, clock.clone()).unwrap(), None);
        Self { pool, router, clock }
    }

    pub fn wait(&self, time: Duration) {
        *self.clock.0.lock().unwrap() += time;
    }

    pub async fn send(&self, request: Request<Body>) -> Reply {
        let answer = self.router.clone().oneshot(request).await.unwrap();
        let (status, headers) = (answer.status(), answer.headers().clone());
        let bytes = answer.into_body().collect().await.unwrap().to_bytes();
        let body = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap()
        };
        Reply { status, headers, body }
    }

    /// Asks `"METHOD /path"` as whoever has `token` (nobody when it is empty); a null body is none.
    pub async fn ask(&self, route: &str, token: &str, body: Value) -> Reply {
        let (method, path) = route.split_once(' ').unwrap();
        let mut request = Request::builder().method(method.parse::<Method>().unwrap()).uri(path);
        if !token.is_empty() {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        let request = match body {
            Value::Null => request.body(Body::empty()),
            body => request
                .header("Content-Type", "application/json")
                .body(Body::from(body.to_string())),
        };
        self.send(request.unwrap()).await
    }

    pub async fn sign_up(&self, email: &str) -> Reply {
        let body = json!({ "email": email, "display_name": "Uxía", "password": PASSWORD });
        self.ask("POST /api/v1/accounts", "", body).await
    }

    /// Tries to sign in from another address.
    pub async fn sign_in_from(&self, address: &str, email: &str, password: &str) -> Reply {
        let body = json!({ "email": email, "password": password }).to_string();
        let request = Request::post("/api/v1/sessions")
            .header("CF-Connecting-IP", address)
            .header("Content-Type", "application/json");
        self.send(request.body(Body::from(body)).unwrap()).await
    }

    pub async fn sign_in(&self, email: &str, password: &str) -> Reply {
        self.ask(
            "POST /api/v1/sessions",
            "",
            json!({ "email": email, "password": password }),
        )
        .await
    }

    /// A new account's token.
    pub async fn someone(&self, email: &str) -> String {
        self.sign_up(email).await.expect(StatusCode::CREATED);
        let body = self.sign_in(email, PASSWORD).await.expect(StatusCode::CREATED);
        body["token"].as_str().unwrap().to_owned()
    }

    /// A new admin's token.
    pub async fn admin(&self) -> String {
        let token = self.someone("admin@example.org").await;
        let sql = "UPDATE account SET is_admin = true WHERE email = 'admin@example.org'";
        sqlx::query(sql).execute(&self.pool).await.unwrap();
        token
    }

    /// What admins did, oldest first.
    pub async fn admin_actions(&self) -> Vec<String> {
        sqlx::query_scalar("SELECT action FROM admin_action ORDER BY id")
            .fetch_all(&self.pool)
            .await
            .unwrap()
    }

    /// The service's database and clock, for a worker beside it.
    pub fn insides(&self) -> (Database, Arc<dyn Clock>) {
        (Database::from(self.pool.clone()), self.clock.clone())
    }

    /// What the account with `token` was told, newest first.
    pub async fn told(&self, token: &str) -> Vec<String> {
        let list = self.ask("GET /api/v1/me/notifications", token, Value::Null).await;
        let list = list.expect(StatusCode::OK);
        let entries = list["data"].as_array().unwrap().iter();
        entries
            .map(|entry| entry["kind"].as_str().unwrap().to_owned())
            .collect()
    }

    /// The token of a new account with an approved shop.
    pub async fn vendor(&self, name: &str) -> String {
        let token = self.someone(&format!("{}@example.org", name.replace(' ', "."))).await;
        let shop = self.ask("POST /api/v1/vendors", &token, json!({ "name": name })).await;
        let id = shop.expect(StatusCode::CREATED)["id"].as_i64();
        let sql = "UPDATE vendor SET status = 'approved' WHERE id = $1";
        sqlx::query(sql).bind(id).execute(&self.pool).await.unwrap();
        token
    }

    /// The terms of a preorder that closes in a week, with `changes`.
    pub fn terms(changes: Value) -> Value {
        let mut terms =
            json!({ "title": "Caixa", "description": "Trinta e seis sobres", "closes_at": "2024-10-11T00:00:00Z" });
        let Value::Object(changes) = changes else {
            panic!("not an object")
        };
        terms.as_object_mut().unwrap().extend(changes);
        terms
    }

    /// The number of a new draft.
    pub async fn draft(&self, vendor: &str, changes: Value) -> i64 {
        let reply = self.ask("POST /api/v1/preorders", vendor, Self::terms(changes)).await;
        reply.expect(StatusCode::CREATED)["id"].as_i64().unwrap()
    }

    /// The number of a new open preorder.
    pub async fn open(&self, vendor: &str, changes: Value) -> i64 {
        let id = self.draft(vendor, changes).await;
        let route = format!("POST /api/v1/preorders/{id}/status");
        self.ask(&route, vendor, json!({ "status": "open" }))
            .await
            .expect(StatusCode::OK);
        id
    }
}
