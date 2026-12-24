/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 15:27:14.394680
+ Revised: 	2026/12/24 16:39:05.371380
*/

//! Who is told what, and which pushes go out.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use selkar_backend::worker::Worker;
use selkar_backend_accounts::AccountStore;
use selkar_backend_health::Later;
use selkar_backend_notifications::{MAX_ATTEMPTS, Push, PushError, PushSender};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::Duration;

use crate::support::Service;

/// Keeps what it was asked to send, and answers with `replies` first.
#[derive(Default)]
struct Phones {
    sent: Mutex<Vec<Push>>,
    replies: Mutex<VecDeque<PushError>>,
}

impl PushSender for Phones {
    fn send<'a>(&'a self, push: &'a Push) -> Later<'a, Result<(), PushError>> {
        self.sent.lock().unwrap().push(push.clone());
        let reply = self.replies.lock().unwrap().pop_front();
        Box::pin(async move { reply.map_or(Ok(()), Err) })
    }
}

impl Phones {
    fn failing(times: usize, error: PushError) -> Arc<Self> {
        let phones = Self::default();
        phones.replies.lock().unwrap().extend(vec![error; times]);
        Arc::new(phones)
    }

    /// The phones and kinds pushed to since the last look.
    fn take(&self) -> Vec<(String, &'static str)> {
        let mut sent: Vec<_> = self
            .sent
            .lock()
            .unwrap()
            .drain(..)
            .map(|push| (push.token, push.kind.as_str()))
            .collect();
        sent.sort();
        sent
    }
}

fn worker(service: &Service, phones: &Arc<Phones>) -> Worker {
    let (database, clock) = service.insides();
    Worker {
        database,
        sender: Some(phones.clone()),
        clock,
    }
}

async fn act(service: &Service, token: &str, (route, body): (String, Value)) -> Value {
    service.ask(&route, token, body).await.expect(StatusCode::OK)
}

async fn step(service: &Service, vendor: &str, (id, status): (i64, &str)) {
    let route = format!("POST /api/v1/preorders/{id}/status");
    act(service, vendor, (route, json!({ "status": status }))).await;
}

async fn sign_up(service: &Service, buyer: &str, (id, quantity): (i64, i32)) -> i64 {
    let route = format!("PUT /api/v1/preorders/{id}/reservation");
    let placed = act(service, buyer, (route, json!({ "quantity": quantity }))).await;
    placed["id"].as_i64().unwrap()
}

async fn allocate(service: &Service, vendor: &str, (id, grants): (i64, &[(i64, i32)])) {
    let grants: Vec<_> = grants
        .iter()
        .map(|(each, units)| json!({ "reservation": each, "quantity": units }))
        .collect();
    let route = format!("PUT /api/v1/preorders/{id}/allocation");
    act(service, vendor, (route, json!({ "grants": grants }))).await;
}

async fn register(service: &Service, token: &str, phone: &str) {
    let reply = service
        .ask("PUT /api/v1/me/push-device", token, json!({ "token": phone }))
        .await;
    reply.expect(StatusCode::NO_CONTENT);
}

async fn unread(service: &Service, token: &str) -> i64 {
    let reply = service
        .ask("GET /api/v1/me/notifications/unread", token, Value::Null)
        .await;
    reply.expect(StatusCode::OK)["count"].as_i64().unwrap()
}

#[sqlx::test(migrations = false)]
async fn buyers_hear_what_they_got_and_where_it_is(pool: PgPool) {
    let service = Service::new(pool).await;
    let vendor = service.vendor("A Tenda").await;
    let id = service.open(&vendor, json!({ "max_per_buyer": 4 })).await;
    let mut buyers = Vec::new();
    for name in ["full", "part", "none", "gone"] {
        let token = service.someone(&format!("{name}@example.org")).await;
        let reservation = sign_up(&service, &token, (id, 4)).await;
        buyers.push((token, reservation));
    }
    step(&service, &vendor, (id, "closed")).await;
    let grants = [(buyers[0].1, 4), (buyers[1].1, 2), (buyers[2].1, 0), (buyers[3].1, 1)];
    allocate(&service, &vendor, (id, &grants)).await;
    allocate(&service, &vendor, (id, &grants)).await;
    let route = format!("POST /api/v1/preorders/{id}/reservations/bulk-status");
    let body = json!({ "reservations": [buyers[3].1], "status": "cancelled_by_vendor" });
    act(&service, &vendor, (route, body)).await;
    step(&service, &vendor, (id, "ordered")).await;
    step(&service, &vendor, (id, "arrived")).await;
    step(&service, &vendor, (id, "cancelled")).await;
    let expected: [&[&str]; 4] = [
        &["preorder_cancelled", "arrived", "ordered", "granted"],
        &["preorder_cancelled", "arrived", "ordered", "granted_partly"],
        &["preorder_cancelled", "refused"],
        &["sign_up_cancelled", "granted_partly"],
    ];
    for ((token, _), expected) in buyers.iter().zip(expected) {
        assert_eq!(service.told(token).await, expected);
    }
    assert!(service.told(&vendor).await.is_empty(), "the vendor did all that");
}

