/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:17:59.689124
+ Revised: 	2026/12/25 17:55:32.586819
*/

//! Preorders: who writes, sees and moves them, and what can change when.

use axum::http::StatusCode;
use proptest::prelude::*;
use serde_json::{Value, json};
use sqlx::PgPool;
use time::Duration;

use crate::support::Service;

const STATUSES: [&str; 7] = [
    "draft",
    "open",
    "closed",
    "ordered",
    "arrived",
    "fulfilled",
    "cancelled",
];

fn next(status: &str) -> &'static [&'static str] {
    match status {
        "draft" => &["open", "cancelled"],
        "open" => &["closed", "cancelled"],
        "closed" => &["ordered", "cancelled"],
        "ordered" => &["arrived", "cancelled"],
        "arrived" => &["fulfilled", "cancelled"],
        _ => &[],
    }
}

/// The moves from a draft to `status`.
fn way_to(status: &str) -> Vec<&'static str> {
    match status {
        "cancelled" => vec!["cancelled"],
        status => {
            let last = STATUSES.iter().position(|each| *each == status).unwrap();
            STATUSES[1..=last].to_vec()
        }
    }
}

async fn step(service: &Service, token: &str, (id, status): (i64, &str)) -> crate::support::Reply {
    let route = format!("POST /api/v1/preorders/{id}/status");
    service.ask(&route, token, json!({ "status": status })).await
}

async fn read(service: &Service, token: &str, id: i64) -> crate::support::Reply {
    service
        .ask(&format!("GET /api/v1/preorders/{id}"), token, Value::Null)
        .await
}

async fn edit(service: &Service, token: &str, (id, changes): (i64, Value)) -> crate::support::Reply {
    service
        .ask(&format!("PATCH /api/v1/preorders/{id}"), token, changes)
        .await
}

/// The numbers in a list.
async fn listed(service: &Service, token: &str, query: &str) -> Vec<i64> {
    let route = format!("GET /api/v1/preorders{query}");
    let body = service.ask(&route, token, Value::Null).await.expect(StatusCode::OK);
    let entries = body["data"].as_array().unwrap();
    entries.iter().map(|entry| entry["id"].as_i64().unwrap()).collect()
}

#[sqlx::test(migrations = false)]
async fn each_status_moves_only_where_the_table_says(pool: PgPool) {
    let service = Service::new(pool).await;
    let vendor = service.vendor("A Tenda").await;
    for from in STATUSES {
        for to in STATUSES {
            let id = service.draft(&vendor, json!({})).await;
            for status in way_to(from) {
                step(&service, &vendor, (id, status)).await.expect(StatusCode::OK);
            }
            let reply = step(&service, &vendor, (id, to)).await;
            if next(from).contains(&to) {
                let body = reply.expect(StatusCode::OK);
                assert_eq!(
                    (&body["status"], &body["next_statuses"]),
                    (&json!(to), &json!(next(to)))
                );
            } else {
                let message = reply.body["error"]["message"].as_str().unwrap().to_owned();
                assert!(next(from).iter().all(|status| message.contains(status)), "{message}");
                reply.refused(StatusCode::CONFLICT, "status_not_allowed");
            }
        }
    }
}

#[sqlx::test(migrations = false)]
async fn random_moves_never_leave_the_table(pool: PgPool) {
    let service = Service::new(pool).await;
    let vendor = service.vendor("A Tenda").await;
    let handle = tokio::runtime::Handle::current();
    let check = move || {
        let mut runner = proptest::test_runner::TestRunner::new(ProptestConfig::with_cases(16));
        let moves = prop::collection::vec(prop::sample::select(STATUSES.to_vec()), 1..10);
        runner.run(&moves, |moves| {
            let id = handle.block_on(service.draft(&vendor, json!({})));
            let mut now = "draft";
            for wanted in moves {
                let reply = handle.block_on(step(&service, &vendor, (id, wanted)));
                prop_assert_eq!(reply.status == StatusCode::OK, next(now).contains(&wanted));
                now = if reply.status == StatusCode::OK { wanted } else { now };
                let body = handle.block_on(read(&service, &vendor, id)).expect(StatusCode::OK);
                prop_assert_eq!(&body["status"], now);
            }
            Ok(())
        })
    };
    tokio::task::spawn_blocking(check).await.unwrap().unwrap();
}

