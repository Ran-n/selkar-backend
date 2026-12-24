/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:36:08.914285
+ Revised: 	2026/12/24 14:47:09.464396
*/

//! Sign-ups: who may sign up when, and how the units are shared out.

use axum::http::StatusCode;
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::support::{Reply, Service};

/// A shop with one open preorder.
struct Shop {
    service: Service,
    vendor: String,
    preorder: i64,
}

impl Shop {
    async fn new(pool: PgPool, terms: Value) -> Self {
        let service = Service::new(pool).await;
        let vendor = service.vendor("A Tenda").await;
        let preorder = service.open(&vendor, terms).await;
        Self {
            service,
            vendor,
            preorder,
        }
    }

    /// Asks `"METHOD rest"` about the preorder.
    async fn ask(&self, route: &str, token: &str, body: Value) -> Reply {
        let (method, rest) = route.split_once(' ').unwrap();
        let route = format!("{method} /api/v1/preorders/{}{rest}", self.preorder);
        self.service.ask(&route, token, body).await
    }

    async fn sign_up(&self, buyer: &str, quantity: i32) -> Reply {
        self.ask("PUT /reservation", buyer, json!({ "quantity": quantity }))
            .await
    }

    /// A new buyer who signed up, and the sign-up's number.
    async fn buyer(&self, name: &str, quantity: i32) -> (String, i64) {
        let token = self.service.someone(&format!("{name}@example.org")).await;
        let placed = self.sign_up(&token, quantity).await.expect(StatusCode::OK);
        (token, placed["id"].as_i64().unwrap())
    }

    /// A new priority account.
    async fn priority(&self, name: &str) -> String {
        let email = format!("{name}@example.org");
        let token = self.service.someone(&email).await;
        let sql = "UPDATE account SET kind = 'priority' WHERE email = $1";
        sqlx::query(sql).bind(email).execute(&self.service.pool).await.unwrap();
        token
    }

    async fn step(&self, status: &str) -> Reply {
        self.ask("POST /status", &self.vendor, json!({ "status": status }))
            .await
    }

    async fn allocate(&self, grants: &[(i64, i32)]) -> Reply {
        let grants: Vec<_> = grants
            .iter()
            .map(|(reservation, quantity)| json!({ "reservation": reservation, "quantity": quantity }))
            .collect();
        self.ask("PUT /allocation", &self.vendor, json!({ "grants": grants }))
            .await
    }

    async fn settle(&self, ids: &[i64], status: &str) -> Reply {
        let body = json!({ "reservations": ids, "status": status, "note": "Ola" });
        self.ask("POST /reservations/bulk-status", &self.vendor, body).await
    }

    /// Each sign-up's status and granted units, in the order they came.
    async fn standing(&self) -> Vec<(String, Option<i64>)> {
        let list = self.ask("GET /reservations", &self.vendor, Value::Null).await;
        let list = list.expect(StatusCode::OK);
        let entries = list["data"].as_array().unwrap().iter();
        entries
            .map(|each| {
                (
                    each["status"].as_str().unwrap().to_owned(),
                    each["granted_quantity"].as_i64(),
                )
            })
            .collect()
    }

    /// The units requested, granted and to get beyond the total.
    async fn tally(&self) -> [i64; 3] {
        let preorder = self.ask("GET ", &self.vendor, Value::Null).await.expect(StatusCode::OK);
        ["requested_quantity", "granted_quantity", "over_stock_quantity"].map(|field| preorder[field].as_i64().unwrap())
    }
}

fn stands(status: &str, granted: impl Into<Option<i64>>) -> (String, Option<i64>) {
    (status.to_owned(), granted.into())
}

