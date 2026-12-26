//! The secret routes. A value comes in once and never goes out.

use std::{sync::Arc, time::Duration};

use axum::{
    Json,
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use tokio::{sync::oneshot, time::timeout};

use super::{api::Api, approvals::Refusal, gate, state::DeviceState};
use crate::{
    activity::Kind,
    device::model,
    secret::Secret,
    vault::{Unusable, VALUE_LIMIT, Vault, valid_name},
    viewer::{
        http::ACTOR,
        session::{Command, Request},
    },
};

/// The key store may be showing a prompt.
pub(crate) const VAULT_TIMEOUT: Duration = Duration::from_secs(60);
const TYPE_TIMEOUT: Duration = Duration::from_secs(15);

type Ctx = State<Arc<Api>>;
pub(super) type Failure = (StatusCode, &'static str, &'static str);

const BAD_NAME: Failure = (
    StatusCode::BAD_REQUEST,
    "bad_name",
    "nombre no válido: mayúsculas, números y _, empezando por letra (máximo 64)",
);
const BAD_VALUE: Failure = (
    StatusCode::BAD_REQUEST,
    "bad_value",
    "el valor debe tener entre 1 y 1024 bytes",
);
const BAD_BODY: Failure = (StatusCode::BAD_REQUEST, "bad_body", "petición no válida");
const UNKNOWN: Failure = (
    StatusCode::NOT_FOUND,
    "unknown_secret",
    "no hay ninguna clave con ese nombre",
);
const KEY_STORE: Failure = (
    StatusCode::INTERNAL_SERVER_ERROR,
    "key_store",
    "no se pudo usar el almacén de claves del sistema",
);
const NOT_CONNECTED: Failure = (
    StatusCode::SERVICE_UNAVAILABLE,
    "not_connected",
    "el iPhone no está conectado",
);
const UNKNOWN_DEVICE: Failure = (
    StatusCode::NOT_FOUND,
    "unknown_device",
    "iPhone desconocido",
);
const PERSON_CONTROL: Failure = (
    StatusCode::CONFLICT,
    "person_control",
    "una persona está usando el iPhone",
);
const LOCKED: Failure = (
    StatusCode::CONFLICT,
    "locked",
    "el iPhone se bloqueó, así que no se escribió la clave: mira la pantalla de nuevo",
);
const DEVICE_REQUIRED: Failure = (
    StatusCode::BAD_REQUEST,
    "device_required",
    "hay varios iPhone: indica en cuál escribir",
);
const AI_BUSY: Failure = (
    StatusCode::LOCKED,
    "ai_busy",
    "otro asistente está usando el iPhone",
);
const TYPING_FAILED: Failure = (
    StatusCode::BAD_GATEWAY,
    "typing_failed",
    "no se pudo escribir en el iPhone",
);

fn refused(refusal: Refusal) -> Failure {
    match refusal {
        Refusal::Denied => (
            StatusCode::FORBIDDEN,
            "denied",
            "el usuario no permitió escribir la clave",
        ),
        Refusal::NoAnswer => (
            StatusCode::FORBIDDEN,
            "no_answer",
            "el usuario no respondió en la app",
        ),
        Refusal::Busy => (
            StatusCode::CONFLICT,
            "busy",
            "ya hay otra clave esperando aprobación",
        ),
        Refusal::NoApp => (
            StatusCode::CONFLICT,
            "no_app",
            "abre la app Ares Connect para aprobar",
        ),
    }
}

fn respond(result: Result<(), Failure>) -> Response {
    match result {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err((status, code, detail)) => {
            (status, Json(json!({ "detail": detail, "code": code }))).into_response()
        }
    }
}

/// The string in `field`, moved out of the body. Parsed by hand: the errors of
/// the `Json` extractor quote what was sent.
pub(super) fn field(body: &[u8], field: &str) -> Result<String, Failure> {
    let mut body: Value = serde_json::from_slice(body).map_err(|_| BAD_BODY)?;
    match body.get_mut(field).map(Value::take) {
        Some(Value::String(text)) => Ok(text),
        _ => Err(BAD_BODY),
    }
}

pub(super) async fn in_vault<T: Send + 'static>(
    api: &Api,
    work: impl FnOnce(&Vault) -> Result<T, Unusable> + Send + 'static,
) -> Result<T, Failure> {
    let vault = api.vault.clone();
    let done = tokio::task::spawn_blocking(move || work(&vault));
    match timeout(VAULT_TIMEOUT, done).await {
        Ok(Ok(Ok(value))) => Ok(value),
        _ => Err(KEY_STORE),
    }
}

pub async fn list(State(api): Ctx) -> Response {
    Json(json!({ "names": api.vault.names() })).into_response()
}

pub async fn save(State(api): Ctx, Path(name): Path<String>, body: Bytes) -> Response {
    let saved = async {
        if !valid_name(&name) {
            return Err(BAD_NAME);
        }
        let value = Secret::new(field(&body, "value")?);
        if !(1..=VALUE_LIMIT).contains(&value.expose().len()) {
            return Err(BAD_VALUE);
        }
        let key = name.clone();
        let saved = in_vault(&api, move |vault| vault.save(&key, value)).await;
        // Also after a failure: the old value may be gone.
        api.approvals.forget(&name);
        saved
    };
    respond(saved.await)
}

pub async fn remove(State(api): Ctx, Path(name): Path<String>) -> Response {
    let removed = async {
        if !valid_name(&name) {
            return Err(BAD_NAME);
        }
        let key = name.clone();
        let removed = in_vault(&api, move |vault| vault.remove(&key)).await;
        api.approvals.forget(&name);
        removed
    };
    respond(removed.await)
}

