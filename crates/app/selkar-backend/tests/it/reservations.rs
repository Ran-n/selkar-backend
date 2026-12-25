/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:36:08.914285
+ Revised: 	2026/12/25 17:55:32.627420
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

    /// Shares out the units: at most `limit` each, or what they asked for.
    async fn share_out(&self, limit: Option<i32>) -> Reply {
        self.ask("PUT /sharing", &self.vendor, json!({ "limit": limit })).await
    }

    async fn set_total(&self, total: Option<i32>) {
        let changed = self.ask("PATCH ", &self.vendor, json!({ "total_quantity": total }));
        changed.await.expect(StatusCode::OK);
    }

    /// Whether the buyer is told that they could sign up now, by the preorder itself and by the list.
    async fn can_sign_up(&self, buyer: &str) -> bool {
        let shown = self.ask("GET ", buyer, Value::Null).await.expect(StatusCode::OK);
        let list = "GET /api/v1/preorders?can_sign_up=true";
        let list = self.service.ask(list, buyer, Value::Null).await.expect(StatusCode::OK);
        let is_listed = list["data"]
            .as_array()
            .unwrap()
            .iter()
            .any(|each| each["id"] == self.preorder);
        assert_eq!(shown["can_sign_up"], is_listed);
        is_listed
    }

    async fn settle(&self, ids: &[i64], status: &str) -> Reply {
        let body = json!({ "reservations": ids, "status": status, "note": "Ola" });
        self.ask("POST /reservations/bulk-status", &self.vendor, body).await
    }

    /// Each sign-up's status and granted units, in the order they came, which no answer tells.
    async fn standing(&self) -> Vec<(String, Option<i64>)> {
        let sql = "SELECT status, granted_quantity::bigint FROM reservation WHERE preorder_id = $1 ORDER BY id";
        let rows = sqlx::query_as(sql)
            .bind(self.preorder)
            .fetch_all(&self.service.pool)
            .await;
        rows.unwrap()
    }

    /// The units requested and granted.
    async fn tally(&self) -> [i64; 2] {
        let preorder = self.ask("GET ", &self.vendor, Value::Null).await.expect(StatusCode::OK);
        ["requested_quantity", "granted_quantity"].map(|field| preorder[field].as_i64().unwrap())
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
    assert_eq!(shop.tally().await, [6, 0], "requests can go over the stock");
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
    let (buyer, _) = shop.buyer("buyer", 1).await;
    let list = shop.ask("GET /reservations", &buyer, Value::Null).await;
    list.refused(StatusCode::FORBIDDEN, "forbidden");
    let theirs = shop.ask("PUT /sharing", &buyer, json!({ "limit": 1 })).await;
    theirs.refused(StatusCode::FORBIDDEN, "forbidden");
}

#[sqlx::test(migrations = false)]
async fn the_vendor_chooses_how_the_units_are_shared_out(pool: PgPool) {
    let shop = Shop::new(pool, json!({ "max_per_buyer": 4, "total_quantity": 5 })).await;
    let (one, _) = shop.buyer("one", 4).await;
    shop.buyer("two", 4).await;
    shop.share_out(None)
        .await
        .refused(StatusCode::CONFLICT, "wrong_preorder_status");
    shop.step("closed").await.expect(StatusCode::OK);
    shop.step("ordered").await.refused(StatusCode::CONFLICT, "undecided");
    for limit in [0, 1_000_001] {
        let refused = shop.share_out(Some(limit)).await;
        refused.refused(StatusCode::UNPROCESSABLE_ENTITY, "invalid_quantity");
    }
    shop.share_out(None).await.expect(StatusCode::NO_CONTENT);
    assert_eq!(shop.standing().await, [stands("granted", 4), stands("granted", 1)]);
    shop.share_out(Some(2)).await.expect(StatusCode::NO_CONTENT);
    assert_eq!(shop.standing().await, [stands("granted", 2), stands("granted", 2)]);
    let shown = shop.ask("GET ", &shop.vendor, Value::Null).await.expect(StatusCode::OK);
    assert_eq!(shown["sharing"], json!({ "limit": 2 }));
    let theirs = shop.ask("GET ", &one, Value::Null).await.expect(StatusCode::OK);
    assert!(theirs.get("sharing").is_none(), "only its vendor is told how");
    shop.step("ordered").await.expect(StatusCode::OK);
    shop.share_out(Some(3)).await.expect(StatusCode::NO_CONTENT);
    assert_eq!(shop.standing().await, [stands("granted", 3), stands("granted", 2)]);
    shop.step("arrived").await.expect(StatusCode::OK);
    shop.share_out(None)
        .await
        .refused(StatusCode::CONFLICT, "wrong_preorder_status");
}

