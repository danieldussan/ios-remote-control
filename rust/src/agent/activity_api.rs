//! The activity of each iPhone and whether it is kept on disk.

use std::sync::Arc;

use axum::{
    Json,
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{
    api::{Api, ok},
    device_api::refused,
};
use crate::{
    activity::{Actor, Kind},
    viewer::http::ACTOR,
};

const APP_LIMIT: usize = 64;

type Ctx = State<Arc<Api>>;

/// What the MCP may tell: it does these without the app.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Posted {
    AppOpened { app: String },
    AppsMoved,
}

fn known(api: &Api, id: &str) -> Result<(), Box<Response>> {
    if api.registry.list().iter().any(|entry| entry.id == id) {
        return Ok(());
    }
    let detail = "iPhone desconocido";
    Err(Box::new(refused(
        StatusCode::NOT_FOUND,
        "unknown_device",
        detail,
    )))
}

pub async fn list(State(api): Ctx, Path(id): Path<String>) -> Response {
    if let Err(response) = known(&api, &id) {
        return *response;
    }
    let entries = api
        .shared
        .device(&id)
        .map(|device| device.kept.activity().list())
        .unwrap_or_default();
    Json(json!({ "entries": entries })).into_response()
}

pub async fn add(
    State(api): Ctx,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(response) = known(&api, &id) {
        return *response;
    }
    let by = Actor::Ai;
    let posted = serde_json::from_slice::<Posted>(&body).ok();
    let kind = match posted.filter(|_| headers.get(ACTOR).is_some_and(|a| a == "ai")) {
        Some(Posted::AppOpened { app }) if (1..=APP_LIMIT).contains(&app.chars().count()) => {
            Kind::AppOpened { by, app }
        }
        Some(Posted::AppsMoved) => Kind::AppsMoved { by },
        _ => return refused(StatusCode::BAD_REQUEST, "bad_entry", "entrada no válida"),
    };
    if let Some(device) = api.shared.device(&id) {
        device.record(kind);
    }
    ok()
}

#[derive(Serialize, Deserialize)]
pub struct Settings {
    keep_activity: bool,
}

pub async fn settings(State(api): Ctx) -> Response {
    let keep_activity = api.registry.config().keep_activity;
    Json(Settings { keep_activity }).into_response()
}

pub async fn set_settings(State(api): Ctx, Json(new): Json<Settings>) -> Response {
    if let Err(error) = api.registry.set_keep_activity(new.keep_activity) {
        let status = StatusCode::INTERNAL_SERVER_ERROR;
        return refused(status, "write", error);
    }
    api.shared.set_keep_activity(new.keep_activity);
    Json(new).into_response()
}
