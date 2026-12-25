//! The routes that confirm an app's passcode prompt with the saved PIN.

use std::sync::Arc;

use axum::{
    Json,
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};

use super::{
    api::{Api, ok},
    device_api::refused,
    prompt::{self, Refusal},
    state::DeviceState,
    unlock::Failure,
    unlock_api::{Caller, Iphone, Synced, answer},
};
use crate::{
    activity::Kind,
    config::Entry,
    device::model::{self, Way},
};

type Ctx = State<Arc<Api>>;

fn explain(refusal: Refusal) -> (StatusCode, &'static str, &'static str) {
    use Failure as F;
    use StatusCode as S;
    match refusal {
        Refusal::Locked => (
            S::CONFLICT,
            "locked",
            "el iPhone está bloqueado: esto es solo para las confirmaciones dentro de las apps",
        ),
        Refusal::Unproven => (
            S::CONFLICT,
            "pin_unproven",
            "el PIN guardado todavía no ha abierto este iPhone: bloquéalo y deja que Ares Connect lo desbloquee una vez",
        ),
        Refusal::Spent => (
            S::CONFLICT,
            "prompt_limit",
            "ya se usaron las confirmaciones de este desbloqueo: bloquea el iPhone y deja que Ares Connect lo desbloquee otra vez",
        ),
        Refusal::Unsure => (
            S::BAD_GATEWAY,
            "prompt_unsure",
            "el PIN puede haberse escrito o no: no repitas, compruébalo con una captura",
        ),
        Refusal::Stopped(F::Off) => (
            S::CONFLICT,
            "prompts_off",
            "la confirmación con el PIN dentro de las apps está desactivada en este iPhone",
        ),
        Refusal::Stopped(F::Failed) => (
            S::CONFLICT,
            "prompt_failed",
            "un intento anterior no terminó bien: pide a la persona que confirme a mano y guarde el PIN otra vez",
        ),
        Refusal::Stopped(F::NoKeypad) => (
            S::CONFLICT,
            "no_prompt",
            "no se llegó a escribir el PIN: pide a la persona que confirme a mano",
        ),
        Refusal::Stopped(F::Unsupported) => (
            S::CONFLICT,
            "unsupported_model",
            "la confirmación con el PIN solo está disponible en iPhones con Face ID",
        ),
        Refusal::Stopped(other) => answer(other),
    }
}

fn respond(refusal: Refusal, device_model: Option<&str>) -> Response {
    let (status, code, detail) = explain(refusal);
    refused(status, code, model::wording(detail, device_model))
}

async fn run(api: &Api, device: &DeviceState, caller: Caller) -> Result<(), Refusal> {
    let marker = device.marker().ok_or(Failure::Marker)?;
    let _one = device.unlocking.lock().await;
    let _synced = Synced(device);
    // No picture of the PIN is taken or kept.
    let _private = api.thumbs.hold(&device.id());
    let option = |entry: &Entry| entry.complete_prompts;
    let mut iphone = Iphone::new(api, device, caller, option);
    prompt::run(&mut iphone, &marker).await
}

fn entry(api: &Api, id: &str) -> Option<Entry> {
    api.registry.list().into_iter().find(|entry| entry.id == id)
}

pub async fn complete(State(api): Ctx, Path(id): Path<String>, headers: HeaderMap) -> Response {
    if entry(&api, &id).is_none() {
        return respond(Failure::UnknownDevice.into(), None);
    }
    let Some(device) = api.shared.device(&id) else {
        let detail = "el iPhone no está conectado";
        return refused(StatusCode::SERVICE_UNAVAILABLE, "not_connected", detail);
    };
    let caller = Caller::from(&headers);
    // Its own task: a caller that hangs up must not leave the PIN typed and not written down.
    let task = tokio::spawn(async move {
        let result = run(&api, &device, caller).await;
        let outcome = result.err().map_or("ok", |refusal| explain(refusal).1);
        device.log(&format!("confirmación con PIN: {outcome}"));
        device.record(Kind::Prompt {
            by: caller.actor(),
            outcome: outcome.into(),
        });
        match result {
            Ok(()) => Json(json!({ "completed": true })).into_response(),
            Err(refusal) => respond(refusal, device.model().as_deref()),
        }
    });
    task.await
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

pub async fn set(State(api): Ctx, Path(id): Path<String>, body: Bytes) -> Response {
    let Some(entry) = entry(&api, &id) else {
        return respond(Failure::UnknownDevice.into(), None);
    };
    let enabled = serde_json::from_slice::<Value>(&body)
        .ok()
        .and_then(|body| body.get("enabled").and_then(Value::as_bool));
    let Some(enabled) = enabled else {
        return refused(StatusCode::BAD_REQUEST, "bad_body", "petición no válida");
    };
    let device = api.shared.device(&id);
    if enabled {
        if !entry.auto_unlock {
            let detail = "primero activa el desbloqueo automático";
            return refused(StatusCode::CONFLICT, "unlock_required", detail);
        }
        let device_model = device.as_ref().and_then(|device| device.model());
        // Unknown until it connects once: that is no verdict on the model.
        if device_model.is_none() {
            let detail = "el iPhone no está conectado";
            return refused(StatusCode::SERVICE_UNAVAILABLE, "not_connected", detail);
        }
        if device_model.as_deref().and_then(model::way) != Some(Way::Swipe) {
            return respond(Failure::Unsupported.into(), device_model.as_deref());
        }
    }
    if api.registry.set_complete_prompts(&id, enabled).is_err() {
        let status = StatusCode::INTERNAL_SERVER_ERROR;
        return refused(status, "write", "no se pudo guardar");
    }
    if let Some(device) = device {
        device.set_complete_prompts(enabled);
    }
    ok()
}