#[sqlx::test(migrations = false)]
async fn a_buyer_signs_up_changes_it_and_leaves_while_it_is_open(pool: PgPool) {
    let shop = Shop::new(pool, json!({ "max_per_buyer": 4, "total_quantity": 3 })).await;
    let (buyer, id) = shop.buyer("buyer", 4).await;
    let changed = shop.sign_up(&buyer, 2).await.expect(StatusCode::OK);
    assert_eq!(
        (&changed["id"], &changed["requested_quantity"]),
        (&json!(id), &json!(2))
    );
    assert_eq!(
        (&changed["status"], &changed["granted_quantity"]),
        (&json!("requested"), &Value::Null)
    );
    for quantity in [0, 5] {
        let refused = shop.sign_up(&buyer, quantity).await;
        refused.refused(StatusCode::UNPROCESSABLE_ENTITY, "invalid_quantity");
    }
    let (other, _) = shop.buyer("other", 4).await;
    assert_eq!(shop.tally().await, [6, 0, 0], "requests can go over the stock");
    shop.ask("DELETE /reservation", &buyer, Value::Null)
        .await
        .expect(StatusCode::OK);
    let gone = shop.ask("GET /reservation", &buyer, Value::Null).await;
    gone.refused(StatusCode::NOT_FOUND, "not_found");
    let again = shop.ask("DELETE /reservation", &buyer, Value::Null).await;
    again.refused(StatusCode::NOT_FOUND, "not_found");
    let anew = shop.sign_up(&buyer, 1).await.expect(StatusCode::OK);
    assert_ne!(anew["id"], id);
    shop.step("closed").await.expect(StatusCode::OK);
    shop.sign_up(&other, 1)
        .await
        .refused(StatusCode::CONFLICT, "sign_ups_closed");
    let late = shop.ask("DELETE /reservation", &other, Value::Null).await;
    late.refused(StatusCode::CONFLICT, "wrong_preorder_status");
}

#[sqlx::test(migrations = false)]
async fn vendors_cannot_sign_up_for_their_own_and_strangers_see_no_sign_ups(pool: PgPool) {
    let shop = Shop::new(pool, json!({})).await;
    let own = shop.sign_up(&shop.vendor, 1).await;
    own.refused(StatusCode::CONFLICT, "own_preorder");
    let (buyer, id) = shop.buyer("buyer", 1).await;
    let list = shop.ask("GET /reservations", &buyer, Value::Null).await;
    list.refused(StatusCode::FORBIDDEN, "forbidden");
    let grants = json!({ "grants": [{ "reservation": id, "quantity": 1 }] });
    let theirs = shop.ask("PUT /allocation", &buyer, grants).await;
    theirs.refused(StatusCode::FORBIDDEN, "forbidden");
    let named = shop
        .ask("GET /reservations?expand=buyer_account", &shop.vendor, Value::Null)
        .await;
    let buyer = named.expect(StatusCode::OK)["data"][0]["buyer_account"].clone();
    assert_eq!(
        buyer,
        json!({ "id": 2, "display_name": "Uxía" }),
        "a vendor isn't told the email"
    );
}

#[sqlx::test(migrations = false)]
async fn the_vendor_shares_out_the_units_after_closing(pool: PgPool) {
    let shop = Shop::new(pool, json!({ "max_per_buyer": 4, "total_quantity": 5 })).await;
    let (one, first) = shop.buyer("one", 4).await;
    let (_, second) = shop.buyer("two", 4).await;
    shop.allocate(&[(first, 1)])
        .await
        .refused(StatusCode::CONFLICT, "wrong_preorder_status");
    shop.step("closed").await.expect(StatusCode::OK);
    let over = shop.allocate(&[(first, 3), (second, 3)]).await;
    over.refused(StatusCode::CONFLICT, "over_stock");
    let unknown = shop.allocate(&[(first, 3), (99, 1)]).await;
    unknown.refused(StatusCode::NOT_FOUND, "not_found");
    assert_eq!(
        shop.standing().await,
        [stands("requested", None), stands("requested", None)],
        "nothing applied"
    );
    shop.allocate(&[(first, 3)]).await.expect(StatusCode::OK);
    shop.step("ordered").await.refused(StatusCode::CONFLICT, "undecided");
    shop.allocate(&[(second, 0)]).await.expect(StatusCode::OK);
    assert_eq!(shop.standing().await, [stands("granted", 3), stands("refused", 0)]);
    let lower = shop.allocate(&[(first, 2)]).await;
    lower.refused(StatusCode::UNPROCESSABLE_ENTITY, "invalid_quantity");
    shop.ask("POST /reservation/decline", &one, Value::Null)
        .await
        .expect(StatusCode::OK);
    assert_eq!(shop.tally().await, [4, 0, 0]);
    shop.allocate(&[(second, 4)]).await.expect(StatusCode::OK);
    assert_eq!(
        shop.standing().await,
        [stands("declined_by_buyer", 3), stands("granted", 4)]
    );
    shop.step("ordered").await.expect(StatusCode::OK);
}

