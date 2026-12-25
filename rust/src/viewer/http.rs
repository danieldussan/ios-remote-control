//! The loopback HTTP contract. Every route needs the token.

use std::{
    convert::Infallible,
    pin::Pin,
    sync::{Arc, PoisonError},
    task::{Context, Poll},
};

use axum::{
    Extension, Json, Router,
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

use crate::{
    activity::{Actor, Kind},
    turn::{Press, now_ms},
};

use super::{
    Apps,
    level::Level,
    session::{self, Command, Hub, PasteboardGuard},
    side::Ask,
};
use crate::stats::Reason;

const COOKIE: &str = "iosrc";
pub(crate) const ACTOR: &str = "x-ares-actor";
const BODY_LIMIT: usize = 16 * 1024;
const TEXT_LIMIT: usize = 4000;
const KEYS_LIMIT: usize = 16;

pub struct App {
    pub id: String,
    pub token: String,
    /// How the iPhone is reached: `usb`, `network` or `replay`.
    pub link: &'static str,
    pub hub: Hub,
    pub commands: mpsc::Sender<session::Request>,
    pub asks: mpsc::Sender<Ask>,
}

type Shared = Extension<Arc<App>>;

/// Constant time for equal lengths; the length of the token is not a secret.
pub(crate) fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0, |diff, (x, y)| diff | (x ^ y))
            == 0
}

/// Every one of them: a 1.x cookie of `Path=/` may come along.
fn cookie_tokens(headers: &HeaderMap) -> impl Iterator<Item = &str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().strip_prefix(COOKIE)?.strip_prefix('='))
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
    level: Choice,
}

/// A level, or `auto`: the agent chooses.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Choice {
    Auto,
    #[serde(untagged)]
    Fixed(Level),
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
        let refused = !json && headers.contains_key(header::ORIGIN);
        // Read even when refused: answering over an unread body makes Windows abort the
        // connection before the caller gets the status.
        let body = Bytes::from_request(request, state)
            .await
            .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
        if refused {
            return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
        }
        serde_json::from_slice(&body)
            .map(Input)
            .map_err(|_| StatusCode::BAD_REQUEST)
    }
}

/// Input for the iPhone. The MCP says it is the AI and already holds the lock;
/// anyone else is a person, refused while an AI has it. Letting go is never
/// refused: nothing may stay pressed.
async fn input(app: &App, headers: &HeaderMap, command: Option<Command>) -> Response {
    let ai = headers.get(ACTOR).is_some_and(|actor| actor == "ai");
    if let Some(command) = &command
        && !ai
    {
        let release = match command {
            Command::Touch { contact, .. } => !contact,
            Command::Keys(usages) => usages.is_empty(),
            _ => false,
        };
        let press = match command {
            Command::Touch { contact, .. } => Some(Press::Contact(*contact)),
            Command::Tap { .. } => Some(Press::Contact(false)),
            Command::Keys(usages) => Some(Press::Keys(!usages.is_empty())),
            _ => None,
        };
        if !app.hub.person().act(press) && !release {
            let body = Json(json!({ "code": "ai_busy" }));
            return (StatusCode::LOCKED, body).into_response();
        }
    }
    let by = if ai { Actor::Ai } else { Actor::Person };
    // Told before `run` takes the command; letting go is not something done.
    let done = match &command {
        Some(Command::Paste(_)) => Some(Kind::Text { by }),
        Some(Command::Button("lock")) => Some(Kind::Locked { by }),
        Some(Command::Touch { contact: false, .. }) => None,
        Some(Command::Keys(usages)) if usages.is_empty() => None,
        Some(_) => Some(Kind::Used { by }),
        None => None,
    };
    let status = run(app, command).await;
    if status == StatusCode::NO_CONTENT
        && let Some(kind) = done
    {
        app.hub.activity().add(kind, now_ms());
    }
    status.into_response()
}

