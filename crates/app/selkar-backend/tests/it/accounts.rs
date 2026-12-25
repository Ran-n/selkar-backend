/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 13:02:53.446715
+ Revised: 	2026/12/25 17:55:32.468523
*/

//! Signing up, account types and who may change them.

use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::support::Service;

#[sqlx::test(migrations = false)]
async fn signing_up_makes_a_standard_account(pool: PgPool) {
    let service = Service::new(pool).await;
    let account = service
        .sign_up(" Someone@Example.org ")
        .await
        .expect(StatusCode::CREATED);
    assert_eq!(account["email"], "someone@example.org");
    assert_eq!(account["is_admin"], false);
    let sql = "SELECT kind FROM account";
    let kind: String = sqlx::query_scalar(sql).fetch_one(&service.pool).await.unwrap();
    assert_eq!(kind, "standard");
    assert!(account.get("password_hash").is_none());
}

#[sqlx::test(migrations = false)]
async fn one_email_has_one_account_whatever_its_case(pool: PgPool) {
    let service = Service::new(pool).await;
    service.sign_up("someone@example.org").await.expect(StatusCode::CREATED);
    service
        .sign_up("SOMEONE@example.org")
        .await
        .refused(StatusCode::CONFLICT, "email_taken");
}

#[sqlx::test(migrations = false)]
async fn what_cannot_be_kept_is_refused(pool: PgPool) {
    let service = Service::new(pool).await;
    let cases = [
        ("no address", "Uxía", "correct horse battery", "invalid_email"),
        ("a@example.org", " ", "correct horse battery", "invalid_display_name"),
        ("a@example.org", "Uxía", "elevenchars", "invalid_password"),
    ];
    for (email, display_name, password, code) in cases {
        let body = json!({ "email": email, "display_name": display_name, "password": password });
        let reply = service.ask("POST /api/v1/accounts", "", body).await;
        reply.refused(StatusCode::UNPROCESSABLE_ENTITY, code);
    }
    let reply = service
        .ask("POST /api/v1/accounts", "", json!({ "email": "a@example.org" }))
        .await;
    reply.refused(StatusCode::BAD_REQUEST, "bad_request");
    let reply = service.ask("POST /api/v1/accounts", "", Value::Null).await;
    reply.refused(StatusCode::UNSUPPORTED_MEDIA_TYPE, "not_json");
}

#[sqlx::test(migrations = false)]
async fn an_admin_gives_priority_and_it_is_recorded(pool: PgPool) {
    let service = Service::new(pool).await;
    let (admin, buyer) = (service.admin().await, service.someone("buyer@example.org").await);
    let found = service
        .ask(
            "GET /api/v1/admin/accounts?email=Buyer@example.org",
            &admin,
            Value::Null,
        )
        .await;
    let route = format!("PATCH /api/v1/admin/accounts/{}", found.expect(StatusCode::OK)["id"]);
    let changed = service
        .ask(&route, &admin, json!({ "kind": "priority" }))
        .await
        .expect(StatusCode::OK);
    assert_eq!(changed["kind"], "priority");
    let me = service
        .ask("GET /api/v1/me", &buyer, Value::Null)
        .await
        .expect(StatusCode::OK);
    assert!(me.get("kind").is_none(), "only admins are told");
    let shop = service
        .ask("POST /api/v1/vendors", &buyer, json!({ "name": "A Tenda" }))
        .await;
    shop.expect(StatusCode::CREATED);
    let route = "GET /api/v1/me/vendor?expand=account";
    let shop = service.ask(route, &buyer, Value::Null).await.expect(StatusCode::OK);
    assert_eq!(shop["account"]["email"], "buyer@example.org");
    assert!(shop["account"].get("kind").is_none());
    assert_eq!(service.admin_actions().await, ["account_priority"]);
}

#[sqlx::test(migrations = false)]
async fn admin_routes_refuse_everyone_else_and_unknown_accounts(pool: PgPool) {
    let service = Service::new(pool).await;
    let (admin, buyer) = (service.admin().await, service.someone("buyer@example.org").await);
    let routes = [
        ("GET /api/v1/admin/accounts?email=buyer@example.org", Value::Null),
        ("PATCH /api/v1/admin/accounts/1", json!({ "kind": "priority" })),
        ("GET /api/v1/admin/vendors?status=pending", Value::Null),
        ("POST /api/v1/admin/vendors/1/status", json!({ "status": "approved" })),
    ];
    for (route, body) in routes {
        service
            .ask(route, "", body.clone())
            .await
            .refused(StatusCode::UNAUTHORIZED, "signed_out");
        service
            .ask(route, &buyer, body)
            .await
            .refused(StatusCode::FORBIDDEN, "forbidden");
    }
    let missing = service
        .ask("GET /api/v1/admin/accounts?email=x@example.org", &admin, Value::Null)
        .await;
    missing.refused(StatusCode::NOT_FOUND, "not_found");
    let kind = json!({ "kind": "priority" });
    for (id, body, status, code) in [
        ("999", kind.clone(), StatusCode::NOT_FOUND, "not_found"),
        ("x", kind, StatusCode::NOT_FOUND, "not_found"),
        ("1", json!({ "kind": "royal" }), StatusCode::BAD_REQUEST, "bad_request"),
    ] {
        let reply = service
            .ask(&format!("PATCH /api/v1/admin/accounts/{id}"), &admin, body)
            .await;
        reply.refused(status, code);
    }
    assert!(service.admin_actions().await.is_empty());
}