#[sqlx::test(migrations = false)]
async fn the_shares_follow_the_total_and_whoever_leaves(pool: PgPool) {
    let shop = Shop::new(pool, json!({ "max_per_buyer": 4, "total_quantity": 5 })).await;
    let (one, _) = shop.buyer("one", 3).await;
    let (_, second) = shop.buyer("two", 3).await;
    shop.buyer("three", 2).await;
    shop.step("closed").await.expect(StatusCode::OK);
    shop.set_total(Some(6)).await;
    assert_eq!(
        shop.standing().await[0],
        stands("requested", None),
        "nothing is shared yet"
    );
    shop.share_out(None).await.expect(StatusCode::NO_CONTENT);
    let shares = [stands("granted", 3), stands("granted", 3), stands("refused", 0)];
    assert_eq!(shop.standing().await, shares);
    shop.set_total(Some(4)).await;
    let fewer = [stands("granted", 3), stands("granted", 1), stands("refused", 0)];
    assert_eq!(shop.standing().await, fewer);
    shop.ask("POST /reservation/decline", &one, Value::Null)
        .await
        .expect(StatusCode::OK);
    let left = [
        stands("declined_by_buyer", 3),
        stands("granted", 3),
        stands("granted", 1),
    ];
    assert_eq!(shop.standing().await, left);
    shop.step("ordered").await.expect(StatusCode::OK);
    shop.settle(&[second], "cancelled_by_vendor")
        .await
        .expect(StatusCode::NO_CONTENT);
    assert_eq!(shop.standing().await[2], stands("granted", 2));
    shop.set_total(None).await;
    assert_eq!(shop.tally().await, [2, 2]);
    shop.set_total(Some(1)).await;
    assert_eq!(shop.standing().await[2], stands("granted", 1));
}

#[sqlx::test(migrations = false)]
async fn priority_gains_first_loses_last_and_shows_nowhere(pool: PgPool) {
    let shop = Shop::new(pool, json!({ "max_per_buyer": 4, "total_quantity": 5 })).await;
    let (other, _) = shop.buyer("other", 4).await;
    let (early, late) = (shop.priority("early").await, shop.priority("late").await);
    let placed = shop.sign_up(&early, 2).await.expect(StatusCode::OK);
    assert!(placed.get("had_priority").is_none());
    shop.step("closed").await.expect(StatusCode::OK);
    assert!(!shop.can_sign_up(&other).await && !shop.can_sign_up(&shop.vendor).await);
    assert!(shop.can_sign_up(&late).await);
    let placed = shop.sign_up(&late, 2).await.expect(StatusCode::OK);
    assert_eq!(placed["status"], "requested", "a late one waits like everyone");
    shop.share_out(None).await.expect(StatusCode::NO_CONTENT);
    let shares = [stands("granted", 1), stands("granted", 2), stands("granted", 2)];
    assert_eq!(shop.standing().await, shares);
    shop.set_total(Some(3)).await;
    let fewer = [stands("refused", 0), stands("granted", 2), stands("granted", 1)];
    assert_eq!(shop.standing().await, fewer);
    let list = shop.ask("GET /reservations", &shop.vendor, Value::Null).await;
    assert!(!list.body.to_string().contains("priority"));
}

#[sqlx::test(migrations = false)]
async fn a_vendor_sees_who_signed_up_by_name_and_never_when(pool: PgPool) {
    let shop = Shop::new(pool, json!({})).await;
    let names = ["Zoe", "óscar", "Ana", "Uxía", "Olga", "Ana"];
    for (place, name) in names.iter().enumerate() {
        let (_, _) = shop.buyer(&format!("b{place}"), 1).await;
        let sql = "UPDATE account SET display_name = $1 WHERE email = $2";
        let query = sqlx::query(sql).bind(name).bind(format!("b{place}@example.org"));
        query.execute(&shop.service.pool).await.unwrap();
    }
    let (mut seen, mut after) = (Vec::new(), json!(0));
    for _ in 0..3 {
        let route = format!("GET /reservations?limit=2&after={after}");
        let page = shop.ask(&route, &shop.vendor, Value::Null).await.expect(StatusCode::OK);
        for each in page["data"].as_array().unwrap() {
            let fields: Vec<_> = each.as_object().unwrap().keys().map(String::as_str).collect();
            let told = [
                "buyer_name",
                "granted_quantity",
                "id",
                "note",
                "preorder",
                "requested_quantity",
                "status",
            ];
            assert_eq!(fields, told, "nothing that tells when, and no email");
            seen.push(each["buyer_name"].as_str().unwrap().to_owned());
            after = each["id"].clone();
        }
    }
    assert_eq!(seen, ["Ana", "Ana", "Olga", "óscar", "Uxía", "Zoe"]);
    let in_order = "SELECT array_agg(number ORDER BY id) = array_agg(number ORDER BY number) FROM reservation";
    // six random numbers are in order once in 720 times, so more of them are asked for
    let more = "INSERT INTO reservation (preorder_id, buyer_account_id, requested_quantity, had_priority, status, \
                created_at, updated_at) SELECT preorder_id, buyer_account_id, 1, false, 'cancelled_by_buyer', now(), now() \
                FROM reservation, generate_series(1, 5)";
    sqlx::query(more).execute(&shop.service.pool).await.unwrap();
    let is_in_order: bool = sqlx::query_scalar(in_order)
        .fetch_one(&shop.service.pool)
        .await
        .unwrap();
    assert!(!is_in_order, "the numbers tell the order");
}

