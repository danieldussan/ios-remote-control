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
    extract::{DefaultBodyLimit, FromRequest, RawQuery, Request, State},
    http::{HeaderMap, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::json;
use tokio::sync::{mpsc, oneshot};

use super::{
    session::{self, Command, Hub, PasteboardGuard},
    side::Ask,
};

const COOKIE: &str = "iosrc";
const BODY_LIMIT: usize = 16 * 1024;
const TEXT_LIMIT: usize = 4000;
const KEYS_LIMIT: usize = 16;

pub struct App {
    pub token: String,
    /// How the iPhone is reached: `usb`, `network` or `replay`.
    pub link: &'static str,
    pub hub: Hub,
    pub commands: mpsc::Sender<session::Request>,
    pub asks: mpsc::Sender<Ask>,
}

type Shared = State<Arc<App>>;

/// Constant time for equal lengths; the length of the token is not a secret.
pub(crate) fn same(a: &str, b: &str) -> bool {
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
struct Quality {
    light: bool,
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

/// The body of an input route. The Python MCP sends JSON without saying so;
/// a browser always sends `Origin`, and then the JSON type is required, which
/// makes another local page ask first (and be refused).
struct Input<T>(T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequest<S> for Input<T> {
    type Rejection = StatusCode;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        let headers = request.headers();
        let json = headers
            .get(header::CONTENT_TYPE)
            .is_some_and(|v| v.as_bytes().starts_with(b"application/json"));
        if !json && headers.contains_key(header::ORIGIN) {
            return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
        }
        let body = Bytes::from_request(request, state)
            .await
            .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
        serde_json::from_slice(&body)
            .map(Input)
            .map_err(|_| StatusCode::BAD_REQUEST)
    }
}

async fn touch(State(app): Shared, Input(touch): Input<Touch>) -> StatusCode {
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

async fn key(State(app): Shared, Input(body): Input<Keys>) -> StatusCode {
    run(&app, keys_command(body.usages)).await
}

async fn button(State(app): Shared, Input(body): Input<Button>) -> StatusCode {
    run(&app, button_command(&body.name)).await
}

async fn clipboard(State(app): Shared, Input(body): Input<Clipboard>) -> StatusCode {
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

/// `?h264=1`: this page cannot decode HEVC.
async fn stream(State(app): Shared, RawQuery(query): RawQuery) -> Response {
    let h264 = query.as_deref() == Some("h264=1");
    let body = Body::from_stream(Pictures(app.hub.subscribe(h264)));
    ([(header::CONTENT_TYPE, "application/octet-stream")], body).into_response()
}

/// `None` when the iPhone could not answer.
async fn ask<T>(app: &App, request: impl FnOnce(oneshot::Sender<T>) -> Ask) -> Option<T> {
    let (reply, answer) = oneshot::channel();
    app.asks.try_send(request(reply)).ok()?;
    answer.await.ok()
}

fn answered(response: Option<impl IntoResponse>) -> Response {
    match response {
        Some(response) => response.into_response(),
        None => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

async fn screenshot(State(app): Shared) -> Response {
    let png = ask(&app, Ask::Screenshot).await;
    answered(png.map(|png| ([(header::CONTENT_TYPE, "image/png")], png)))
}

async fn copied(State(app): Shared) -> Response {
    copied_unless(&app, &session::PASTEBOARD).await
}

/// Refused if a secret was on the pasteboard at any point while the iPhone was answering.
async fn copied_unless(app: &App, guard: &PasteboardGuard) -> Response {
    let before = guard.stamp();
    let text = ask(app, Ask::Copied).await;
    let text = text.filter(|_| guard.untouched_since(before));
    answered(text.map(|text| Json(json!({ "text": text }))))
}

async fn language(State(app): Shared) -> Response {
    let language = ask(&app, Ask::Language).await;
    answered(language.map(|language| Json(json!({ "language": language }))))
}

async fn info(State(app): Shared) -> Response {
    Json(json!({ "link": app.link })).into_response()
}

/// The JSON body forces a preflight, so another local page cannot trigger it.
async fn quality(State(app): Shared, Input(body): Input<Quality>) -> StatusCode {
    if !app.hub.set_light(body.light) {
        return StatusCode::NO_CONTENT;
    }
    // Only a new connection negotiates the stream again.
    run(&app, Some(Command::Restart)).await
}

async fn restart(State(app): Shared, Json(_): Json<serde_json::Value>) -> StatusCode {
    run(&app, Some(Command::Restart)).await
}

const HTML: &str = "text/html; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";
const JS: &str = "text/javascript; charset=utf-8";

/// The page, built into the binary.
macro_rules! assets {
    ($($path:literal $name:literal $kind:ident),+) => {
        &[$(($path, $kind, include_str!(concat!("../../web/", $name)))),+]
    };
}

const PAGES: &[(&str, &str, &str)] = assets![
    "/" "index.html" HTML,
    "/viewer.css" "viewer.css" CSS,
    "/viewer.js" "viewer.js" JS,
    "/video.js" "video.js" JS,
    "/fit.js" "fit.js" JS,
    "/remote.js" "remote.js" JS,
    "/input.js" "input.js" JS,
    "/keys.js" "keys.js" JS,
    "/typing.js" "typing.js" JS,
    "/tools.js" "tools.js" JS,
    "/ui.js" "ui.js" JS,
    "/i18n.js" "i18n.js" JS,
    "/layout.css" "layout.css" CSS
];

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
    PAGES
        .iter()
        .fold(Router::new(), |router, &(path, kind, content)| {
            router.route(path, get(move || async move { file(kind, content) }))
        })
        .route("/codec", get(codec))
        .route("/stream.bin", get(stream))
        .route("/touch", post(touch))
        .route("/key", post(key))
        .route("/button", post(button))
        .route("/clipboard", post(clipboard).get(copied))
        .route("/restart", post(restart))
        .route("/quality", post(quality))
        .route("/screenshot", get(screenshot))
        .route("/language", get(language))
        .route("/info", get(info))
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(middleware::from_fn_with_state(app.clone(), auth))
        .with_state(app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_the_page_asks_for_is_served() {
        let mut asked = Vec::new();
        for &(path, _, content) in PAGES {
            let marks: &[&str] = match path {
                "/" => &["src=\"", "href=\""],
                _ if path.ends_with(".js") => &["from \"./", "import \"./"],
                _ => &[],
            };
            for mark in marks {
                let names = content.split(mark).skip(1);
                asked.extend(names.filter_map(|rest| rest.split('"').next()));
            }
        }
        assert!(!asked.is_empty());
        for name in asked {
            let path = format!("/{name}");
            assert!(
                PAGES.iter().any(|page| page.0 == path),
                "not served: {name}"
            );
        }
    }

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

    fn app(asks: mpsc::Sender<Ask>) -> Shared {
        State(Arc::new(App {
            token: String::new(),
            link: "usb",
            hub: Hub::new(),
            commands: mpsc::channel(1).0,
            asks,
        }))
    }

    async fn text_of(response: Response) -> (StatusCode, String) {
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), BODY_LIMIT)
            .await
            .unwrap_or_default();
        (status, String::from_utf8_lossy(&body).into_owned())
    }

    #[tokio::test]
    async fn the_iphone_clipboard_and_language_are_answered_as_json() {
        let (asks, mut queue) = mpsc::channel(2);
        tokio::spawn(async move {
            while let Some(ask) = queue.recv().await {
                match ask {
                    Ask::Copied(reply) => drop(reply.send(None)),
                    Ask::Language(reply) => drop(reply.send("es-CO".into())),
                    Ask::Screenshot(_) => {}
                }
            }
        });
        let (status, body) = text_of(copied(app(asks.clone())).await).await;
        assert_eq!(
            (status, body.as_str()),
            (StatusCode::OK, r#"{"text":null}"#)
        );
        let (_, body) = text_of(language(app(asks.clone())).await).await;
        assert_eq!(body, r#"{"language":"es-CO"}"#);
        // A dropped reply is a failure, not an empty answer.
        let (status, _) = text_of(screenshot(app(asks)).await).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn the_clipboard_is_refused_while_a_secret_may_be_on_it() {
        static GUARD: PasteboardGuard = PasteboardGuard::new();
        let (asks, mut queue) = mpsc::channel(1);
        tokio::spawn(async move {
            let mut asked = 0;
            while let Some(Ask::Copied(reply)) = queue.recv().await {
                // A whole secret comes and goes between the second question and its answer.
                asked += 1;
                if asked == 2 {
                    GUARD.enter();
                    GUARD.leave();
                }
                drop(reply.send(Some("clave".into())));
            }
        });
        let status = async || {
            text_of(copied_unless(&app(asks.clone()).0, &GUARD).await)
                .await
                .0
        };
        assert_eq!(status().await, StatusCode::OK);
        assert_eq!(status().await, StatusCode::SERVICE_UNAVAILABLE);
        GUARD.enter();
        assert_eq!(status().await, StatusCode::SERVICE_UNAVAILABLE);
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
