//! The secret routes. A value comes in once and never goes out.

use std::{sync::Arc, time::Duration};

use axum::{
    Json,
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use tokio::{sync::oneshot, time::timeout};

use super::{api::Api, approvals::Refusal, gate};
use crate::{
    secret::Secret,
    vault::{Unusable, VALUE_LIMIT, Vault, valid_name},
    viewer::session::{Command, Request},
};

/// The key store may be showing a prompt.
const VAULT_TIMEOUT: Duration = Duration::from_secs(60);
const TYPE_TIMEOUT: Duration = Duration::from_secs(15);

type Ctx = State<Arc<Api>>;
type Failure = (StatusCode, &'static str, &'static str);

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
const DEVICE_REQUIRED: Failure = (
    StatusCode::BAD_REQUEST,
    "device_required",
    "hay varios iPhone: no se puede saber en cuál escribir",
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
fn field(body: &[u8], field: &str) -> Result<String, Failure> {
    let mut body: Value = serde_json::from_slice(body).map_err(|_| BAD_BODY)?;
    match body.get_mut(field).map(Value::take) {
        Some(Value::String(text)) => Ok(text),
        _ => Err(BAD_BODY),
    }
}

async fn in_vault<T: Send + 'static>(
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

async fn typed(api: &Api, name: &str) -> Result<(), Failure> {
    if !api.vault.names().iter().any(|known| known == name) {
        return Err(UNKNOWN);
    }
    // Never one of several by guess, even if the others come and go meanwhile.
    if api.shared.several() {
        return Err(DEVICE_REQUIRED);
    }
    let device = api.shared.only().ok_or(NOT_CONNECTED)?;
    // Nobody is asked for nothing.
    device.typist().ok_or(NOT_CONNECTED)?;
    api.approvals.ask(name).await.map_err(refused)?;
    // The account may have closed while we waited.
    if gate::refusal(&api.shared.account()).is_some() {
        return Err((
            StatusCode::FORBIDDEN,
            "account_required",
            "la cuenta ya no está activa",
        ));
    }
    let typist = device.typist().ok_or(NOT_CONNECTED)?;
    let key = name.to_string();
    let value = in_vault(api, move |vault| vault.get(&key)).await?;
    let (done, answer) = oneshot::channel();
    let command = Command::Secret(value.ok_or(UNKNOWN)?);
    typist
        .try_send(Request { command, done })
        .map_err(|_| NOT_CONNECTED)?;
    match timeout(TYPE_TIMEOUT, answer).await {
        Ok(Ok(())) => Ok(()),
        _ => Err(TYPING_FAILED),
    }
}

pub async fn type_secret(State(api): Ctx, body: Bytes) -> Response {
    let result = async {
        let name = field(&body, "name")?;
        if !valid_name(&name) {
            return Err(BAD_NAME);
        }
        let result = typed(&api, &name).await;
        // Under the bypass this is the only trace the owner has.
        let outcome = result.err().map_or("escrita", |(_, code, _)| code);
        api.shared.log(&format!("clave {name}: {outcome}"));
        result
    };
    respond(result.await)
}
