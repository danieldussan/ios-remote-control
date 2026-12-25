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
    routing::{get, patch, post, put},
};
use qrcode::{EcLevel, QrCode, render::svg};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    account_api, activity_api, approvals::Approvals, auth, decoder_api, device_api, panel,
    prompt_api, remote, secret_api, state::Shared, stats_api, thumbs::Thumbs, tile_api, unlock_api,
};
use crate::{account::Account, registry::Registry, vault::Vault, viewer::http::same};

const BODY_LIMIT: usize = 16 * 1024;

pub struct Api {
    pub shared: Arc<Shared>,
    pub account: Account,
    /// Shows the sign-in page; a test puts its own.
    pub open_browser: fn(&str),
    pub registry: Arc<Registry>,
    pub vault: Arc<Vault>,
    pub approvals: Arc<Approvals>,
    pub thumbs: Arc<Thumbs>,
    pub key: String,
    pub port: u16,
    /// No iPhone behind this agent.
    pub replay: bool,
}

type Ctx = State<Arc<Api>>;

pub fn error(status: StatusCode, detail: impl std::fmt::Display) -> Response {
    (status, Json(json!({ "detail": detail.to_string() }))).into_response()
}

pub fn ok() -> Response {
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

async fn peers() -> Response {
    Json(remote::ios_peers().await).into_response()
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
        .route("/api/devices", post(device_api::add))
        .route(
            "/api/devices/{id}",
            patch(device_api::rename).delete(device_api::remove),
        )
        .route(
            "/api/devices/{id}/connection",
            put(device_api::set_connection),
        )
        .route("/api/devices/{id}/pair", post(device_api::pair))
        .route("/api/devices/{id}/activate", post(device_api::activate))
        .route("/api/devices/{id}/restart", post(device_api::restart))
        .route("/api/devices/{id}/stats", get(stats_api::stats))
        .route("/api/devices/{id}/thumb", get(tile_api::thumb))
        .route("/api/devices/{id}/screenshot", get(tile_api::screenshot))
        .route("/api/devices/{id}/lock", post(tile_api::lock))
        .route("/api/devices/{id}/unlock", post(unlock_api::unlock))
        .route("/api/devices/{id}/prompt", post(prompt_api::complete))
        .route(
            "/api/devices/{id}/activity",
            get(activity_api::list).post(activity_api::add),
        )
        .route("/api/remote/enable", post(remote_enable))
        .route_layer(middleware::from_fn_with_state(
            api.clone(),
            account_api::open_only,
        ));
    // The browser comes back to 127.0.0.1 of this computer.
    let local = Router::new()
        .route("/api/settings", put(activity_api::set_settings))
        .route("/api/account/login", post(account_api::login))
        .route("/api/account/logout", post(account_api::logout))
        .route("/api/account/check", post(account_api::check))
        // Pictures of the screen go through it.
        .route("/ws/decoder", get(decoder_api::socket))
        .route(
            "/api/secrets/{name}",
            put(secret_api::save).delete(secret_api::remove),
        )
        .route_layer(middleware::from_fn(account_api::local_only));
    // Types on the iPhone, or sets what will be typed, so both checks; the last layer
    // answers first.
    let typing = Router::new()
        .route("/api/secret/type", post(secret_api::type_secret))
        .route("/api/devices/{id}/unlock", put(unlock_api::set))
        .route("/api/devices/{id}/prompts", put(prompt_api::set))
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
        .route("/api/settings", get(activity_api::settings))
        .route("/api/logs", get(logs))
        .route("/api/devices", get(device_api::list))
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

    #[test]
    fn the_qr_is_an_svg() {
        assert!(qr_svg("https://host:8444/?key=k").unwrap().contains("<svg"));
    }
}