#[sqlx::test(migrations = false)]
async fn vendors_hear_what_happens_without_them(pool: PgPool) {
    let service = Service::new(pool).await;
    let vendor = service.vendor("A Tenda").await;
    let id = service.open(&vendor, json!({ "total_quantity": 1 })).await;
    let buyer = service.someone("buyer@example.org").await;
    let reservation = sign_up(&service, &buyer, (id, 1)).await;
    service.wait(Duration::days(7));
    worker(&service, &Arc::default()).round().await.unwrap();
    allocate(&service, &vendor, (id, &[(reservation, 1)])).await;
    let late = service.someone("late@example.org").await;
    let sql = "UPDATE account SET kind = 'priority' WHERE email = 'late@example.org'";
    sqlx::query(sql).execute(&service.pool).await.unwrap();
    sign_up(&service, &late, (id, 1)).await;
    act(
        &service,
        &buyer,
        (format!("POST /api/v1/preorders/{id}/reservation/decline"), Value::Null),
    )
    .await;
    let expected = ["declined", "over_stock", "late_priority", "sign_ups_closed"];
    assert_eq!(service.told(&vendor).await, expected);
}

#[sqlx::test(migrations = false)]
async fn admins_hear_of_applications_and_owners_of_decisions(pool: PgPool) {
    let service = Service::new(pool).await;
    let admin = service.admin().await;
    let owner = service.someone("owner@example.org").await;
    let made = service
        .ask("POST /api/v1/vendors", &owner, json!({ "name": "A Tenda" }))
        .await;
    let id = made.expect(StatusCode::CREATED)["id"].as_i64().unwrap();
    let decide = |status: &str| {
        (
            format!("POST /api/v1/admin/vendors/{id}/status"),
            json!({ "status": status }),
        )
    };
    act(&service, &admin, decide("rejected")).await;
    act(
        &service,
        &owner,
        (
            format!("PATCH /api/v1/vendors/{id}"),
            json!({ "description": "Cartas" }),
        ),
    )
    .await;
    act(&service, &admin, decide("approved")).await;
    act(
        &service,
        &owner,
        (format!("PATCH /api/v1/vendors/{id}"), json!({ "description": "Xogos" })),
    )
    .await;
    act(&service, &admin, decide("suspended")).await;
    assert_eq!(service.told(&admin).await, ["new_application", "new_application"]);
    assert_eq!(
        service.told(&owner).await,
        ["shop_suspended", "shop_approved", "shop_rejected"]
    );
}

