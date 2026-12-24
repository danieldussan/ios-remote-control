//! The HTTP API of the panel: the contract the Python agent serves.

use std::sync::Arc;

use axum::{
    Json, Router,
    body::{Body, to_bytes},
    extract::{
        DefaultBodyLimit, Request, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use qrcode::{EcLevel, QrCode, render::svg};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{account_api, approvals::Approvals, auth, panel, remote, secret_api, state::Shared};
use crate::{
    account::Account,
    config::{DEFAULT_PORT, Entry, Mode},
    device::{lockdown, pairing},
    registry::{self, Registry},
    vault::Vault,
    viewer::http::same,
};

const BODY_LIMIT: usize = 16 * 1024;

pub struct Api {
    pub shared: Arc<Shared>,
    pub account: Account,
    /// Shows the sign-in page; a test puts its own.
    pub open_browser: fn(&str),
    pub registry: Arc<Registry>,
    pub vault: Arc<Vault>,
    pub approvals: Arc<Approvals>,
    pub key: String,
    pub port: u16,
    /// No iPhone behind this agent.
    pub replay: bool,
}

type Ctx = State<Arc<Api>>;

pub fn error(status: StatusCode, detail: impl std::fmt::Display) -> Response {
    (status, Json(json!({ "detail": detail.to_string() }))).into_response()
}

fn ok() -> Response {
    Json(json!({ "ok": true })).into_response()
}

#[derive(Deserialize)]
struct Login {
    key: String,
}

async fn login(State(api): Ctx, headers: HeaderMap, Json(body): Json<Login>) -> Response {
    if !same(&body.key, &api.key) {
        return error(StatusCode::UNAUTHORIZED, "clave incorrecta");
    }
    let cookie = auth::set_cookie(&api.key, &headers);
    ([(header::SET_COOKIE, cookie)], ok()).into_response()
}

async fn status(State(api): Ctx) -> Response {
    Json(api.shared.snapshot()).into_response()
}

async fn logs(State(api): Ctx) -> Response {
    Json(api.shared.logs()).into_response()
}

async fn activate(State(api): Ctx) -> Response {
    if let Some(device) = api.shared.device(&first(&api).id) {
        device.activate.notify_one();
    }
    ok()
}

async fn restart(State(api): Ctx) -> Response {
    if let Some(device) = api.shared.device(&first(&api).id) {
        device.restart.notify_waiters();
    }
    ok()
}

async fn version() -> Response {
    let version = env!("CARGO_PKG_VERSION");
    Json(json!({ "name": "ares-connect", "version": version })).into_response()
}

/// Where an assistant finds this agent. Nothing for an AppImage: its files move on every run.
async fn mcp_command() -> Response {
    // Not by `APPIMAGE`: a native install started from an AppImage editor inherits it.
    let mount = std::env::var_os("APPDIR").filter(|dir| !dir.is_empty());
    let command = std::env::current_exe()
        .ok()
        .filter(|exe| mount.is_none_or(|dir| !exe.starts_with(dir)));
    Json(json!({ "command": command.map(|path| path.display().to_string()) })).into_response()
}

async fn follow(mut socket: WebSocket, shared: Arc<Shared>) {
    let mut snapshots = shared.subscribe();
    loop {
        let text = serde_json::to_string(&*snapshots.borrow_and_update());
        let Ok(text) = text else { return };
        if socket.send(Message::Text(text.into())).await.is_err() {
            return;
        }
        loop {
            tokio::select! {
                changed = snapshots.changed() => match changed {
                    Ok(()) => break,
                    Err(_) => return,
                },
                // The panel sends nothing: this notices that it went away.
                received = socket.recv() => if !matches!(received, Some(Ok(_))) {
                    return;
                },
            }
        }
    }
}

async fn socket(State(api): Ctx, upgrade: WebSocketUpgrade) -> Response {
    let shared = api.shared.clone();
    upgrade.on_upgrade(move |socket| follow(socket, shared))
}

async fn connection(State(api): Ctx) -> Response {
    Json(api.registry.config()).into_response()
}

#[derive(Deserialize)]
struct Connection {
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

fn registry_error(e: registry::Error) -> Response {
    let status = match e {
        registry::Error::Unknown => StatusCode::NOT_FOUND,
        registry::Error::Limit | registry::Error::Duplicate => StatusCode::CONFLICT,
        registry::Error::Write(_) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    error(status, e)
}

/// The one iPhone these routes act on, until there are routes per iPhone.
fn first(api: &Api) -> Entry {
    api.registry.list().swap_remove(0)
}

async fn set_connection(State(api): Ctx, Json(asked): Json<Connection>) -> Response {
    let entry = match change(first(&api), asked) {
        Ok(entry) => entry,
        Err(detail) => return error(StatusCode::BAD_REQUEST, detail),
    };
    let saved = api
        .registry
        .set_connection(&entry.id, entry.mode, entry.host, entry.port);
    if let Err(e) = saved {
        return registry_error(e);
    }
    Json(api.registry.config()).into_response()
}

async fn peers() -> Response {
    Json(remote::ios_peers().await).into_response()
}

#[derive(Deserialize)]
struct Pair {
    host: Option<String>,
    port: Option<u16>,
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

/// Pairs over USB (no prompt) so that the network can be used afterwards.
async fn pair_network(State(api): Ctx, Json(asked): Json<Pair>) -> Response {
    const NEEDS_USB: &str = "conecta el iPhone por USB";
    if api.replay {
        return error(StatusCode::CONFLICT, NEEDS_USB);
    }
    let entry = first(&api);
    let which = api.registry.which(&entry.id);
    let paired = isolated(|| {
        Box::new(async move {
            let device = lockdown::detect(&which)
                .await
                .map_err(|e| (StatusCode::CONFLICT, format!("{NEEDS_USB}: {e}")))?;
            pairing::pair_usb(&device.udid)
                .await
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")))?;
            Ok::<_, (StatusCode, String)>(device)
        })
    })
    .await;
    let device = match paired {
        Some(Ok(device)) => device,
        Some(Err((status, detail))) => return error(status, detail),
        None => return error(StatusCode::INTERNAL_SERVER_ERROR, "pairing failed"),
    };
    let host = asked.host.filter(|h| !h.is_empty()).or(entry.host);
    let port = asked.port.unwrap_or(DEFAULT_PORT);
    let saved = api
        .registry
        .claim(&entry.id, device.udid, device.name)
        .and_then(|claimed| {
            api.registry
                .set_connection(&claimed.id, claimed.mode, host, port)
        });
    if let Err(e) = saved {
        return registry_error(e);
    }
    Json(api.registry.config()).into_response()
}

async fn remote_info(api: &Api) -> Value {
    let viewer_port = api.registry.config().viewer_port;
    let me = remote::tailscale_self().await;
    let mut info = json!({
        "tailscale": me,
        "viewer_port": viewer_port,
        "viewer_https_port": remote::VIEWER_HTTPS,
        "operator_hint": remote::OPERATOR_HINT,
        "enabled": false,
        "key": api.key,
    });
    if let Some(me) = me {
        info["enabled"] = remote::is_enabled(api.port, viewer_port).await.into();
        info["panel_url"] = remote::panel_url(&me.dns_name).into();
    }
    info
}

async fn remote_status(State(api): Ctx) -> Response {
    Json(remote_info(&api).await).into_response()
}

async fn remote_enable(State(api): Ctx) -> Response {
    let viewer_port = api.registry.config().viewer_port;
    match remote::enable(api.port, viewer_port).await {
        Ok(()) => Json(remote_info(&api).await).into_response(),
        Err(detail) => error(StatusCode::INTERNAL_SERVER_ERROR, detail),
    }
}

async fn remote_disable(State(api): Ctx) -> Response {
    let viewer_port = api.registry.config().viewer_port;
    match remote::disable(api.port, viewer_port).await {
        Ok(()) => Json(remote_info(&api).await).into_response(),
        Err(detail) => error(StatusCode::INTERNAL_SERVER_ERROR, detail),
    }
}

fn qr_svg(text: &str) -> Option<String> {
    let code = QrCode::with_error_correction_level(text, EcLevel::M).ok()?;
    Some(
        code.render::<svg::Color>()
            .module_dimensions(6, 6)
            .dark_color(svg::Color("#0d1017"))
            .light_color(svg::Color("#ffffff"))
            .build(),
    )
}

async fn remote_qr(State(api): Ctx) -> Response {
    let Some(me) = remote::tailscale_self().await else {
        return error(StatusCode::CONFLICT, "tailscale no disponible");
    };
    let url = format!("{}/?key={}", remote::panel_url(&me.dns_name), api.key);
    match qr_svg(&url) {
        Some(svg) => ([(header::CONTENT_TYPE, "image/svg+xml")], svg).into_response(),
        None => error(StatusCode::INTERNAL_SERVER_ERROR, "qr"),
    }
}

/// Reads the body before anything can answer without it: Windows resets a connection closed with
/// data still unread, and the client gets a network error instead of the refusal.
async fn read_body(request: Request, next: Next) -> Response {
    let (parts, body) = request.into_parts();
    match to_bytes(body, BODY_LIMIT).await {
        Ok(bytes) => {
            next.run(Request::from_parts(parts, Body::from(bytes)))
                .await
        }
        Err(_) => error(StatusCode::PAYLOAD_TOO_LARGE, "body"),
    }
}

pub fn router(api: Arc<Api>) -> Router {
    // Whatever makes the iPhone or remote access act. A new control route goes here.
    let control = Router::new()
        .route("/api/activate", post(activate))
        .route("/api/restart", post(restart))
        .route("/api/pair-network", post(pair_network))
        .route("/api/remote/enable", post(remote_enable))
        .route("/api/connection", put(set_connection))
        .route_layer(middleware::from_fn_with_state(
            api.clone(),
            account_api::open_only,
        ));
    // The browser comes back to 127.0.0.1 of this computer.
    let local = Router::new()
        .route("/api/account/login", post(account_api::login))
        .route("/api/account/logout", post(account_api::logout))
        .route("/api/account/check", post(account_api::check))
        .route(
            "/api/secrets/{name}",
            put(secret_api::save).delete(secret_api::remove),
        )
        .route_layer(middleware::from_fn(account_api::local_only));
    // Types on the iPhone, so both checks; the last layer answers first.
    let typing = Router::new()
        .route("/api/secret/type", post(secret_api::type_secret))
        .route_layer(middleware::from_fn_with_state(
            api.clone(),
            account_api::open_only,
        ))
        .route_layer(middleware::from_fn(account_api::local_only));
    Router::new()
        .route("/api/version", get(version))
        .route("/api/account", get(account_api::status))
        .route("/api/auth/login", post(login))
        .route("/api/auth/check", get(async || ok()))
        .route("/api/status", get(status))
        .route("/api/secrets", get(secret_api::list))
        .route("/api/mcp", get(mcp_command))
        .route("/api/logs", get(logs))
        .route("/api/connection", get(connection))
        .route("/api/tailscale/peers", get(peers))
        .route("/api/remote", get(remote_status))
        .route("/api/remote/disable", post(remote_disable))
        .route("/api/remote/qr", get(remote_qr))
        .route("/ws", get(socket))
        .merge(control)
        .merge(local)
        .merge(typing)
        .fallback(panel::file)
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(middleware::from_fn_with_state(api.clone(), auth::guard))
        .layer(middleware::from_fn(read_body))
        .with_state(api)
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

    #[test]
    fn the_qr_is_an_svg() {
        assert!(qr_svg("https://host:8444/?key=k").unwrap().contains("<svg"));
    }
}