#[sqlx::test(migrations = false)]
async fn priority_accounts_always_get_all_their_units(pool: PgPool) {
    let shop = Shop::new(pool, json!({ "max_per_buyer": 4, "total_quantity": 5 })).await;
    let (_, standard) = shop.buyer("standard", 4).await;
    let early = shop.priority("early").await;
    let placed = shop.sign_up(&early, 3).await.expect(StatusCode::OK);
    assert_eq!(
        (&placed["status"], &placed["had_priority"]),
        (&json!("requested"), &json!(true))
    );
    let early = placed["id"].as_i64().unwrap();
    shop.step("closed").await.expect(StatusCode::OK);
    for quantity in [0, 2] {
        let lowered = shop.allocate(&[(early, quantity)]).await;
        lowered.refused(StatusCode::CONFLICT, "priority_in_full");
    }
    shop.allocate(&[(standard, 3)])
        .await
        .refused(StatusCode::CONFLICT, "over_stock");
    shop.allocate(&[(standard, 2)]).await.expect(StatusCode::OK);
    assert_eq!(shop.standing().await, [stands("granted", 2), stands("granted", 3)]);
    for (status, over) in [("closed", 4), ("ordered", 8), ("arrived", 12)] {
        if status != "closed" {
            shop.step(status).await.expect(StatusCode::OK);
        }
        let late = shop.priority(status).await;
        let placed = shop.sign_up(&late, 4).await.expect(StatusCode::OK);
        assert_eq!(
            (&placed["status"], &placed["granted_quantity"]),
            (&json!("granted"), &json!(4))
        );
        assert_eq!(shop.tally().await[2], over, "{status}");
    }
    assert_eq!(shop.standing().await[0], stands("granted", 2), "nobody lost a grant");
    let latest = shop.priority("latest").await;
    shop.step("fulfilled").await.expect(StatusCode::OK);
    shop.sign_up(&latest, 1)
        .await
        .refused(StatusCode::CONFLICT, "sign_ups_closed");
}

#[sqlx::test(migrations = false)]
async fn a_type_changed_later_leaves_the_grants_alone(pool: PgPool) {
    let shop = Shop::new(pool, json!({ "total_quantity": 1 })).await;
    let buyer = shop.priority("buyer").await;
    shop.sign_up(&buyer, 1).await.expect(StatusCode::OK);
    sqlx::query("UPDATE account SET kind = 'standard'")
        .execute(&shop.service.pool)
        .await
        .unwrap();
    shop.step("closed").await.expect(StatusCode::OK);
    shop.allocate(&[]).await.expect(StatusCode::OK);
    assert_eq!(shop.standing().await, [stands("granted", 1)]);
}

#[sqlx::test(migrations = false)]
async fn sign_ups_are_collected_or_cancelled_many_at_once(pool: PgPool) {
    let shop = Shop::new(pool, json!({})).await;
    let (_, one) = shop.buyer("one", 1).await;
    let (two, second) = shop.buyer("two", 1).await;
    let (_, third) = shop.buyer("three", 1).await;
    shop.step("closed").await.expect(StatusCode::OK);
    shop.allocate(&[(one, 1), (second, 1), (third, 0)])
        .await
        .expect(StatusCode::OK);
    shop.settle(&[one], "collected")
        .await
        .refused(StatusCode::CONFLICT, "wrong_preorder_status");
    shop.step("ordered").await.expect(StatusCode::OK);
    shop.step("arrived").await.expect(StatusCode::OK);
    let mixed = shop.settle(&[one, third], "collected").await;
    mixed.refused(StatusCode::CONFLICT, "reservation_settled");
    shop.settle(&[one, 99], "collected")
        .await
        .refused(StatusCode::NOT_FOUND, "not_found");
    shop.settle(&[one, second], "collected").await.expect(StatusCode::OK);
    shop.settle(&[third], "cancelled_by_vendor")
        .await
        .expect(StatusCode::OK);
    let end = [
        stands("collected", 1),
        stands("collected", 1),
        stands("cancelled_by_vendor", 0),
    ];
    assert_eq!(shop.standing().await, end);
    let nonsense = shop.settle(&[one], "granted").await;
    nonsense.refused(StatusCode::BAD_REQUEST, "bad_request");
    let mine = shop
        .service
        .ask("GET /api/v1/me/reservations?expand=preorder", &two, Value::Null)
        .await;
    let mine = mine.expect(StatusCode::OK);
    let preorder = &mine["data"][0]["preorder"];
    assert_eq!(
        (&preorder["title"], &preorder["status"]),
        (&json!("Caixa"), &json!("arrived"))
    );
    assert!(preorder.get("over_stock_quantity").is_none());
}