#[sqlx::test(migrations = false)]
async fn an_open_preorder_closes_itself_at_its_deadline(pool: PgPool) {
    let service = Service::new(pool).await;
    let vendor = service.vendor("A Tenda").await;
    let id = service.open(&vendor, json!({})).await;
    service.wait(Duration::days(7) - Duration::seconds(1));
    assert_eq!(read(&service, "", id).await.body["status"], "open");
    service.wait(Duration::seconds(1));
    let late = edit(&service, &vendor, (id, json!({ "title": "Outra" }))).await;
    late.refused(StatusCode::CONFLICT, "not_editable");
    service.wait(Duration::days(1));
    assert_eq!(listed(&service, "", "?status=closed").await, [id]);
    let route = format!("GET /api/v1/preorders/{id}/history");
    let history = service.ask(&route, "", Value::Null).await.expect(StatusCode::OK);
    let closed = json!({ "status": "closed", "note": null, "changed_at": "2024-10-11T00:00:00Z" });
    assert_eq!(
        (history["data"].as_array().unwrap().len(), &history["data"][1]),
        (2, &closed)
    );
}

#[sqlx::test(migrations = false)]
async fn a_draft_past_its_deadline_cannot_open(pool: PgPool) {
    let service = Service::new(pool).await;
    let vendor = service.vendor("A Tenda").await;
    let id = service.draft(&vendor, json!({})).await;
    service.wait(Duration::days(7));
    let late = step(&service, &vendor, (id, "open")).await;
    late.refused(StatusCode::CONFLICT, "deadline_passed");
    let later = json!({ "closes_at": "2024-12-01T21:00:00+01:00" });
    let edited = edit(&service, &vendor, (id, later)).await.expect(StatusCode::OK);
    assert_eq!(edited["closes_at"], "2024-12-01T20:00:00Z");
    step(&service, &vendor, (id, "open")).await.expect(StatusCode::OK);
}