#[sqlx::test(migrations = false)]
async fn a_refused_change_tells_nobody(pool: PgPool) {
    let service = Service::new(pool).await;
    let vendor = service.vendor("A Tenda").await;
    let id = service
        .open(&vendor, json!({ "total_quantity": 1, "max_per_buyer": 2 }))
        .await;
    let buyer = service.someone("buyer@example.org").await;
    let reservation = sign_up(&service, &buyer, (id, 2)).await;
    step(&service, &vendor, (id, "closed")).await;
    let grants = json!({ "grants": [{ "reservation": reservation, "quantity": 2 }] });
    let over = service
        .ask(&format!("PUT /api/v1/preorders/{id}/allocation"), &vendor, grants)
        .await;
    over.refused(StatusCode::CONFLICT, "over_stock");
    assert!(service.told(&buyer).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn entries_are_read_one_by_one_or_up_to_one(pool: PgPool) {
    let service = Service::new(pool).await;
    let (admin, other) = (service.admin().await, service.someone("other@example.org").await);
    for name in ["one", "two", "three"] {
        let owner = service.someone(&format!("{name}@example.org")).await;
        let made = service
            .ask("POST /api/v1/vendors", &owner, json!({ "name": name }))
            .await;
        made.expect(StatusCode::CREATED);
    }
    assert_eq!((unread(&service, &admin).await, unread(&service, &other).await), (3, 0));
    let read = |body: Value| service.ask("POST /api/v1/me/notifications/read", &admin, body);
    let list = service
        .ask("GET /api/v1/me/notifications", &admin, Value::Null)
        .await
        .expect(StatusCode::OK);
    let id = |place: usize| list["data"][place]["id"].as_i64().unwrap();
    let theirs = service
        .ask(
            "POST /api/v1/me/notifications/read",
            &other,
            json!({ "through": id(0) }),
        )
        .await;
    theirs.expect(StatusCode::NO_CONTENT);
    assert_eq!(unread(&service, &admin).await, 3, "only one's own");
    read(json!({ "ids": [id(0)] })).await.expect(StatusCode::NO_CONTENT);
    assert_eq!(unread(&service, &admin).await, 2);
    read(json!({ "through": id(2) })).await.expect(StatusCode::NO_CONTENT);
    assert_eq!(unread(&service, &admin).await, 1);
    read(json!({ "all": true }))
        .await
        .refused(StatusCode::BAD_REQUEST, "bad_request");
}

#[sqlx::test(migrations = false)]
async fn pushes_go_to_the_phones_that_want_them(pool: PgPool) {
    let service = Service::new(pool).await;
    let phones = Arc::<Phones>::default();
    let worker = worker(&service, &phones);
    let admin = service.admin().await;
    register(&service, &admin, "old").await;
    register(&service, &admin, "new").await;
    let owner = service.someone("owner@example.org").await;
    let made = service
        .ask("POST /api/v1/vendors", &owner, json!({ "name": "A Tenda" }))
        .await;
    made.expect(StatusCode::CREATED);
    worker.round().await.unwrap();
    worker.round().await.unwrap();
    assert_eq!(
        phones.take(),
        [("new".into(), "new_application")],
        "once, to the phone's newest token"
    );
    register(&service, &owner, "new").await;
    let muted = json!({ "kinds": ["shop_rejected"] });
    let kept = service.ask("PUT /api/v1/me/push-opt-outs", &owner, muted.clone()).await;
    assert_eq!(kept.expect(StatusCode::OK), muted);
    let decide = |status: &str| {
        (
            "POST /api/v1/admin/vendors/1/status".to_owned(),
            json!({ "status": status }),
        )
    };
    act(&service, &admin, decide("rejected")).await;
    act(&service, &admin, decide("approved")).await;
    worker.round().await.unwrap();
    assert_eq!(
        phones.take(),
        [("new".into(), "shop_approved")],
        "the phone changed hands"
    );
    assert_eq!(service.told(&owner).await.len(), 2, "the list has both");
    let out = service
        .ask("DELETE /api/v1/sessions/current", &owner, Value::Null)
        .await;
    out.expect(StatusCode::NO_CONTENT);
    act(&service, &admin, decide("suspended")).await;
    worker.round().await.unwrap();
    assert!(phones.take().is_empty(), "nobody is signed in on that phone");
}

#[sqlx::test(migrations = false)]
async fn a_failed_push_is_tried_again_later_and_then_given_up(pool: PgPool) {
    let service = Service::new(pool).await;
    let phones = Phones::failing(99, PushError::Failed("down".into()));
    let worker = worker(&service, &phones);
    let admin = service.admin().await;
    register(&service, &admin, "phone").await;
    let owner = service.someone("owner@example.org").await;
    let made = service
        .ask("POST /api/v1/vendors", &owner, json!({ "name": "A Tenda" }))
        .await;
    made.expect(StatusCode::CREATED);
    worker.round().await.unwrap();
    worker.round().await.unwrap();
    assert_eq!(phones.take().len(), 1, "not again at once");
    for _ in 0..20 {
        service.wait(Duration::minutes(40));
        worker.round().await.unwrap();
    }
    assert_eq!(phones.take().len(), usize::try_from(MAX_ATTEMPTS).unwrap() - 1);
}

#[sqlx::test(migrations = false)]
async fn a_phone_that_is_gone_is_forgotten(pool: PgPool) {
    let service = Service::new(pool).await;
    let phones = Phones::failing(1, PushError::Gone);
    let worker = worker(&service, &phones);
    let admin = service.admin().await;
    register(&service, &admin, "phone").await;
    for name in ["one", "two"] {
        let owner = service.someone(&format!("{name}@example.org")).await;
        let made = service
            .ask("POST /api/v1/vendors", &owner, json!({ "name": name }))
            .await;
        made.expect(StatusCode::CREATED);
        worker.round().await.unwrap();
    }
    assert_eq!(phones.take().len(), 1);
    let bad = service
        .ask("PUT /api/v1/me/push-device", &admin, json!({ "token": "" }))
        .await;
    bad.refused(StatusCode::UNPROCESSABLE_ENTITY, "invalid_token");
}

#[sqlx::test(migrations = false)]
async fn a_change_wakes_the_sleeping_worker(pool: PgPool) {
    let service = Service::new(pool).await;
    let phones = Arc::<Phones>::default();
    let admin = service.admin().await;
    register(&service, &admin, "phone").await;
    let running = tokio::spawn(worker(&service, &phones).run());
    let listening = "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND query LIKE 'LISTEN%'";
    let patience = std::time::Duration::from_secs(20);
    let pushed = async {
        while sqlx::query_scalar::<_, i64>(listening)
            .fetch_one(&service.pool)
            .await
            .unwrap()
            == 0
        {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        let owner = service.someone("owner@example.org").await;
        let made = service
            .ask("POST /api/v1/vendors", &owner, json!({ "name": "A Tenda" }))
            .await;
        made.expect(StatusCode::CREATED);
        while phones.sent.lock().unwrap().is_empty() {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(patience, pushed)
        .await
        .expect("the worker woke up");
    running.abort();
}

#[sqlx::test(migrations = false)]
async fn a_change_that_fails_after_telling_takes_it_back(pool: PgPool) {
    let service = Service::new(pool).await;
    let vendor = service.vendor("A Tenda").await;
    let id = service.open(&vendor, json!({})).await;
    let buyer = service.someone("buyer@example.org").await;
    sign_up(&service, &buyer, (id, 1)).await;
    let sql = "CREATE FUNCTION fail() RETURNS trigger LANGUAGE plpgsql AS 'BEGIN RAISE EXCEPTION ''no''; END'; \
               CREATE TRIGGER fail BEFORE UPDATE ON preorder FOR EACH ROW EXECUTE FUNCTION fail()";
    sqlx::raw_sql(sql).execute(&service.pool).await.unwrap();
    let route = format!("POST /api/v1/preorders/{id}/status");
    let failed = service.ask(&route, &vendor, json!({ "status": "cancelled" })).await;
    assert!(failed.status.is_server_error());
    assert!(service.told(&buyer).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn two_servers_never_send_the_same_push(pool: PgPool) {
    let service = Service::new(pool).await;
    let phones = Arc::<Phones>::default();
    let admin = service.admin().await;
    register(&service, &admin, "phone").await;
    for name in ["one", "two", "three", "four"] {
        let owner = service.someone(&format!("{name}@example.org")).await;
        let made = service
            .ask("POST /api/v1/vendors", &owner, json!({ "name": name }))
            .await;
        made.expect(StatusCode::CREATED);
    }
    let (one, two) = (worker(&service, &phones), worker(&service, &phones));
    let (one, two) = tokio::join!(one.round(), two.round());
    one.and(two).unwrap();
    assert_eq!(phones.take().len(), 4);
}

#[sqlx::test(migrations = false)]
async fn a_phone_stays_signed_in_for_a_year_and_other_sign_ins_for_a_month(pool: PgPool) {
    let service = Service::new(pool).await;
    let phones = Arc::<Phones>::default();
    let admin = service.admin().await;
    register(&service, &admin, "phone").await;
    let other = service.someone("other@example.org").await;
    service.wait(Duration::days(40));
    let (database, clock) = service.insides();
    let ended = service.ask("GET /api/v1/me", &other, Value::Null).await;
    ended.refused(StatusCode::UNAUTHORIZED, "signed_out");
    database.purge_sessions(clock.now()).await.unwrap();
    let owner = service.someone("owner@example.org").await;
    let made = service
        .ask("POST /api/v1/vendors", &owner, json!({ "name": "A Tenda" }))
        .await;
    made.expect(StatusCode::CREATED);
    worker(&service, &phones).round().await.unwrap();
    assert_eq!(phones.take().len(), 1, "the phone still hears");
    assert_eq!(unread(&service, &admin).await, 1);
    service.wait(Duration::days(365));
    let ended = service.ask("GET /api/v1/me", &admin, Value::Null).await;
    ended.refused(StatusCode::UNAUTHORIZED, "signed_out");
}
