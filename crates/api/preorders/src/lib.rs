/*
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 14:17:59.376629
+ Revised: 	2026/12/25 17:55:31.203690
*/

//! Preorders: writing, editing and moving them for vendors; listing and reading them for everyone.

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json as Answer, Router};
use selkar_backend_api_shared::{
    ApiError, AppState, Asker, CurrentAccount, Expand, Json, Paging, Path, PreorderShown, Query, Viewer, access,
    own_preorder, preorders_shown,
};
use selkar_backend_preorders::{Changed, Changes, EditError, Filter, Move, MoveError, PreorderStatus, Terms};
use selkar_backend_vendors::note;
use serde::Deserialize;
use serde_json::{Value, json};

const LOG: &str = "selkar_backend::preorders";

/// The routes of this crate.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/v1/preorders", get(list).post(add))
        .route("/api/v1/preorders/{id}", get(read).patch(edit))
        .route("/api/v1/preorders/{id}/status", post(step))
        .route("/api/v1/preorders/{id}/history", get(history))
}

async fn add(
    State(state): State<AppState>,
    CurrentAccount(session): CurrentAccount,
    Json(terms): Json<Terms>,
) -> Result<(StatusCode, Answer<PreorderShown>), ApiError> {
    let vendor = access::publisher(&state, session.account.id).await?;
    let now = state.clock.now();
    let preorder = state.preorders.add_preorder(vendor.id, terms.checked()?, now).await?;
    tracing::info!(target: LOG, preorder = preorder.id, vendor = vendor.id, "preorder drafted");
    Ok((StatusCode::CREATED, Answer(own_preorder(&state, preorder).await?)))
}

#[derive(Deserialize)]
struct Wanted {
    /// One or more, separated by commas.
    status: Option<String>,
    vendor: Option<i64>,
    #[serde(default)]
    search: String,
    /// Only those the viewer can sign up for.
    #[serde(default)]
    can_sign_up: bool,
}

fn statuses(names: &str) -> Result<Vec<PreorderStatus>, ApiError> {
    let known = names.split(',').map(PreorderStatus::parse).collect::<Option<_>>();
    known.ok_or_else(|| ApiError::new(StatusCode::BAD_REQUEST, "bad_request", "There is no such status."))
}

async fn list(
    State(state): State<AppState>,
    Viewer(viewer): Viewer,
    (Query(wanted), Query(paging), Query(expand)): (Query<Wanted>, Query<Paging>, Query<Expand>),
) -> Result<Answer<Value>, ApiError> {
    let asker = Asker::of(&state, viewer).await?;
    let filter = Filter {
        viewer,
        statuses: wanted.status.as_deref().map(statuses).transpose()?.unwrap_or_default(),
        is_joinable: wanted.can_sign_up,
        vendor: wanted.vendor,
        search: wanted.search.trim().replace('\0', ""),
        page: paging.page()?,
    };
    let preorders = state.preorders.preorders(filter, state.clock.now()).await?;
    Ok(Answer(
        json!({ "data": preorders_shown(&state, preorders, asker, &expand).await? }),
    ))
}

async fn read(
    State(state): State<AppState>,
    Viewer(viewer): Viewer,
    Path(id): Path<i64>,
    Query(expand): Query<Expand>,
) -> Result<Answer<PreorderShown>, ApiError> {
    let (preorder, _, _) = access::visible(&state, id, viewer).await?;
    let asker = Asker::of(&state, viewer).await?;
    let shown = preorders_shown(&state, vec![preorder], asker, &expand).await?;
    shown.into_iter().next().map(Answer).ok_or_else(ApiError::not_found)
}

async fn edit(
    State(state): State<AppState>,
    CurrentAccount(session): CurrentAccount,
    Path(id): Path<i64>,
    Json(changes): Json<Changes>,
) -> Result<Answer<PreorderShown>, ApiError> {
    access::changeable(&state, id, session.account.id).await?;
    match state.preorders.edit_preorder(id, changes, state.clock.now()).await? {
        Changed::Done(preorder) => {
            tracing::info!(target: LOG, preorder = id, "preorder edited");
            Ok(Answer(own_preorder(&state, preorder).await?))
        }
        Changed::Refused(EditError::Invalid(error)) => Err(error.into()),
        Changed::Refused(error) => Err(ApiError::conflict("not_editable", error.to_string())),
        Changed::Missing => Err(ApiError::not_found()),
    }
}

#[derive(Deserialize)]
struct Step {
    status: PreorderStatus,
    note: Option<String>,
}

async fn step(
    State(state): State<AppState>,
    CurrentAccount(session): CurrentAccount,
    Path(id): Path<i64>,
    Json(body): Json<Step>,
) -> Result<Answer<PreorderShown>, ApiError> {
    access::changeable(&state, id, session.account.id).await?;
    let step = Move {
        status: body.status,
        note: note(body.note.as_deref())?,
        at: state.clock.now(),
    };
    match state.preorders.move_preorder(id, step).await? {
        Changed::Done(preorder) => {
            tracing::info!(target: LOG, preorder = id, status = body.status.as_str(), "preorder moved");
            Ok(Answer(own_preorder(&state, preorder).await?))
        }
        Changed::Refused(error) => Err(refused(error)),
        Changed::Missing => Err(ApiError::not_found()),
    }
}

fn refused(error: MoveError) -> ApiError {
    match error {
        MoveError::NotFrom(now) => {
            ApiError::not_allowed("preorder", now.as_str(), now.next().iter().map(|next| next.as_str()))
        }
        MoveError::Undecided => ApiError::conflict("undecided", "Share out the units first."),
        MoveError::DeadlinePassed => ApiError::conflict(
            "deadline_passed",
            "Sign-ups would already have ended. Set a later deadline first.",
        ),
    }
}

async fn history(
    State(state): State<AppState>,
    Viewer(viewer): Viewer,
    Path(id): Path<i64>,
) -> Result<Answer<Value>, ApiError> {
    access::visible(&state, id, viewer).await?;
    let changes = state.preorders.preorder_history(id, state.clock.now()).await?;
    Ok(Answer(json!({ "data": changes })))
}