#[sqlx::test(migrations = false)]
async fn edits_keep_what_is_not_sent_and_empty_what_is_null(pool: PgPool) {
    let service = Service::new(pool).await;
    let vendor = service.vendor("A Tenda").await;
    let terms =
        json!({ "unit_price_cents": 1200, "currency": "EUR", "total_quantity": 40, "expected_on": "2025-02-01" });
    let id = service.draft(&vendor, terms).await;
    let changes = json!({ "title": " Outra ", "total_quantity": null, "expected_on": null });
    let edited = edit(&service, &vendor, (id, changes)).await.expect(StatusCode::OK);
    assert_eq!(edited["title"], "Outra");
    assert_eq!(
        (&edited["total_quantity"], &edited["expected_on"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(
        (&edited["unit_price_cents"], &edited["currency"]),
        (&json!(1200), &json!("EUR"))
    );
    let half = edit(&service, &vendor, (id, json!({ "currency": null }))).await;
    half.refused(StatusCode::UNPROCESSABLE_ENTITY, "invalid_price");
    let bad = edit(&service, &vendor, (id, json!({ "expected_on": "mañá" }))).await;
    bad.refused(StatusCode::BAD_REQUEST, "bad_request");
}

#[sqlx::test(migrations = false)]
async fn the_total_changes_until_the_units_arrive(pool: PgPool) {
    let service = Service::new(pool).await;
    let vendor = service.vendor("A Tenda").await;
    let id = service.open(&vendor, json!({ "total_quantity": 40 })).await;
    let to = |total: i64| (id, json!({ "total_quantity": total }));
    edit(&service, &vendor, to(30)).await.expect(StatusCode::OK);
    step(&service, &vendor, (id, "closed")).await.expect(StatusCode::OK);
    for (status, total) in [("ordered", 29), ("arrived", 31)] {
        edit(&service, &vendor, to(total)).await.expect(StatusCode::OK);
        step(&service, &vendor, (id, status)).await.expect(StatusCode::OK);
    }
    let late = edit(&service, &vendor, to(32)).await;
    late.refused(StatusCode::CONFLICT, "not_editable");
}

#[sqlx::test(migrations = false)]
async fn only_the_vendor_sees_a_draft_and_changes_a_preorder(pool: PgPool) {
    let service = Service::new(pool).await;
    let vendor = service.vendor("A Tenda").await;
    let other = service.vendor("Outra Tenda").await;
    let id = service.draft(&vendor, json!({})).await;
    for stranger in ["", &other] {
        read(&service, stranger, id)
            .await
            .refused(StatusCode::NOT_FOUND, "not_found");
        assert!(listed(&service, stranger, "").await.is_empty());
    }
    let hidden = step(&service, &other, (id, "open")).await;
    hidden.refused(StatusCode::NOT_FOUND, "not_found");
    assert_eq!(listed(&service, &vendor, "").await, [id]);
    step(&service, &vendor, (id, "open")).await.expect(StatusCode::OK);
    step(&service, &other, (id, "closed"))
        .await
        .refused(StatusCode::FORBIDDEN, "forbidden");
    let theirs = edit(&service, &other, (id, json!({ "title": "Miña" }))).await;
    theirs.refused(StatusCode::FORBIDDEN, "forbidden");
    let seen = read(&service, &other, id).await.expect(StatusCode::OK);
    assert!(seen.get("next_statuses").is_none());
    step(&service, "", (id, "closed"))
        .await
        .refused(StatusCode::UNAUTHORIZED, "signed_out");
}

#[sqlx::test(migrations = false)]
async fn a_suspended_vendor_is_hidden_and_cannot_publish(pool: PgPool) {
    let service = Service::new(pool).await;
    let buyer = service.someone("buyer@example.org").await;
    let nobody = service
        .ask("POST /api/v1/preorders", &buyer, Service::terms(json!({})))
        .await;
    nobody.refused(StatusCode::FORBIDDEN, "vendor_not_approved");
    let vendor = service.vendor("A Tenda").await;
    let id = service.open(&vendor, json!({})).await;
    let holder = service.someone("holder@example.org").await;
    let route = format!("PUT /api/v1/preorders/{id}/reservation");
    let placed = service.ask(&route, &holder, json!({ "quantity": 1 })).await;
    placed.expect(StatusCode::OK);
    sqlx::query("UPDATE vendor SET status = 'suspended'")
        .execute(&service.pool)
        .await
        .unwrap();
    read(&service, &buyer, id)
        .await
        .refused(StatusCode::NOT_FOUND, "not_found");
    read(&service, &holder, id).await.expect(StatusCode::OK);
    assert!(listed(&service, &buyer, "").await.is_empty());
    read(&service, &vendor, id).await.expect(StatusCode::OK);
    let closing = step(&service, &vendor, (id, "closed")).await;
    closing.refused(StatusCode::FORBIDDEN, "vendor_not_approved");
}

#[sqlx::test(migrations = false)]
async fn lists_go_newest_first_in_pages_and_by_filter(pool: PgPool) {
    let service = Service::new(pool).await;
    let one = service.vendor("A Tenda").await;
    let two = service.vendor("Outra Tenda").await;
    let mut ids = Vec::new();
    for vendor in [&one, &two, &one] {
        ids.push(service.open(vendor, json!({})).await);
    }
    step(&service, &one, (ids[2], "closed")).await.expect(StatusCode::OK);
    assert_eq!(listed(&service, "", "?limit=2").await, [ids[2], ids[1]]);
    assert_eq!(
        listed(&service, "", &format!("?limit=2&after={}", ids[1])).await,
        [ids[0]]
    );
    assert_eq!(listed(&service, "", "?status=open").await, [ids[1], ids[0]]);
    assert_eq!(listed(&service, "", "?status=ordered,closed").await, [ids[2]]);
    assert_eq!(listed(&service, "", "?status=open,closed&limit=1").await, [ids[2]]);
    let unknown = service
        .ask("GET /api/v1/preorders?status=open,lost", "", Value::Null)
        .await;
    unknown.refused(StatusCode::BAD_REQUEST, "bad_request");
    let body = read(&service, "", ids[0]).await.expect(StatusCode::OK);
    let theirs = format!("?vendor={}&status=open", body["vendor"]);
    assert_eq!(listed(&service, "", &theirs).await, [ids[0]]);
    let whole = service
        .ask("GET /api/v1/preorders?expand=vendor", "", Value::Null)
        .await;
    assert_eq!(whole.expect(StatusCode::OK)["data"][0]["vendor"]["name"], "A Tenda");
    let wide = service.ask("GET /api/v1/preorders?limit=101", "", Value::Null).await;
    wide.refused(StatusCode::UNPROCESSABLE_ENTITY, "invalid_limit");
}

#[sqlx::test(migrations = false)]
async fn a_note_is_kept_in_the_history(pool: PgPool) {
    let service = Service::new(pool).await;
    let vendor = service.vendor("A Tenda").await;
    let id = service.open(&vendor, json!({})).await;
    let route = format!("POST /api/v1/preorders/{id}/status");
    let body = json!({ "status": "cancelled", "note": " Non chega " });
    service.ask(&route, &vendor, body).await.expect(StatusCode::OK);
    let history = service
        .ask(&format!("GET /api/v1/preorders/{id}/history"), "", Value::Null)
        .await;
    let history = history.expect(StatusCode::OK);
    let seen: Vec<_> = history["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|each| (&each["status"], &each["note"]))
        .collect();
    assert_eq!(
        seen,
        [
            (&json!("open"), &Value::Null),
            (&json!("cancelled"), &json!("Non chega"))
        ]
    );
    let long = json!({ "status": "open", "note": "a".repeat(501) });
    service
        .ask(&route, &vendor, long)
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "invalid_note");
}

#[sqlx::test(migrations = false)]
async fn a_cancelled_draft_stays_hidden_and_a_cancelled_preorder_does_not(pool: PgPool) {
    let service = Service::new(pool).await;
    let vendor = service.vendor("A Tenda").await;
    let draft = service.draft(&vendor, json!({})).await;
    let opened = service.open(&vendor, json!({})).await;
    for id in [draft, opened] {
        step(&service, &vendor, (id, "cancelled")).await.expect(StatusCode::OK);
    }
    read(&service, "", draft)
        .await
        .refused(StatusCode::NOT_FOUND, "not_found");
    read(&service, "", opened).await.expect(StatusCode::OK);
    assert_eq!(listed(&service, "", "").await, [opened]);
    assert_eq!(listed(&service, &vendor, "").await, [opened, draft]);
}

#[sqlx::test(migrations = false)]
async fn a_search_looks_in_titles_and_shop_names(pool: PgPool) {
    let service = Service::new(pool).await;
    let vendor = service.vendor("Tenda").await;
    sqlx::query("UPDATE vendor SET name = 'Xogos ÑU'")
        .execute(&service.pool)
        .await
        .unwrap();
    let one = service.open(&vendor, json!({ "title": "Caixa 100%_nova" })).await;
    let two = service.open(&vendor, json!({ "title": "Outra" })).await;
    assert_eq!(listed(&service, "", "?search=100%25_").await, [one]);
    assert_eq!(listed(&service, "", "?search=OUTRA").await, [two]);
    assert_eq!(listed(&service, "", "?search=%C3%B1u").await, [two, one]);
    assert!(listed(&service, "", "?search=nada").await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn dates_no_answer_could_carry_are_refused(pool: PgPool) {
    let service = Service::new(pool).await;
    let vendor = service.vendor("A Tenda").await;
    for closes_at in ["0000-01-01T00:00:00+01:00", "9999-12-31T23:59:59-01:00"] {
        let terms = Service::terms(json!({ "closes_at": closes_at }));
        let reply = service.ask("POST /api/v1/preorders", &vendor, terms).await;
        reply.refused(StatusCode::UNPROCESSABLE_ENTITY, "invalid_date");
    }
}
