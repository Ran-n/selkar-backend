/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 15:27:14.092593
+ Revised: 	2026/12/24 15:27:14.092593
*/

//! What the signed-in account is told: the list, marking it read, its phone, and the pushes it doesn't want.

use std::collections::HashMap;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json as Answer, Router};
use selkar_backend_api_shared::{
    ApiError, AppState, CurrentAccount, Expand, Json, Paging, PreorderShown, Query, preorders_shown,
};
use selkar_backend_notifications::{Notification, NotificationKind, Read};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use time::OffsetDateTime;

const TOKEN_MAX: usize = 4096;

/// The routes of this crate.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/me/notifications", get(list))
        .route("/api/v1/me/notifications/unread", get(unread))
        .route("/api/v1/me/notifications/read", post(mark_read))
        .route("/api/v1/me/push-device", put(set_device))
        .route("/api/v1/me/push-opt-outs", get(muted).put(mute))
}

/// The preorder: a number, or the whole one when it was asked for.
#[derive(Serialize)]
#[serde(untagged)]
enum About {
    Id(i64),
    Whole(Box<PreorderShown>),
}

#[derive(Serialize)]
struct Shown {
    id: i64,
    kind: NotificationKind,
    preorder: Option<About>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    read_at: Option<OffsetDateTime>,
}

fn shown(entry: Notification, preorders: &HashMap<i64, PreorderShown>) -> Shown {
    let about = |id: i64| match preorders.get(&id) {
        Some(preorder) => About::Whole(Box::new(preorder.clone())),
        None => About::Id(id),
    };
    Shown {
        id: entry.id,
        kind: entry.kind,
        preorder: entry.preorder.map(about),
        created_at: entry.created_at,
        read_at: entry.read_at,
    }
}

async fn list(
    State(state): State<AppState>,
    CurrentAccount(session): CurrentAccount,
    (Query(paging), Query(expand)): (Query<Paging>, Query<Expand>),
) -> Result<Answer<Value>, ApiError> {
    let entries = state
        .notifications
        .notifications(session.account.id, paging.page()?)
        .await?;
    let mut preorders = HashMap::new();
    if expand.wants("preorder") {
        let ids = entries.iter().filter_map(|entry| entry.preorder).collect();
        let found = state.preorders.preorders_numbered(ids, state.clock.now()).await?;
        let own = state
            .vendors
            .vendor_of(session.account.id)
            .await?
            .map(|vendor| vendor.id);
        let found = preorders_shown(&state, found, own, &expand).await?;
        preorders.extend(found.into_iter().map(|preorder| (preorder.id(), preorder)));
    }
    let entries: Vec<_> = entries.into_iter().map(|entry| shown(entry, &preorders)).collect();
    Ok(Answer(json!({ "data": entries })))
}

async fn unread(
    State(state): State<AppState>,
    CurrentAccount(session): CurrentAccount,
) -> Result<Answer<Value>, ApiError> {
    let count = state.notifications.unread(session.account.id).await?;
    Ok(Answer(json!({ "count": count })))
}

/// `{"ids": [...]}` or `{"through": id}`.
#[derive(Deserialize)]
#[serde(untagged)]
enum Which {
    Some { ids: Vec<i64> },
    Through { through: i64 },
}

async fn mark_read(
    State(state): State<AppState>,
    CurrentAccount(session): CurrentAccount,
    Json(which): Json<Which>,
) -> Result<StatusCode, ApiError> {
    let read = match which {
        Which::Some { ids } => Read::Some(ids),
        Which::Through { through } => Read::Through(through),
    };
    state
        .notifications
        .mark_read(session.account.id, read, state.clock.now())
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Device {
    token: String,
}

async fn set_device(
    State(state): State<AppState>,
    CurrentAccount(session): CurrentAccount,
    Json(device): Json<Device>,
) -> Result<StatusCode, ApiError> {
    if !(1..=TOKEN_MAX).contains(&device.token.len()) || device.token.contains('\0') {
        return Err(ApiError::invalid("invalid_token", "That isn't a Firebase token."));
    }
    state.notifications.set_device(session.id, device.token).await?;
    tracing::info!(target: "selkar_backend::notifications", account = session.account.id.0, "phone registered");
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, Deserialize)]
struct OptOuts {
    kinds: Vec<NotificationKind>,
}

async fn muted(
    State(state): State<AppState>,
    CurrentAccount(session): CurrentAccount,
) -> Result<Answer<OptOuts>, ApiError> {
    let kinds = state.notifications.muted(session.account.id).await?;
    Ok(Answer(OptOuts { kinds }))
}

async fn mute(
    State(state): State<AppState>,
    CurrentAccount(session): CurrentAccount,
    Json(OptOuts { kinds }): Json<OptOuts>,
) -> Result<Answer<OptOuts>, ApiError> {
    state.notifications.mute(session.account.id, kinds).await?;
    muted(State(state), CurrentAccount(session)).await
}