#[sqlx::test(migrations = false)]
async fn cancelling_the_preorder_cancels_its_sign_ups(pool: PgPool) {
    let shop = Shop::new(pool, json!({})).await;
    let (one, first) = shop.buyer("one", 1).await;
    shop.buyer("two", 1).await;
    shop.step("closed").await.expect(StatusCode::OK);
    shop.allocate(&[(first, 1)]).await.expect(StatusCode::OK);
    let body = json!({ "status": "cancelled", "note": "Non chega" });
    shop.ask("POST /status", &shop.vendor, body)
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        shop.standing().await,
        [stands("cancelled_by_vendor", 1), stands("cancelled_by_vendor", None)]
    );
    let mine = shop.service.ask("GET /api/v1/me/reservations", &one, Value::Null).await;
    assert_eq!(mine.expect(StatusCode::OK)["data"][0]["note"], "Non chega");
    assert_eq!(shop.tally().await, [0, 0, 0]);
}

#[sqlx::test(migrations = false)]
async fn of_two_allocations_at_once_only_what_fits_is_applied(pool: PgPool) {
    let shop = Shop::new(pool, json!({ "total_quantity": 1 })).await;
    let (_, one) = shop.buyer("one", 1).await;
    let (_, two) = shop.buyer("two", 1).await;
    shop.step("closed").await.expect(StatusCode::OK);
    let (first_grant, second_grant) = ([(one, 1)], [(two, 1)]);
    let (first, second) = tokio::join!(shop.allocate(&first_grant), shop.allocate(&second_grant));
    let mut answers = [first.status, second.status];
    answers.sort();
    assert_eq!(answers, [StatusCode::OK, StatusCode::CONFLICT]);
    assert_eq!(shop.tally().await, [2, 1, 0]);
}

#[sqlx::test(migrations = false)]
async fn a_big_allocation_fits_in_one_request(pool: PgPool) {
    let shop = Shop::new(pool, json!({})).await;
    shop.step("closed").await.expect(StatusCode::OK);
    let grants: Vec<_> = (100_000..102_000).map(|id| (id, 1)).collect();
    shop.allocate(&grants).await.refused(StatusCode::NOT_FOUND, "not_found");
}

#[sqlx::test(migrations = false)]
async fn a_buyer_who_came_back_sees_the_preorder_on_every_row(pool: PgPool) {
    let shop = Shop::new(pool, json!({})).await;
    let (buyer, _) = shop.buyer("buyer", 1).await;
    shop.ask("DELETE /reservation", &buyer, Value::Null)
        .await
        .expect(StatusCode::OK);
    shop.sign_up(&buyer, 1).await.expect(StatusCode::OK);
    let mine = shop
        .service
        .ask("GET /api/v1/me/reservations?expand=preorder", &buyer, Value::Null)
        .await;
    let mine = mine.expect(StatusCode::OK);
    let titles: Vec<_> = mine["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|each| &each["preorder"]["title"])
        .collect();
    assert_eq!(titles, ["Caixa", "Caixa"]);
}

#[sqlx::test(migrations = false)]
async fn the_maximum_stays_above_what_somebody_asked_for(pool: PgPool) {
    let shop = Shop::new(pool, json!({ "max_per_buyer": 5 })).await;
    shop.buyer("buyer", 3).await;
    let to = |most: i32| shop.ask("PATCH ", &shop.vendor, json!({ "max_per_buyer": most }));
    to(2).await.refused(StatusCode::CONFLICT, "not_editable");
    to(3).await.expect(StatusCode::OK);
}

#[sqlx::test(migrations = false)]
async fn nothing_changes_once_a_preorder_is_over(pool: PgPool) {
    let shop = Shop::new(pool, json!({})).await;
    let (_, id) = shop.buyer("buyer", 1).await;
    let late = shop.priority("late").await;
    shop.step("closed").await.expect(StatusCode::OK);
    shop.allocate(&[(id, 1)]).await.expect(StatusCode::OK);
    for status in ["ordered", "arrived", "fulfilled"] {
        shop.step(status).await.expect(StatusCode::OK);
    }
    let cancelled = shop.settle(&[id], "cancelled_by_vendor").await;
    cancelled.refused(StatusCode::CONFLICT, "wrong_preorder_status");
    let other = shop.service.open(&shop.vendor, json!({})).await;
    let shop = Shop {
        preorder: other,
        ..shop
    };
    shop.step("cancelled").await.expect(StatusCode::OK);
    shop.sign_up(&late, 1)
        .await
        .refused(StatusCode::CONFLICT, "sign_ups_closed");
}