fn registered(api: &Api, id: &str) -> bool {
    api.registry.list().iter().any(|entry| entry.id == id)
}

/// The iPhone asked for. Never another one instead.
fn resolve(api: &Api, id: Option<&str>) -> Result<Arc<DeviceState>, Failure> {
    let Some(id) = id else {
        // Never one of several by guess, even if the others come and go meanwhile.
        if api.registry.list().len() > 1 || api.shared.several() {
            return Err(DEVICE_REQUIRED);
        }
        return api.shared.only().ok_or(NOT_CONNECTED);
    };
    if !registered(api, id) {
        return Err(UNKNOWN_DEVICE);
    }
    api.shared.device(id).ok_or(NOT_CONNECTED)
}

/// `locked`: the caller already holds the iPhone's lock.
/// Who is typing: the MCP already holds the iPhone's lock, the panel is the person.
#[derive(Clone, Copy, PartialEq)]
enum Caller {
    Ai,
    Person,
    Other,
}

async fn typed(
    api: &Api,
    name: &str,
    device: &DeviceState,
    caller: Caller,
) -> Result<bool, Failure> {
    if !api.vault.names().iter().any(|known| known == name) {
        return Err(UNKNOWN);
    }
    // Nobody is asked for nothing.
    device.typist().ok_or(NOT_CONNECTED)?;
    let id = device.id();
    let person = device.kept.person();
    // Listening before looking: a `take` in between is not missed.
    let mut taken = person.taking();
    let panel = caller == Caller::Person;
    if !panel && person.in_control() {
        return Err(PERSON_CONTROL);
    }
    if panel && !person.act(None) {
        return Err(AI_BUSY);
    }
    // A 1.x MCP holds no lock: taken here until the value is typed.
    let _turn = match caller {
        Caller::Other => person.turn().map_err(|_| AI_BUSY)?,
        Caller::Ai | Caller::Person => None,
    };
    tokio::select! {
        asked = api.approvals.ask(name, &id, device.name()) => asked.map_err(refused)?,
        // Dropping the request withdraws it.
        Ok(()) = taken.changed(), if !panel => return Err(PERSON_CONTROL),
    }
    let key = name.to_string();
    let value = in_vault(api, move |vault| vault.get(&key)).await?;
    // It may have locked while we waited, and keys on a lock screen count as a passcode try.
    let unlocks = api
        .registry
        .list()
        .iter()
        .any(|e| e.id == id && e.auto_unlock);
    if !panel && unlocks && device.read_locked().await == Some(true) {
        return Err(LOCKED);
    }
    // The account, the iPhone or who holds it may have changed while we waited.
    if gate::refusal(&api.shared.account()).is_some() {
        return Err((
            StatusCode::FORBIDDEN,
            "account_required",
            "la cuenta ya no está activa",
        ));
    }
    if !registered(api, &id) {
        return Err(UNKNOWN_DEVICE);
    }
    if !panel && device.kept.person().in_control() {
        return Err(PERSON_CONTROL);
    }
    // The approval may have outlasted the person's 5 s hold.
    if panel && !device.kept.person().act(None) {
        return Err(AI_BUSY);
    }
    let typist = device.typist().ok_or(NOT_CONNECTED)?;
    let (done, answer) = oneshot::channel();
    let value = value.ok_or(UNKNOWN)?;
    let pasted = value.keys().is_none();
    let command = Command::Secret(value);
    let _private = device.kept.private().hold();
    typist
        .try_send(Request { command, done })
        .map_err(|_| NOT_CONNECTED)?;
    match timeout(TYPE_TIMEOUT, answer).await {
        Ok(Ok(())) => Ok(pasted),
        _ => Err(TYPING_FAILED),
    }
}

/// `device` of the body; absent and `null` are the same.
fn asked_device(body: &[u8]) -> Result<Option<String>, Failure> {
    let mut body: Value = serde_json::from_slice(body).map_err(|_| BAD_BODY)?;
    match body.get_mut("device").map(Value::take) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(id)) => Ok(Some(id)),
        _ => Err(BAD_BODY),
    }
}

pub async fn type_secret(State(api): Ctx, headers: HeaderMap, body: Bytes) -> Response {
    let caller = match headers.get(ACTOR) {
        Some(actor) if actor == "ai" => Caller::Ai,
        Some(actor) if actor == "person" => Caller::Person,
        _ => Caller::Other,
    };
    let mut model = None;
    let result = async {
        let name = field(&body, "name")?;
        if !valid_name(&name) {
            return Err(BAD_NAME);
        }
        let device = resolve(&api, asked_device(&body)?.as_deref());
        model = device.as_ref().ok().and_then(|device| device.model());
        let result = match &device {
            Ok(device) => typed(&api, &name, device, caller).await,
            Err(failure) => Err(*failure),
        };
        // Under the bypass this is the only trace the owner has.
        let outcome = result.err().map_or("escrita", |(_, code, _)| code);
        let line = format!("clave {name}: {outcome}");
        match &device {
            Ok(device) => {
                device.log(&line);
                device.record(Kind::Secret {
                    name: name.clone(),
                    outcome: result.err().map_or("ok", |(_, code, _)| code).into(),
                });
            }
            Err(_) => api.shared.log(&line),
        }
        result
    };
    match result.await {
        // The caller must not take a paste for done: iOS may have refused it.
        Ok(true) => Json(json!({ "ok": true, "pasted": true })).into_response(),
        Ok(false) => respond(Ok(())),
        Err((status, code, detail)) => refused_typing(status, code, detail, model.as_deref()),
    }
}

fn refused_typing(status: StatusCode, code: &str, detail: &str, model: Option<&str>) -> Response {
    let detail = model::wording(detail, model);
    (status, Json(json!({ "detail": detail, "code": code }))).into_response()
}
