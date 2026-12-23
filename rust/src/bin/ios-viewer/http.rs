//! The loopback HTTP contract. Every route needs the token.

use std::{
    convert::Infallible,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};

use axum::{
    Json, Router,
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderMap, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::{mpsc, oneshot};

use crate::session::{self, Command, Hub, ScreenshotAsk};

const COOKIE: &str = "iosrc";
const BODY_LIMIT: usize = 16 * 1024;
const TEXT_LIMIT: usize = 4000;
const KEYS_LIMIT: usize = 16;

pub struct App {
    pub token: String,
    pub hub: Hub,
    pub commands: mpsc::Sender<session::Request>,
    pub screenshots: mpsc::Sender<ScreenshotAsk>,
}

type Shared = State<Arc<App>>;

/// Constant time for equal lengths; the length of the token is not a secret.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0, |diff, (x, y)| diff | (x ^ y))
            == 0
}

fn cookie_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .find_map(|pair| pair.trim().strip_prefix(COOKIE)?.strip_prefix('='))
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Touch {
    Contact { x: u16, y: u16 },
    Release { x: u16, y: u16 },
    Tap { x: u16, y: u16 },
}

#[derive(Deserialize)]
struct Keys {
    usages: Vec<u8>,
}

#[derive(Deserialize)]
struct Button {
    name: String,
}

#[derive(Deserialize)]
struct Clipboard {
    text: String,
}

fn keys_command(usages: Vec<u8>) -> Option<Command> {
    // HID keyboard page, up to the right GUI key.
    (usages.len() <= KEYS_LIMIT && usages.iter().all(|u| (0x01..=0xe7).contains(u)))
        .then_some(Command::Keys(usages))
}

fn button_command(name: &str) -> Option<Command> {
    ["home", "lock", "volume-up", "volume-down"]
        .into_iter()
        .find(|known| *known == name)
        .map(Command::Button)
}

fn paste_command(text: String) -> Option<Command> {
    (!text.is_empty() && text.len() <= TEXT_LIMIT).then_some(Command::Paste(text))
}

/// Answers once the iPhone got it; 503 while disconnected, so nothing is replayed later.
async fn run(app: &App, command: Option<Command>) -> StatusCode {
    let Some(command) = command else {
        return StatusCode::BAD_REQUEST;
    };
    let (done, answer) = oneshot::channel();
    let request = session::Request { command, done };
    if app.commands.try_send(request).is_err() || answer.await.is_err() {
        return StatusCode::SERVICE_UNAVAILABLE;
    }
    StatusCode::NO_CONTENT
}

async fn touch(State(app): Shared, Json(touch): Json<Touch>) -> StatusCode {
    let command = match touch {
        Touch::Contact { x, y } => Command::Touch {
            contact: true,
            x,
            y,
        },
        Touch::Release { x, y } => Command::Touch {
            contact: false,
            x,
            y,
        },
        Touch::Tap { x, y } => Command::Tap { x, y },
    };
    run(&app, Some(command)).await
}

async fn key(State(app): Shared, Json(body): Json<Keys>) -> StatusCode {
    run(&app, keys_command(body.usages)).await
}

async fn button(State(app): Shared, Json(body): Json<Button>) -> StatusCode {
    run(&app, button_command(&body.name)).await
}

async fn clipboard(State(app): Shared, Json(body): Json<Clipboard>) -> StatusCode {
    run(&app, paste_command(body.text)).await
}

