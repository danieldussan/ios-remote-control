//! The routes of each iPhone: the registry, and what its session can be asked.

use std::sync::Arc;

use axum::{
    Json,
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::json;

use super::{
    api::{Api, ok},
    state::DeviceState,
    unlock_api::forget_pin_of,
};
use crate::{
    config::{DEFAULT_PORT, Entry, MAX_DEVICES, Mode},
    device::{
        lockdown::{self, Which},
        pairing,
    },
    registry,
};

const NAME_LIMIT: usize = 64;
const NEEDS_USB: &str = "conecta el iPhone por USB";

type Ctx = State<Arc<Api>>;

pub(super) fn refused(status: StatusCode, code: &str, detail: impl std::fmt::Display) -> Response {
    let body = json!({ "detail": detail.to_string(), "code": code });
    (status, Json(body)).into_response()
}

fn registry_error(e: registry::Error) -> Response {
    let (status, code) = match e {
        registry::Error::Unknown => (StatusCode::NOT_FOUND, "unknown_device"),
        registry::Error::Limit => (StatusCode::CONFLICT, "limit"),
        registry::Error::Duplicate => (StatusCode::CONFLICT, "duplicate"),
        registry::Error::Write(_) => (StatusCode::INTERNAL_SERVER_ERROR, "write"),
    };
    refused(status, code, e)
}

fn needs_usb(detail: impl std::fmt::Display) -> Response {
    refused(StatusCode::CONFLICT, "needs_usb", detail)
}

/// An entry as the panel sees it. A UDID alone is not a pairing, so that is said apart.
#[derive(serde::Serialize)]
struct Listed {
    #[serde(flatten)]
    entry: Entry,
    paired: bool,
}

impl From<Entry> for Listed {
    fn from(entry: Entry) -> Listed {
        let paired = entry.udid.as_deref().is_some_and(pairing::is_paired);
        Listed { entry, paired }
    }
}

fn saved(done: Result<Entry, registry::Error>) -> Response {
    match done {
        Ok(entry) => Json(Listed::from(entry)).into_response(),
        Err(e) => registry_error(e),
    }
}

fn entry(api: &Api, id: &str) -> Result<Entry, registry::Error> {
    let entries = api.registry.list();
    let found = entries.into_iter().find(|entry| entry.id == id);
    found.ok_or(registry::Error::Unknown)
}

/// The futures of `idevice` are not `Send`, so they run on their own thread.
async fn isolated<T: Send + 'static>(
    work: impl FnOnce() -> Box<dyn Future<Output = T>> + Send + 'static,
) -> Option<T> {
    let runtime = tokio::runtime::Handle::current();
    tokio::task::spawn_blocking(move || runtime.block_on(Box::into_pin(work())))
        .await
        .ok()
}

#[derive(serde::Serialize)]
struct Found {
    udid: String,
    /// Known once the iPhone trusts this computer.
    name: Option<String>,
}

/// On the cable and not registered.
async fn found(registered: Vec<Entry>) -> Vec<Found> {
    let listed = isolated(|| {
        Box::new(async move {
            let mut found = Vec::new();
            for udid in lockdown::attached().await {
                if registered.iter().any(|d| d.udid.as_ref() == Some(&udid)) {
                    continue;
                }
                let detected = lockdown::detect(&Which::Udid(udid.clone())).await;
                let name = detected.ok().map(|device| device.name);
                found.push(Found { udid, name });
            }
            found
        })
    });
    listed.await.unwrap_or_default()
}

pub async fn list(State(api): Ctx) -> Response {
    let devices = api.registry.list();
    let found = match api.replay {
        true => Vec::new(),
        false => found(devices.clone()).await,
    };
    let devices: Vec<Listed> = devices.into_iter().map(Listed::from).collect();
    Json(json!({ "devices": devices, "found": found, "limit": MAX_DEVICES })).into_response()
}

#[derive(Deserialize)]
pub struct Add {
    udid: String,
}

