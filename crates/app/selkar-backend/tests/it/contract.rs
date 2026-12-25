/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:03:07.380916
+ Revised: 	2026/12/25 17:55:32.509097
*/

//! Each kind of answer is exactly the file in `contract/`, which the app tests against too. `SELKAR_WRITE_CONTRACT=1`
//! writes the files instead; look at the difference before committing it.

use std::fs;
use std::path::Path;

use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::support::{PASSWORD, Service};

fn matches(name: &str, mut answer: Value) {
    if let Some(token) = answer.get_mut("token") {
        assert_eq!(token.as_str().unwrap().len(), 43);
        *token = json!("<token>");
    }
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../contract")
        .join(name);
    if std::env::var_os("SELKAR_WRITE_CONTRACT").is_some() {
        fs::write(&file, format!("{answer:#}\n")).unwrap();
    }
    let golden: Value = serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap();
    assert_eq!(answer, golden, "{name}");
}

#[sqlx::test(migrations = false)]
async fn account_answers_are_the_ones_in_the_contract(pool: PgPool) {
    let service = Service::new(pool).await;
    service.sign_up("owner@example.org").await.expect(StatusCode::CREATED);
    let signed_in = service.sign_in("owner@example.org", PASSWORD).await;
    let signed_in = signed_in.expect(StatusCode::CREATED);
    let token = signed_in["token"].as_str().unwrap().to_owned();
    matches("session.json", signed_in);
    let me = service.ask("GET /api/v1/me", &token, Value::Null).await;
    matches("account.json", me.expect(StatusCode::OK));
    let refused = service.sign_in("owner@example.org", "wrong password").await;
    matches("error.json", refused.expect(StatusCode::UNAUTHORIZED));
}

#[sqlx::test(migrations = false)]
async fn vendor_answers_are_the_ones_in_the_contract(pool: PgPool) {
    let service = Service::new(pool).await;
    let owner = service.someone("owner@example.org").await;
    let shop = json!({ "name": "A Tenda", "description": "Cartas" });
    let vendor = service.ask("POST /api/v1/vendors", &owner, shop).await;
    matches("vendor.json", vendor.expect(StatusCode::CREATED));
    let admin = service.admin().await;
    let list = "GET /api/v1/admin/vendors?status=pending&expand=account";
    let listed = service.ask(list, &admin, Value::Null).await;
    let found = "GET /api/v1/admin/accounts?email=owner@example.org";
    let found = service.ask(found, &admin, Value::Null).await;
    matches("account-for-admin.json", found.expect(StatusCode::OK));
    matches("vendors-expanded.json", listed.expect(StatusCode::OK));
    let approve = json!({ "status": "approved", "note": "Benvida" });
    let decided = service
        .ask("POST /api/v1/admin/vendors/1/status", &admin, approve)
        .await;
    decided.expect(StatusCode::OK);
    let public = service.ask("GET /api/v1/vendors/1", "", Value::Null).await;
    matches("vendor-public.json", public.expect(StatusCode::OK));
}

#[sqlx::test(migrations = false)]
async fn preorder_answers_are_the_ones_in_the_contract(pool: PgPool) {
    let service = Service::new(pool).await;
    let vendor = service.vendor("A Tenda").await;
    let terms = json!({
        "unit_price_cents": 12000, "currency": "EUR", "total_quantity": 40, "max_per_buyer": 4,
        "expected_on": "2025-02-01"
    });
    let id = service.open(&vendor, terms).await;
    let own = service
        .ask(&format!("GET /api/v1/preorders/{id}"), &vendor, Value::Null)
        .await;
    matches("preorder-own.json", own.expect(StatusCode::OK));
    let list = service
        .ask("GET /api/v1/preorders?expand=vendor", "", Value::Null)
        .await;
    matches("preorders-expanded.json", list.expect(StatusCode::OK));
    let route = format!("GET /api/v1/preorders/{id}/history");
    let history = service.ask(&route, "", Value::Null).await;
    matches("preorder-history.json", history.expect(StatusCode::OK));
}

#[sqlx::test(migrations = false)]
async fn sign_up_answers_are_the_ones_in_the_contract(pool: PgPool) {
    let service = Service::new(pool).await;
    let vendor = service.vendor("A Tenda").await;
    let id = service.open(&vendor, json!({ "max_per_buyer": 4 })).await;
    let buyer = service.someone("buyer@example.org").await;
    let wish = json!({ "quantity": 4 });
    let placed = service
        .ask(&format!("PUT /api/v1/preorders/{id}/reservation"), &buyer, wish)
        .await;
    placed.expect(StatusCode::OK);
    let sql = "UPDATE reservation SET number = 1"; // it is random
    sqlx::query(sql).execute(&service.pool).await.unwrap();
    let route = format!("GET /api/v1/preorders/{id}/reservation");
    let placed = service.ask(&route, &buyer, Value::Null).await;
    matches("reservation.json", placed.expect(StatusCode::OK));
    let mine = service
        .ask("GET /api/v1/me/reservations?expand=preorder", &buyer, Value::Null)
        .await;
    matches("reservations-with-preorder.json", mine.expect(StatusCode::OK));
    let route = format!("GET /api/v1/preorders/{id}/reservations");
    let theirs = service.ask(&route, &vendor, Value::Null).await;
    matches("reservations-for-vendor.json", theirs.expect(StatusCode::OK));
}

#[sqlx::test(migrations = false)]
async fn notification_answers_are_the_ones_in_the_contract(pool: PgPool) {
    let service = Service::new(pool).await;
    let vendor = service.vendor("A Tenda").await;
    let id = service.open(&vendor, json!({})).await;
    let buyer = service.someone("buyer@example.org").await;
    let wish = json!({ "quantity": 1 });
    let placed = service
        .ask(&format!("PUT /api/v1/preorders/{id}/reservation"), &buyer, wish)
        .await;
    placed.expect(StatusCode::OK);
    let over = json!({ "status": "cancelled" });
    let ended = service
        .ask(&format!("POST /api/v1/preorders/{id}/status"), &vendor, over)
        .await;
    ended.expect(StatusCode::OK);
    // as if the units had been cut before
    let sql = "INSERT INTO notification (account_id, kind, preorder_id, quantity, created_at) \
               SELECT account_id, 'share_changed', preorder_id, 2, created_at FROM notification";
    sqlx::query(sql).execute(&service.pool).await.unwrap();
    let list = service
        .ask("GET /api/v1/me/notifications?expand=preorder", &buyer, Value::Null)
        .await;
    matches("notifications.json", list.expect(StatusCode::OK));
    let unread = service
        .ask("GET /api/v1/me/notifications/unread", &buyer, Value::Null)
        .await;
    matches("notifications-unread.json", unread.expect(StatusCode::OK));
}