#[sqlx::test(migrations = false)]
async fn nobody_signs_up_once_the_units_are_shared_out(pool: PgPool) {
    let shop = Shop::new(pool, json!({ "total_quantity": 5 })).await;
    let (buyer, _) = shop.buyer("buyer", 1).await;
    let late = shop.priority("late").await;
    assert!(shop.can_sign_up(&buyer).await && shop.can_sign_up(&late).await);
    shop.step("closed").await.expect(StatusCode::OK);
    shop.share_out(Some(1)).await.expect(StatusCode::NO_CONTENT);
    let decline = shop.ask("POST /reservation/decline", &buyer, Value::Null).await;
    decline.expect(StatusCode::OK);
    for status in ["closed", "ordered", "arrived", "fulfilled"] {
        if status != "closed" {
            shop.step(status).await.expect(StatusCode::OK);
        }
        assert!(!shop.can_sign_up(&late).await, "{status}");
        let refused = shop.sign_up(&late, 1).await;
        refused.refused(StatusCode::CONFLICT, "sign_ups_closed");
    }
}

#[sqlx::test(migrations = false)]
async fn a_type_changed_later_leaves_the_sign_up_alone(pool: PgPool) {
    let shop = Shop::new(pool, json!({ "total_quantity": 1 })).await;
    shop.buyer("other", 1).await;
    let buyer = shop.priority("buyer").await;
    shop.sign_up(&buyer, 1).await.expect(StatusCode::OK);
    sqlx::query("UPDATE account SET kind = 'standard'")
        .execute(&shop.service.pool)
        .await
        .unwrap();
    shop.step("closed").await.expect(StatusCode::OK);
    shop.share_out(None).await.expect(StatusCode::NO_CONTENT);
    assert_eq!(shop.standing().await, [stands("refused", 0), stands("granted", 1)]);
}

#[sqlx::test(migrations = false)]
async fn sign_ups_are_collected_or_cancelled_many_at_once(pool: PgPool) {
    let shop = Shop::new(pool, json!({ "total_quantity": 2 })).await;
    let (_, one) = shop.buyer("one", 1).await;
    let (two, second) = shop.buyer("two", 1).await;
    let (_, third) = shop.buyer("three", 1).await;
    shop.step("closed").await.expect(StatusCode::OK);
    shop.share_out(None).await.expect(StatusCode::NO_CONTENT);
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
    shop.settle(&[one, second], "collected")
        .await
        .expect(StatusCode::NO_CONTENT);
    shop.settle(&[third], "cancelled_by_vendor")
        .await
        .expect(StatusCode::NO_CONTENT);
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
    assert!(preorder.get("next_statuses").is_none());
}

#[sqlx::test(migrations = false)]
async fn cancelling_the_preorder_cancels_its_sign_ups(pool: PgPool) {
    let shop = Shop::new(pool, json!({})).await;
    let (one, _) = shop.buyer("one", 1).await;
    shop.buyer("two", 1).await;
    shop.step("closed").await.expect(StatusCode::OK);
    shop.share_out(None).await.expect(StatusCode::NO_CONTENT);
    let body = json!({ "status": "cancelled", "note": "Non chega" });
    shop.ask("POST /status", &shop.vendor, body)
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        shop.standing().await,
        [stands("cancelled_by_vendor", 1), stands("cancelled_by_vendor", 1)]
    );
    let mine = shop.service.ask("GET /api/v1/me/reservations", &one, Value::Null).await;
    assert_eq!(mine.expect(StatusCode::OK)["data"][0]["note"], "Non chega");
    assert_eq!(shop.tally().await, [0, 0]);
}

#[sqlx::test(migrations = false)]
async fn changes_at_the_same_time_never_share_out_too_much(pool: PgPool) {
    let shop = Shop::new(pool, json!({ "total_quantity": 3 })).await;
    let (one, _) = shop.buyer("one", 1).await;
    for name in ["two", "three", "four"] {
        shop.buyer(name, 1).await;
    }
    shop.step("closed").await.expect(StatusCode::OK);
    shop.share_out(None).await.expect(StatusCode::NO_CONTENT);
    let decline = shop.ask("POST /reservation/decline", &one, Value::Null);
    let (left, (), again) = tokio::join!(decline, shop.set_total(Some(2)), shop.share_out(Some(1)));
    left.expect(StatusCode::OK);
    again.expect(StatusCode::NO_CONTENT);
    assert_eq!(shop.tally().await, [3, 2]);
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
    let first = mine["data"][0]["id"].as_i64().unwrap();
    let route = format!("GET /api/v1/me/reservations?after={first}");
    let older = shop
        .service
        .ask(&route, &buyer, Value::Null)
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        older["data"][0]["id"], mine["data"][1]["id"],
        "pages go by the number of the last one"
    );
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
    shop.share_out(None).await.expect(StatusCode::NO_CONTENT);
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
