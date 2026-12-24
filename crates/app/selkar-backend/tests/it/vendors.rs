/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:53.964476
+ Revised: 	2026/12/24 14:47:09.785552
*/

//! Applying as a vendor, being approved, and who sees what.

use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::support::Service;

async fn apply(service: &Service, token: &str, name: &str) -> Value {
    let body = json!({ "name": name, "description": "Cartas" });
    service
        .ask("POST /api/v1/vendors", token, body)
        .await
        .expect(StatusCode::CREATED)
}

async fn decide(service: &Service, admin: &str, id: &Value, status: &str) -> StatusCode {
    let route = format!("POST /api/v1/admin/vendors/{id}/status");
    service
        .ask(&route, admin, json!({ "status": status, "note": "Porque si" }))
        .await
        .status
}

#[sqlx::test(migrations = false)]
async fn a_vendor_is_seen_only_while_approved(pool: PgPool) {
    let service = Service::new(pool).await;
    let (admin, owner) = (service.admin().await, service.someone("owner@example.org").await);
    let vendor = apply(&service, &owner, "A Tenda").await;
    let (id, page) = (&vendor["id"], format!("GET /api/v1/vendors/{}", vendor["id"]));
    assert_eq!(vendor["status"], "pending");
    let steps = [
        ("approved", StatusCode::OK),
        ("suspended", StatusCode::NOT_FOUND),
        ("approved", StatusCode::OK),
    ];
    assert_eq!(service.ask(&page, "", Value::Null).await.status, StatusCode::NOT_FOUND);
    for (status, seen) in steps {
        assert_eq!(decide(&service, &admin, id, status).await, StatusCode::OK);
        assert_eq!(service.ask(&page, "", Value::Null).await.status, seen);
    }
    let public = service.ask(&page, "", Value::Null).await.body;
    assert_eq!(public, json!({ "id": id, "name": "A Tenda", "description": "Cartas" }));
    assert_eq!(
        service.admin_actions().await,
        ["vendor_approved", "vendor_suspended", "vendor_approved"]
    );
}

#[sqlx::test(migrations = false)]
async fn a_rejected_vendor_reads_why_edits_and_waits_again(pool: PgPool) {
    let service = Service::new(pool).await;
    let (admin, owner) = (service.admin().await, service.someone("owner@example.org").await);
    let vendor = apply(&service, &owner, "A Tenda").await;
    assert_eq!(
        decide(&service, &admin, &vendor["id"], "rejected").await,
        StatusCode::OK
    );
    let mine = service
        .ask("GET /api/v1/me/vendor", &owner, Value::Null)
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        (&mine["status"], &mine["status_note"]),
        (&json!("rejected"), &json!("Porque si"))
    );
    let route = format!("PATCH /api/v1/vendors/{}", vendor["id"]);
    let edited = service
        .ask(&route, &owner, json!({ "name": "A Boa Tenda" }))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        (&edited["status"], &edited["description"]),
        (&json!("pending"), &json!("Cartas"))
    );
}

