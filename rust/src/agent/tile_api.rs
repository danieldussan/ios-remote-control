//! What a tile of the panel shows and does: pictures and locking.

use std::{sync::Arc, time::Duration};

use axum::{
    extract::{Path, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use tokio::{sync::oneshot, time::timeout};

use super::{
    api::{Api, ok},
    device_api::refused,
    state::DeviceState,
};
use crate::{
    activity::{Actor, Kind},
    stats::Reason,
    viewer::{
        session::{Command, Request},
        side::Ask,
    },
};

const ANSWER_WITHIN: Duration = Duration::from_secs(35);
/// A capture may arrive for 150 s before it is given up.
const CAPTURE_WITHIN: Duration = Duration::from_secs(160);

type Ctx = State<Arc<Api>>;

fn not_connected() -> Response {
    let detail = "el iPhone no está conectado";
    refused(StatusCode::SERVICE_UNAVAILABLE, "not_connected", detail)
}

/// The session of a registered iPhone; `None` while it has none.
pub(super) fn find(api: &Api, id: &str) -> Result<Option<Arc<DeviceState>>, Box<Response>> {
    if !api.registry.list().iter().any(|entry| entry.id == id) {
        let detail = "iPhone desconocido";
        let unknown = refused(StatusCode::NOT_FOUND, "unknown_device", detail);
        return Err(Box::new(unknown));
    }
    Ok(api.shared.device(id))
}

pub async fn thumb(State(api): Ctx, Path(id): Path<String>) -> Response {
    let device = match find(&api, &id) {
        Ok(device) => device,
        Err(response) => return *response,
    };
    let Some((picture, age)) = device.and_then(|device| api.thumbs.get(&device)) else {
        return StatusCode::NO_CONTENT.into_response();
    };
    let headers = [
        (header::CONTENT_TYPE, "image/jpeg".to_string()),
        (header::CACHE_CONTROL, "no-store".to_string()),
        (
            header::HeaderName::from_static("x-ares-age"),
            age.as_secs().to_string(),
        ),
    ];
    (headers, picture).into_response()
}

pub async fn screenshot(State(api): Ctx, Path(id): Path<String>) -> Response {
    let device = match find(&api, &id) {
        Ok(device) => device,
        Err(response) => return *response,
    };
    let Some(asker) = device.and_then(|device| device.asker()) else {
        return not_connected();
    };
    let (reply, answer) = oneshot::channel();
    if asker.try_send(Ask::Screenshot(reply)).is_err() {
        return not_connected();
    }
    match timeout(CAPTURE_WITHIN, answer).await {
        Ok(Ok(Ok(png))) => {
            let headers = [
                (header::CONTENT_TYPE, "image/png"),
                (header::CACHE_CONTROL, "no-store"),
            ];
            (headers, png).into_response()
        }
        Ok(Ok(Err(Reason::Stalled))) | Err(_) => {
            let detail = "el iPhone dejó de enviar la captura";
            refused(StatusCode::GATEWAY_TIMEOUT, "capture_stalled", detail)
        }
        _ => not_connected(),
    }
}

pub async fn lock(State(api): Ctx, Path(id): Path<String>) -> Response {
    let device = match find(&api, &id) {
        Ok(device) => device,
        Err(response) => return *response,
    };
    let Some((device, typist)) = device.and_then(|device| {
        let typist = device.typist()?;
        Some((device, typist))
    }) else {
        return not_connected();
    };
    if !device.kept.person().act(None) {
        let detail = "otro asistente está usando el iPhone";
        return refused(StatusCode::LOCKED, "ai_busy", detail);
    }
    let (done, answer) = oneshot::channel();
    let command = Command::Button("lock");
    if typist.try_send(Request { command, done }).is_err() {
        return not_connected();
    }
    match timeout(ANSWER_WITHIN, answer).await {
        Ok(Ok(())) => {
            device.record(Kind::Locked { by: Actor::Person });
            ok()
        }
        _ => not_connected(),
    }
}