/// A UDID names the pairing file, so nothing that could be a path.
fn valid_udid(udid: &str) -> bool {
    (1..=64).contains(&udid.len()) && udid.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

pub async fn add(State(api): Ctx, Json(Add { udid }): Json<Add>) -> Response {
    if !valid_udid(&udid) {
        return refused(StatusCode::BAD_REQUEST, "bad_udid", "UDID no válido");
    }
    saved(api.registry.add(udid, None))
}

#[derive(Deserialize)]
pub struct Rename {
    name: String,
}

pub async fn rename(State(api): Ctx, Path(id): Path<String>, Json(body): Json<Rename>) -> Response {
    let name = body.name.trim();
    if !(1..=NAME_LIMIT).contains(&name.chars().count()) {
        let detail = "el nombre debe tener entre 1 y 64 caracteres";
        return refused(StatusCode::BAD_REQUEST, "bad_name", detail);
    }
    saved(api.registry.rename(&id, name.into()))
}

pub async fn remove(State(api): Ctx, Path(id): Path<String>) -> Response {
    let was_on = entry(&api, &id).is_ok_and(|entry| entry.auto_unlock);
    if let Err(e) = api.registry.remove(&id) {
        return registry_error(e);
    }
    if let Some(marker) = api.shared.marker(&id) {
        let _ = std::fs::remove_file(marker);
    }
    let pin_left = forget_pin_of(&api, &id, was_on).await;
    if pin_left {
        api.shared
            .log("no se pudo borrar el PIN del iPhone quitado");
    }
    api.approvals.drop_device(&id);
    api.thumbs.erase(&id);
    api.shared.forget_activity_of(&id);
    match pin_left {
        true => Json(json!({ "ok": true, "pin_left": true })).into_response(),
        false => ok(),
    }
}

#[derive(Deserialize)]
pub struct Connection {
    mode: String,
    host: Option<String>,
    port: Option<i64>,
}

/// The new settings, or why they cannot be used.
fn change(mut config: Entry, asked: Connection) -> Result<Entry, String> {
    config.mode = match asked.mode.as_str() {
        "usb" => Mode::Usb,
        "network" => Mode::Network,
        "auto" => Mode::Auto,
        _ => return Err("mode debe ser 'usb', 'network' o 'auto'".into()),
    };
    if let Some(host) = asked.host.filter(|h| !h.is_empty()) {
        config.host = Some(host);
    }
    if config.mode != Mode::Usb && (config.host.is_none() || config.udid.is_none()) {
        return Err(format!(
            "modo {} requiere host y udid (empareja primero por USB)",
            asked.mode
        ));
    }
    let port = asked.port.unwrap_or(i64::from(DEFAULT_PORT));
    config.port = u16::try_from(port)
        .ok()
        .filter(|port| *port > 0)
        .ok_or("puerto invalido")?;
    Ok(config)
}

pub async fn set_connection(
    State(api): Ctx,
    Path(id): Path<String>,
    Json(asked): Json<Connection>,
) -> Response {
    let current = match entry(&api, &id) {
        Ok(current) => current,
        Err(e) => return registry_error(e),
    };
    match change(current, asked) {
        Ok(new) => saved(
            api.registry
                .set_connection(&id, new.mode, new.host, new.port),
        ),
        Err(detail) => refused(StatusCode::BAD_REQUEST, "bad_connection", detail),
    }
}

#[derive(Deserialize)]
pub struct Pair {
    host: Option<String>,
    port: Option<u16>,
}

/// Pairs over USB (no prompt) so that the network can be used afterwards.
pub async fn pair(State(api): Ctx, Path(id): Path<String>, Json(asked): Json<Pair>) -> Response {
    let current = match entry(&api, &id) {
        Ok(current) => current,
        Err(e) => return registry_error(e),
    };
    // Only this entry's iPhone, never whichever is on the cable.
    let Some(udid) = current.udid.filter(|_| !api.replay) else {
        return needs_usb(NEEDS_USB);
    };
    let paired = isolated(|| {
        Box::new(async move {
            let device = lockdown::detect(&Which::Udid(udid))
                .await
                .map_err(|e| needs_usb(format!("{NEEDS_USB}: {e}")))?;
            pairing::pair_usb(&device.udid).await.map_err(|e| {
                let status = StatusCode::INTERNAL_SERVER_ERROR;
                refused(status, "pairing", format!("{e:#}"))
            })?;
            Ok::<_, Response>(device)
        })
    })
    .await;
    let device = match paired {
        Some(Ok(device)) => device,
        Some(Err(response)) => return response,
        None => {
            let status = StatusCode::INTERNAL_SERVER_ERROR;
            return refused(status, "pairing", "pairing failed");
        }
    };
    let host = asked.host.filter(|h| !h.is_empty()).or(current.host);
    let port = asked.port.filter(|port| *port > 0).unwrap_or(DEFAULT_PORT);
    saved(
        api.registry
            .claim(&id, device.udid, device.name)
            .and_then(|claimed| {
                api.registry
                    .set_connection(&claimed.id, claimed.mode, host, port)
            }),
    )
}

pub async fn set_data_saver(State(api): Ctx, Path(id): Path<String>, body: Bytes) -> Response {
    let enabled = serde_json::from_slice::<serde_json::Value>(&body)
        .ok()
        .and_then(|body| body.get("enabled")?.as_bool());
    let Some(enabled) = enabled else {
        return refused(StatusCode::BAD_REQUEST, "bad_body", "petición no válida");
    };
    if let Err(e) = api.registry.set_data_saver(&id, enabled) {
        return registry_error(e);
    }
    if let Some(device) = api.shared.device(&id) {
        device.set_data_saver(enabled);
    }
    ok()
}

/// Tells the session of a registered iPhone.
fn tell(api: &Api, id: &str, what: impl FnOnce(&DeviceState)) -> Response {
    if let Err(e) = entry(api, id) {
        return registry_error(e);
    }
    if let Some(device) = api.shared.device(id) {
        what(&device);
    }
    ok()
}

pub async fn activate(State(api): Ctx, Path(id): Path<String>) -> Response {
    tell(&api, &id, |device| device.activate.notify_one())
}

pub async fn restart(State(api): Ctx, Path(id): Path<String>) -> Response {
    tell(&api, &id, |device| {
        device.restart.notify_waiters();
        // No stream to restart: connect again now. Never `devmode`, it would cut a reboot short.
        let lost = ["unreachable", "error", "reconnecting"];
        if lost.contains(&device.snapshot().stage) {
            device.reconfigure.notify_one();
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(mode: &str, host: Option<&str>, port: Option<i64>) -> Connection {
        Connection {
            mode: mode.into(),
            host: host.map(Into::into),
            port,
        }
    }

    #[test]
    fn network_needs_a_pairing_and_keeps_what_was_not_sent() {
        let fresh = Entry::default();
        assert!(change(fresh.clone(), asked("network", Some("h"), None)).is_err());
        assert!(change(fresh.clone(), asked("wifi", None, None)).is_err());
        assert!(change(fresh.clone(), asked("usb", None, Some(70_000))).is_err());
        assert!(change(fresh.clone(), asked("usb", None, Some(0))).is_err());

        let paired = Entry {
            udid: Some("U".into()),
            ..fresh
        };
        let network = change(paired, asked("auto", Some("100.1.1.1"), None)).unwrap();
        assert_eq!(network.port, 49152);
        let usb = change(network, asked("usb", None, None)).unwrap();
        assert_eq!(usb.host.as_deref(), Some("100.1.1.1"));
    }
}