#[sqlx::test(migrations = false)]
async fn decisions_that_make_no_sense_are_refused(pool: PgPool) {
    let service = Service::new(pool).await;
    let (admin, owner) = (service.admin().await, service.someone("owner@example.org").await);
    let vendor = apply(&service, &owner, "A Tenda").await;
    for status in ["pending", "suspended"] {
        assert_eq!(
            decide(&service, &admin, &vendor["id"], status).await,
            StatusCode::CONFLICT
        );
    }
    assert_eq!(
        decide(&service, &admin, &json!(999), "approved").await,
        StatusCode::NOT_FOUND
    );
    assert!(service.admin_actions().await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn one_shop_per_account_and_one_name_per_shop(pool: PgPool) {
    let service = Service::new(pool).await;
    let (one, other) = (
        service.someone("one@example.org").await,
        service.someone("other@example.org").await,
    );
    apply(&service, &one, "A Tenda").await;
    let second = service
        .ask("POST /api/v1/vendors", &one, json!({ "name": "Outra" }))
        .await;
    second.refused(StatusCode::CONFLICT, "already_vendor");
    let same = service
        .ask("POST /api/v1/vendors", &other, json!({ "name": "a tenda" }))
        .await;
    same.refused(StatusCode::CONFLICT, "name_taken");
    let blank = service
        .ask("POST /api/v1/vendors", &other, json!({ "name": " " }))
        .await;
    blank.refused(StatusCode::UNPROCESSABLE_ENTITY, "invalid_name");
    service
        .ask("GET /api/v1/me/vendor", &other, Value::Null)
        .await
        .expect(StatusCode::NOT_FOUND);
}

#[sqlx::test(migrations = false)]
async fn only_the_owner_edits(pool: PgPool) {
    let service = Service::new(pool).await;
    let (one, other) = (
        service.someone("one@example.org").await,
        service.someone("other@example.org").await,
    );
    let route = format!("PATCH /api/v1/vendors/{}", apply(&service, &one, "A Tenda").await["id"]);
    service
        .ask(&route, &other, json!({ "name": "Miña" }))
        .await
        .refused(StatusCode::FORBIDDEN, "forbidden");
    service
        .ask(&route, "", json!({ "name": "Miña" }))
        .await
        .refused(StatusCode::UNAUTHORIZED, "signed_out");
}

#[sqlx::test(migrations = false)]
async fn admins_page_through_the_waiting_vendors(pool: PgPool) {
    let service = Service::new(pool).await;
    let admin = service.admin().await;
    for name in ["one", "two", "three"] {
        let owner = service.someone(&format!("{name}@example.org")).await;
        apply(&service, &owner, name).await;
    }
    let list = "GET /api/v1/admin/vendors?status=pending&limit=2";
    let first = service.ask(list, &admin, Value::Null).await.expect(StatusCode::OK);
    assert_eq!(
        (&first["data"][0]["name"], &first["data"][1]["name"]),
        (&json!("one"), &json!("two"))
    );
    let next = format!("{list}&after={}", first["data"][1]["id"]);
    let rest = service.ask(&next, &admin, Value::Null).await.expect(StatusCode::OK);
    assert_eq!(
        (rest["data"].as_array().unwrap().len(), &rest["data"][0]["name"]),
        (1, &json!("three"))
    );
    let too_many = "GET /api/v1/admin/vendors?status=pending&limit=101";
    let reply = service.ask(too_many, &admin, Value::Null).await;
    reply.refused(StatusCode::UNPROCESSABLE_ENTITY, "invalid_limit");
    let nonsense = service
        .ask("GET /api/v1/admin/vendors?status=x", &admin, Value::Null)
        .await;
    nonsense.refused(StatusCode::BAD_REQUEST, "bad_request");
}

#[sqlx::test(migrations = false)]
async fn two_applications_at_once_make_one_shop(pool: PgPool) {
    let service = Service::new(pool).await;
    let owner = service.someone("owner@example.org").await;
    let one = service.ask("POST /api/v1/vendors", &owner, json!({ "name": "Unha" }));
    let other = service.ask("POST /api/v1/vendors", &owner, json!({ "name": "Outra" }));
    let (one, other) = tokio::join!(one, other);
    let one_won = one.status == StatusCode::CREATED;
    let (made, refused) = if one_won { (one, other) } else { (other, one) };
    made.expect(StatusCode::CREATED);
    refused.refused(StatusCode::CONFLICT, "already_vendor");
}

#[sqlx::test(migrations = false)]
async fn the_owner_is_a_number_unless_the_account_is_asked_for(pool: PgPool) {
    let service = Service::new(pool).await;
    let owner = service.someone("owner@example.org").await;
    apply(&service, &owner, "A Tenda").await;
    let plain = service.ask("GET /api/v1/me/vendor", &owner, Value::Null).await;
    let whole = service
        .ask("GET /api/v1/me/vendor?expand=account", &owner, Value::Null)
        .await;
    let (plain, whole) = (plain.expect(StatusCode::OK), whole.expect(StatusCode::OK));
    assert!(plain["account"].is_number());
    assert_eq!(whole["account"]["id"], plain["account"]);
}

#[sqlx::test(migrations = false)]
async fn an_account_in_the_record_cannot_be_deleted(pool: PgPool) {
    let service = Service::new(pool).await;
    let admin = service.admin().await;
    let owner = service.someone("owner@example.org").await;
    let vendor = apply(&service, &owner, "A Tenda").await;
    let route = format!("POST /api/v1/admin/vendors/{}/status", vendor["id"]);
    let decided = service.ask(&route, &admin, json!({ "status": "approved" })).await;
    decided.expect(StatusCode::OK);
    let delete = sqlx::query("DELETE FROM account WHERE email = $1").bind("admin@example.org");
    assert!(delete.execute(&service.pool).await.is_err());
    assert_eq!(service.admin_actions().await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn a_name_in_other_letter_case_is_the_same_name(pool: PgPool) {
    let service = Service::new(pool).await;
    let one = service.someone("one@example.org").await;
    let two = service.someone("two@example.org").await;
    apply(&service, &one, "Ñandú").await;
    let taken = service
        .ask("POST /api/v1/vendors", &two, json!({ "name": "ÑANDÚ" }))
        .await;
    taken.refused(StatusCode::CONFLICT, "name_taken");
}