async fn take(Extension(app): Shared, Input(_): Input<serde_json::Value>) -> StatusCode {
    if app.hub.person().take().await {
        let by = Actor::Person;
        app.hub.activity().add(Kind::TookControl { by }, now_ms());
        StatusCode::NO_CONTENT
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}

async fn touch(Extension(app): Shared, headers: HeaderMap, Input(touch): Input<Touch>) -> Response {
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
    input(&app, &headers, Some(command)).await
}

async fn key(Extension(app): Shared, headers: HeaderMap, Input(body): Input<Keys>) -> Response {
    input(&app, &headers, keys_command(body.usages)).await
}

async fn button(
    Extension(app): Shared,
    headers: HeaderMap,
    Input(body): Input<Button>,
) -> Response {
    input(&app, &headers, button_command(&body.name)).await
}

async fn clipboard(
    Extension(app): Shared,
    headers: HeaderMap,
    Input(body): Input<Clipboard>,
) -> Response {
    input(&app, &headers, paste_command(body.text)).await
}

async fn codec(Extension(app): Shared) -> Response {
    match app.hub.codec() {
        Some(codec) => Json(json!({ "codec": codec })).into_response(),
        None => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

struct Pictures(mpsc::Receiver<Bytes>, Hub);

impl Drop for Pictures {
    fn drop(&mut self) {
        self.0.close();
        // The last page is gone: whatever it was pressing will not be released by it.
        if !self.1.watched() {
            self.1.person().disconnected();
        }
    }
}

impl futures_core::Stream for Pictures {
    type Item = Result<Bytes, Infallible>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.0.poll_recv(cx).map(|frame| frame.map(Ok))
    }
}

/// `?h264=1`: this page cannot decode HEVC.
async fn stream(Extension(app): Shared, RawQuery(query): RawQuery) -> Response {
    let h264 = query.as_deref() == Some("h264=1");
    let body = Body::from_stream(Pictures(app.hub.subscribe(h264), app.hub.clone()));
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

/// 504 when the iPhone stopped sending, 503 for every other way of having no picture.
fn pictured(picture: Option<Result<Vec<u8>, Reason>>) -> Response {
    match picture {
        Some(Ok(image)) => {
            // PNG when the iPhone refuses JPEG.
            let kind = match image::guess_format(&image) {
                Ok(image::ImageFormat::Png) => "image/png",
                _ => "image/jpeg",
            };
            ([(header::CONTENT_TYPE, kind)], image).into_response()
        }
        Some(Err(Reason::Stalled)) => StatusCode::GATEWAY_TIMEOUT.into_response(),
        _ => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

async fn screenshot(Extension(app): Shared) -> Response {
    pictured(ask(&app, Ask::Screenshot).await)
}

/// The screen now, small: what control without video shows. `?full=1`: as the iPhone
/// encodes it.
async fn still(Extension(app): Shared, RawQuery(query): RawQuery) -> Response {
    let full = query.is_some_and(|query| query.split('&').any(|pair| pair == "full=1"));
    let wanted = if full { Ask::Full } else { Ask::Still };
    pictured(ask(&app, wanted).await)
}

async fn copied(Extension(app): Shared) -> Response {
    copied_unless(&app, app.hub.pasteboard()).await
}

/// Refused if a secret was on the pasteboard at any point while the iPhone was answering.
async fn copied_unless(app: &App, guard: &PasteboardGuard) -> Response {
    let before = guard.stamp();
    let text = ask(app, Ask::Copied).await;
    let text = text.filter(|_| guard.untouched_since(before));
    answered(text.map(|text| Json(json!({ "text": text }))))
}

async fn language(Extension(app): Shared) -> Response {
    let language = ask(&app, Ask::Language).await;
    answered(language.map(|language| Json(json!({ "language": language }))))
}

async fn info(Extension(app): Shared) -> Response {
    let busy = app.hub.person().busy();
    let mut info = json!(app.hub.reported());
    info["link"] = app.link.into();
    info["busy"] = json!(busy);
    info["level"] = json!(app.hub.level());
    info["auto"] = app.hub.kept().auto().into();
    if let Some((width, height)) = app.hub.stats().screen_size() {
        info["screen"] = json!([width, height]);
    }
    Json(info).into_response()
}

async fn activity(Extension(app): Shared) -> Response {
    Json(json!({ "entries": app.hub.activity().list() })).into_response()
}

/// The JSON body forces a preflight, so another local page cannot trigger it.
async fn quality(Extension(app): Shared, Input(body): Input<Quality>) -> StatusCode {
    match body.level {
        Choice::Auto => app.hub.set_auto(),
        Choice::Fixed(level) => app.hub.set_level(level),
    }
    StatusCode::NO_CONTENT
}

async fn restart(Extension(app): Shared, Json(_): Json<serde_json::Value>) -> StatusCode {
    run(&app, Some(Command::Restart)).await
}

const HTML: &str = "text/html; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";
const JS: &str = "text/javascript; charset=utf-8";

/// The page, built into the binary.
macro_rules! assets {
    ($($path:literal $name:literal $kind:ident),+) => {
        &[$(($path, $kind, include_bytes!(concat!("../../", $name)).as_slice())),+]
    };
}

const WOFF2: &str = "font/woff2";

const PAGES: &[(&str, &str, &[u8])] = assets![
    "/" "web/index.html" HTML,
    "/viewer.css" "web/viewer.css" CSS,
    "/viewer.js" "web/viewer.js" JS,
    "/video.js" "web/video.js" JS,
    "/fit.js" "web/fit.js" JS,
    "/remote.js" "web/remote.js" JS,
    "/input.js" "web/input.js" JS,
    "/keys.js" "web/keys.js" JS,
    "/typing.js" "web/typing.js" JS,
    "/tools.js" "web/tools.js" JS,
    "/ui.js" "web/ui.js" JS,
    "/i18n.js" "web/i18n.js" JS,
    "/layout.css" "web/layout.css" CSS,
    "/tabs.js" "web/tabs.js" JS,
    "/states.js" "web/states.js" JS,
    "/activity.js" "web/activity.js" JS,
    "/tokens.css" "../panel/src/lib/tokens.css" CSS,
    "/fonts/schibsted-grotesk-latin-wght-normal.woff2" "../panel/static/fonts/schibsted-grotesk-latin-wght-normal.woff2" WOFF2,
    "/fonts/schibsted-grotesk-latin-ext-wght-normal.woff2" "../panel/static/fonts/schibsted-grotesk-latin-ext-wght-normal.woff2" WOFF2,
    "/fonts/ibm-plex-mono-latin-400-normal.woff2" "../panel/static/fonts/ibm-plex-mono-latin-400-normal.woff2" WOFF2,
    "/fonts/ibm-plex-mono-latin-500-normal.woff2" "../panel/static/fonts/ibm-plex-mono-latin-500-normal.woff2" WOFF2,
    "/fonts/ibm-plex-mono-latin-ext-400-normal.woff2" "../panel/static/fonts/ibm-plex-mono-latin-ext-400-normal.woff2" WOFF2,
    "/fonts/ibm-plex-mono-latin-ext-500-normal.woff2" "../panel/static/fonts/ibm-plex-mono-latin-ext-500-normal.woff2" WOFF2
];

fn file(kind: &'static str, content: &'static [u8]) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, kind),
            (header::CONTENT_SECURITY_POLICY, "default-src 'self'"),
        ],
        content,
    )
}

/// Which iPhone a request is for: by path, or at the root by its token.
fn find(apps: &Apps, id: Option<&str>, token: &str) -> Option<Arc<App>> {
    let apps = apps.read().unwrap_or_else(PoisonError::into_inner);
    let matches = |app: &&Arc<App>| same(token, &app.token);
    match id {
        Some(id) => apps.get(id).filter(matches).cloned(),
        None => apps.values().find(matches).cloned(),
    }
}

async fn auth(State(apps): State<Apps>, mut request: Request, next: Next) -> Response {
    let path = request.uri().path();
    let (id, page) = match path.strip_prefix("/d/") {
        Some(rest) => {
            let (id, page) = rest.split_once('/').unwrap_or((rest, ""));
            (Some(id), page)
        }
        None => (None, path.trim_start_matches('/')),
    };
    let login = (request.method() == Method::GET && page.is_empty())
        .then(|| request.uri().query()?.strip_prefix("t="))
        .flatten();
    if let Some(token) = login {
        let Some(app) = find(&apps, id, token) else {
            return StatusCode::UNAUTHORIZED.into_response();
        };
        let home = format!("/d/{}/", app.id);
        let cookie = format!("{COOKIE}={token}; Path={home}; HttpOnly; SameSite=Strict");
        return (
            StatusCode::SEE_OTHER,
            [(header::SET_COOKIE, cookie), (header::LOCATION, home)],
        )
            .into_response();
    }
    let app = cookie_tokens(request.headers()).find_map(|token| find(&apps, id, token));
    let Some(app) = app else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    request.extensions_mut().insert(app);
    let mut response = next.run(request).await;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    response
}

/// Every route under `/d/{id}/` and, as in 1.x, at the root.
pub(crate) fn router(apps: Apps) -> Router {
    ["", "/d/{id}"]
        .into_iter()
        .fold(Router::new(), |router, prefix| {
            let at = |path: &str| format!("{prefix}{path}");
            PAGES
                .iter()
                .fold(router, |router, &(path, kind, content)| {
                    router.route(&at(path), get(move || async move { file(kind, content) }))
                })
                .route(&at("/codec"), get(codec))
                .route(&at("/stream.bin"), get(stream))
                .route(&at("/touch"), post(touch))
                .route(&at("/key"), post(key))
                .route(&at("/button"), post(button))
                .route(&at("/clipboard"), post(clipboard).get(copied))
                .route(&at("/restart"), post(restart))
                .route(&at("/quality"), post(quality))
                .route(&at("/screenshot"), get(screenshot))
                .route(&at("/still"), get(still))
                .route(&at("/language"), get(language))
                .route(&at("/info"), get(info))
                .route(&at("/activity"), get(activity))
                .route(&at("/take"), post(take))
        })
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(middleware::from_fn_with_state(apps, auth))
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
                _ if path.ends_with(".css") => &["url(\""],
                _ => continue,
            };
            let content = std::str::from_utf8(content).unwrap();
            for mark in marks {
                let names = content.split(mark).skip(1);
                asked.extend(names.filter_map(|rest| rest.split('"').next()));
            }
        }
        assert!(!asked.is_empty());
        for name in asked {
            let path = format!("/{}", name.trim_start_matches("./").trim_start_matches('/'));
            assert!(
                PAGES.iter().any(|page| page.0 == path),
                "not served: {name}"
            );
        }
    }

    #[test]
    fn the_shared_tokens_and_fonts_are_served() {
        let fonts = [
            "schibsted-grotesk-latin-wght-normal",
            "schibsted-grotesk-latin-ext-wght-normal",
            "ibm-plex-mono-latin-400-normal",
            "ibm-plex-mono-latin-500-normal",
            "ibm-plex-mono-latin-ext-400-normal",
            "ibm-plex-mono-latin-ext-500-normal",
        ]
        .map(|name| format!("/fonts/{name}.woff2"));
        let shared = ["/tokens.css", "/tabs.js", "/states.js", "/activity.js"];
        for path in shared.into_iter().chain(fonts.iter().map(String::as_str)) {
            assert!(
                PAGES.iter().any(|page| page.0 == path),
                "not served: {path}"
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
        assert_eq!(cookie_tokens(&headers).next(), None);
        let cookies = "a=1; xiosrc=no; iosrc=yes; iosrc=too";
        headers.insert(header::COOKIE, cookies.parse().unwrap());
        assert_eq!(cookie_tokens(&headers).collect::<Vec<_>>(), ["yes", "too"]);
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
        Extension(Arc::new(App {
            id: String::new(),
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
    async fn the_level_is_set_without_reconnecting_and_said_in_info() {
        let app = app(mpsc::channel(1).0);
        let post = async |body: &str| {
            let request = Request::post("/")
                .header(header::CONTENT_TYPE, "application/json")
                .body(axum::body::Body::from(body.to_owned()))
                .unwrap();
            let body: Result<Input<Quality>, _> = Input::from_request(request, &()).await;
            match body {
                Ok(body) => quality(app.clone(), body).await,
                Err(refused) => refused,
            }
        };
        let (_, body) = text_of(info(app.clone()).await).await;
        assert!(body.contains(r#""auto":true"#), "{body}");
        for level in ["light", "auto", "normal", "light"] {
            let body = format!(r#"{{"level":"{level}"}}"#);
            assert_eq!(post(&body).await, StatusCode::NO_CONTENT, "{level}");
        }
        for bad in [
            r#"{"level":"ultra"}"#,
            r#"{"level":"fast"}"#,
            r#"{"level":"Light"}"#,
            r#"{"light":true}"#,
            "{}",
        ] {
            assert_eq!(post(bad).await, StatusCode::BAD_REQUEST, "{bad}");
        }
        let (_, body) = text_of(info(app.clone()).await).await;
        assert!(body.contains(r#""level":"light""#), "{body}");
        assert!(body.contains(r#""auto":false"#), "{body}");
    }

    #[tokio::test]
    async fn the_iphone_clipboard_and_language_are_answered_as_json() {
        let (asks, mut queue) = mpsc::channel(2);
        tokio::spawn(async move {
            while let Some(ask) = queue.recv().await {
                match ask {
                    Ask::Copied(reply) => drop(reply.send(None)),
                    Ask::Language(reply) => drop(reply.send("es-CO".into())),
                    _ => {}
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

    #[tokio::test]
    async fn a_still_picture_says_its_format_and_why_there_is_none() {
        let (asks, mut queue) = mpsc::channel(1);
        tokio::spawn(async move {
            let answers = [
                Some(Ok(b"\xff\xd8\xff\xe0".to_vec())),
                Some(Ok(b"\x89PNG\r\n\x1a\n".to_vec())),
                Some(Err(Reason::Stalled)),
                Some(Err(Reason::Link)),
                None,
            ];
            for answer in answers {
                let Some(Ask::Still(reply)) = queue.recv().await else {
                    panic!("no still was asked");
                };
                if let Some(answer) = answer {
                    let _ = reply.send(answer);
                }
            }
        });
        let ask = async || {
            let response = still(app(asks.clone()), RawQuery(None)).await;
            let kind = response.headers().get(header::CONTENT_TYPE);
            let kind = kind.and_then(|kind| kind.to_str().ok()).map(str::to_owned);
            (response.status().as_u16(), kind.unwrap_or_default())
        };
        assert_eq!(ask().await, (200, "image/jpeg".into()));
        assert_eq!(ask().await, (200, "image/png".into()));
        assert_eq!(ask().await.0, 504);
        assert_eq!(ask().await.0, 503);
        assert_eq!(ask().await.0, 503);
    }

    #[tokio::test]
    async fn info_gives_the_screen_once_a_capture_was_read() {
        let app = app(mpsc::channel(1).0);
        let (_, body) = text_of(info(app.clone()).await).await;
        assert!(!body.contains("screen"), "{body}");
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(3, 7)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        app.0.hub.stats().screen(png.get_ref());
        let (_, body) = text_of(info(app).await).await;
        assert!(body.contains(r#""screen":[3,7]"#), "{body}");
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