async fn codec(State(app): Shared) -> Response {
    match app.hub.codec() {
        Some(codec) => Json(json!({ "codec": codec })).into_response(),
        None => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

struct Pictures(mpsc::Receiver<Bytes>);

impl futures_core::Stream for Pictures {
    type Item = Result<Bytes, Infallible>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.0.poll_recv(cx).map(|frame| frame.map(Ok))
    }
}

async fn stream(State(app): Shared) -> Response {
    let body = Body::from_stream(Pictures(app.hub.subscribe()));
    ([(header::CONTENT_TYPE, "application/octet-stream")], body).into_response()
}

async fn screenshot(State(app): Shared) -> Response {
    let (reply, png) = oneshot::channel();
    if app.screenshots.try_send(reply).is_err() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    match png.await {
        Ok(png) => ([(header::CONTENT_TYPE, "image/png")], png).into_response(),
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

fn file(kind: &'static str, content: &'static str) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, kind),
            (header::CONTENT_SECURITY_POLICY, "default-src 'self'"),
        ],
        content,
    )
}

async fn auth(State(app): Shared, request: Request, next: Next) -> Response {
    let login = (request.method() == Method::GET && request.uri().path() == "/")
        .then(|| request.uri().query()?.strip_prefix("t="))
        .flatten();
    if let Some(token) = login {
        if !same(token, &app.token) {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        let cookie = format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict");
        return (
            StatusCode::SEE_OTHER,
            [
                (header::SET_COOKIE, cookie.as_str()),
                (header::LOCATION, "/"),
            ],
        )
            .into_response();
    }
    if !cookie_token(request.headers()).is_some_and(|t| same(t, &app.token)) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let mut response = next.run(request).await;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    response
}

pub fn router(app: Arc<App>) -> Router {
    Router::new()
        .route(
            "/",
            get(|| async {
                file(
                    "text/html; charset=utf-8",
                    include_str!("../../../web/index.html"),
                )
            }),
        )
        .route(
            "/viewer.js",
            get(|| async {
                file(
                    "text/javascript; charset=utf-8",
                    include_str!("../../../web/viewer.js"),
                )
            }),
        )
        .route(
            "/viewer.css",
            get(|| async {
                file(
                    "text/css; charset=utf-8",
                    include_str!("../../../web/viewer.css"),
                )
            }),
        )
        .route("/codec", get(codec))
        .route("/stream.bin", get(stream))
        .route("/touch", post(touch))
        .route("/key", post(key))
        .route("/button", post(button))
        .route("/clipboard", post(clipboard))
        .route("/screenshot", get(screenshot))
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(middleware::from_fn_with_state(app.clone(), auth))
        .with_state(app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_compare_exactly() {
        assert!(same("abc", "abc"));
        assert!(!same("abc", "abd"));
        assert!(!same("abc", "ab"));
        assert!(!same("", "a"));
    }

    #[test]
    fn token_is_read_from_the_cookie_header() {
        let mut headers = HeaderMap::new();
        assert_eq!(cookie_token(&headers), None);
        headers.insert(header::COOKIE, "a=1; xiosrc=no; iosrc=yes".parse().unwrap());
        assert_eq!(cookie_token(&headers), Some("yes"));
    }

    #[test]
    fn input_is_validated() {
        assert!(keys_command(vec![]).is_some());
        assert!(keys_command(vec![0xe3, 0x19]).is_some());
        assert!(keys_command(vec![0]).is_none());
        assert!(keys_command(vec![0xe8]).is_none());
        assert!(keys_command(vec![4; KEYS_LIMIT + 1]).is_none());
        assert!(matches!(
            button_command("volume-up"),
            Some(Command::Button("volume-up"))
        ));
        assert!(button_command("siri").is_none());
        assert!(paste_command("canción".into()).is_some());
        assert!(paste_command(String::new()).is_none());
        assert!(paste_command("a".repeat(TEXT_LIMIT + 1)).is_none());
    }

    #[test]
    fn coordinates_outside_16_bits_are_rejected() {
        let parse = serde_json::from_str::<Touch>;
        assert!(parse(r#"{"type":"tap","x":65535,"y":0}"#).is_ok());
        assert!(parse(r#"{"type":"tap","x":65536,"y":0}"#).is_err());
        assert!(parse(r#"{"type":"tap","x":-1,"y":0}"#).is_err());
        assert!(parse(r#"{"type":"drag","x":1,"y":0}"#).is_err());
    }
}
