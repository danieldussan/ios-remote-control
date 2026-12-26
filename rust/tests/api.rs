//! The account gate of the panel API. Gated routes are only called while closed,
//! or when all they do is write a temporary file: nothing here reaches an iPhone.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    time::Duration,
};

use ios_viewer::{
    account::{Account, Settings, State, Status},
    activity::Link,
    agent::{
        self,
        api::{self, Api},
        approvals::Approvals,
        state::{DeviceState, Shared, Snapshot, Vitals},
        thumbs::Thumbs,
    },
    phone::Phone,
    registry::Registry,
    secret::Secret,
    turn,
    vault::{KeyStore, Unusable, Vault},
    viewer::{
        Front,
        key_picture::KeyPicture,
        session::{Command, Request},
        side::Ask,
    },
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::mpsc,
    task::JoinHandle,
    time::{sleep, timeout},
};

const KEY: &str = "the-access-key";

/// Never the key store of whoever runs the tests.
#[derive(Clone, Default)]
struct Memory {
    values: Arc<Mutex<HashMap<String, String>>>,
    broken: Arc<AtomicBool>,
}

impl Memory {
    fn usable(&self) -> Result<(), Unusable> {
        if self.broken.load(Relaxed) {
            return Err(Unusable);
        }
        Ok(())
    }
}

impl KeyStore for Memory {
    fn set(&self, name: &str, value: &Secret) -> Result<(), Unusable> {
        self.usable()?;
        let value = value.expose().to_string();
        self.values.lock().unwrap().insert(name.into(), value);
        Ok(())
    }
    fn get(&self, name: &str) -> Result<Option<Secret>, Unusable> {
        self.usable()?;
        let value = self.values.lock().unwrap().get(name).cloned();
        Ok(value.map(Secret::new))
    }
    fn delete(&self, name: &str) -> Result<(), Unusable> {
        self.usable()?;
        self.values.lock().unwrap().remove(name);
        Ok(())
    }
}

struct App {
    base: String,
    shared: Arc<Shared>,
    device: Arc<DeviceState>,
    dir: PathBuf,
    store: Memory,
    approvals: Arc<Approvals>,
    registry: Arc<Registry>,
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

async fn app() -> App {
    owned_app(true).await
}

async fn owned_app(owner: bool) -> App {
    let dir = std::env::temp_dir().join(format!("iosrc-api-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    // Ports nothing else uses, so that `remote/disable` finds nothing of ours.
    let config_path = dir.join("agent.json");
    let config = r#"{"viewer_port":1,"devices":[{"id":"a1b2c3d4","udid":"0000-A","host":"private-host.invalid"}]}"#;
    std::fs::write(&config_path, config).unwrap();
    let account = Account::new(Settings {
        issuer: "http://127.0.0.1:9".into(),
        service: "http://127.0.0.1:9/v1".into(),
        keys: Vec::new(),
        path: dir.join("account.json"),
    });
    let shared = Arc::new(Shared::locked_in(turn::dir(&config_path)));
    let registry = Arc::new(Registry::open(config_path).unwrap());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let store = Memory::default();
    let names = dir.join("secret-names.json");
    let approvals = Arc::new(Approvals::new(shared.clone(), owner));
    let device = shared.add("a1b2c3d4", None);
    let router = api::router(Arc::new(Api {
        thumbs: Arc::new(Thumbs::default()),
        vault: Arc::new(Vault::new(Box::new(store.clone()), names)),
        approvals: approvals.clone(),
        shared: shared.clone(),
        account,
        open_browser: |_| {},
        registry: registry.clone(),
        key: KEY.into(),
        port,
        replay: true,
    }));
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    App {
        base: format!("http://127.0.0.1:{port}"),
        device,
        shared,
        dir,
        store,
        approvals,
        registry,
    }
}

impl App {
    async fn call(
        &self,
        method: &'static str,
        path: &str,
        headers: &[(&'static str, &'static str)],
        key: bool,
    ) -> (u16, Value) {
        let body = match path {
            "/api/auth/login" => json!({ "key": KEY }),
            "/api/devices/a1b2c3d4/connection" => json!({"mode": "usb"}),
            "/api/devices/a1b2c3d4" => json!({"name": "Ana"}),
            "/api/devices" => json!({"udid": "0000-Z"}),
            _ => json!({}),
        }
        .to_string();
        let (status, text) = self.send(method, path, headers, key, body).await;
        (status, serde_json::from_str(&text).unwrap_or_default())
    }

    /// The answer as it came.
    async fn send(
        &self,
        method: &'static str,
        path: &str,
        headers: &[(&'static str, &'static str)],
        key: bool,
        body: String,
    ) -> (u16, String) {
        let url = format!("{}{path}", self.base);
        let headers = headers.to_vec();
        tokio::task::spawn_blocking(move || {
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .proxy(None)
                .http_status_as_error(false)
                .build()
                .into();
            let mut request = ureq::http::Request::builder().method(method).uri(url);
            if key {
                request = request.header("Cookie", format!("iosrc_auth={KEY}"));
            }
            for (name, value) in headers {
                request = request.header(name, value);
            }
            let request = request
                .header("Content-Type", "application/json")
                .body(body)
                .unwrap();
            let mut reply = agent.run(request).unwrap();
            let status = reply.status().as_u16();
            let text = match status {
                101 => String::new(),
                _ => String::from_utf8_lossy(&reply.body_mut().read_to_vec().unwrap()).into_owned(),
            };
            (status, text)
        })
        .await
        .unwrap()
    }

    fn set(&self, state: State) {
        self.shared.set_account(Status {
            state,
            contact_url: None,
        });
    }
}

const GATED: [(&str, &str); 17] = [
    ("POST", "/api/secret/type"),
    ("POST", "/api/devices/a1b2c3d4/activate"),
    ("POST", "/api/devices/a1b2c3d4/restart"),
    ("POST", "/api/devices/a1b2c3d4/pair"),
    ("POST", "/api/remote/enable"),
    ("PUT", "/api/devices/a1b2c3d4/connection"),
    ("PATCH", "/api/devices/a1b2c3d4"),
    ("POST", "/api/devices"),
    ("DELETE", "/api/devices/a1b2c3d4"),
    ("GET", "/api/devices/a1b2c3d4/thumb"),
    ("GET", "/api/devices/a1b2c3d4/screenshot"),
    ("POST", "/api/devices/a1b2c3d4/lock"),
    ("GET", "/api/devices/a1b2c3d4/activity"),
    ("POST", "/api/devices/a1b2c3d4/activity"),
    ("POST", "/api/devices/a1b2c3d4/unlock"),
    ("PUT", "/api/devices/a1b2c3d4/unlock"),
    ("GET", "/api/devices/a1b2c3d4/stats?minutes=5"),
];

#[tokio::test]
async fn control_routes_are_closed_without_an_active_account() {
    let app = app().await;
    for state in [
        State::Checking,
        State::SignedOut,
        State::SigningIn,
        State::Inactive,
        State::Suspended,
        State::Offline,
    ] {
        app.set(state);
        for (method, path) in GATED {
            let (status, body) = app.call(method, path, &[], true).await;
            assert_eq!(status, 403, "{method} {path} {state:?}");
            assert_eq!(body["code"], "account_required", "{method} {path}");
        }
    }
    // Without the access key the answer is about the key.
    assert_eq!(app.call(GATED[1].0, GATED[1].1, &[], false).await.0, 401);
    assert_eq!(app.call(GATED[16].0, GATED[16].1, &[], false).await.0, 401);

    app.set(State::Active { grace_until: None });
    for (method, path) in [GATED[1], GATED[2], GATED[5], GATED[6]] {
        assert_eq!(app.call(method, path, &[], true).await.0, 200, "{path}");
    }
}

#[tokio::test]
async fn reading_signing_in_and_disabling_stay_open() {
    let app = app().await;
    app.set(State::SignedOut);
    for (method, path) in [
        ("POST", "/api/auth/login"),
        ("GET", "/api/auth/check"),
        ("GET", "/api/status"),
        ("GET", "/api/logs"),
        ("GET", "/api/devices"),
        ("GET", "/api/account"),
        ("GET", "/api/remote"),
        ("POST", "/api/remote/disable"),
        ("GET", "/api/tailscale/peers"),
    ] {
        let (status, body) = app.call(method, path, &[], true).await;
        assert_ne!(body["code"], "account_required", "{path}");
        assert!(status != 401 && status != 403, "{path}: {status}");
    }
    let (_, snapshot) = app.call("GET", "/api/status", &[], true).await;
    assert_eq!(snapshot["account"]["state"], "signed_out");
}

#[tokio::test]
async fn account_actions_are_refused_through_remote_access() {
    let app = app().await;
    for headers in [
        [("x-forwarded-proto", "https")],
        [("x-forwarded-for", "100.0.0.2")],
        [("Host", "pc.tail.ts.net:8444")],
    ] {
        for path in [
            "/api/account/login",
            "/api/account/logout",
            "/api/account/check",
        ] {
            let (status, body) = app.call("POST", path, &headers, true).await;
            assert_eq!(status, 403, "{path} {headers:?}");
            assert_eq!(body["code"], "local_only");
        }
        for (method, path) in [
            ("PUT", "/api/secrets/PIN"),
            ("DELETE", "/api/secrets/PIN"),
            ("POST", "/api/secret/type"),
        ] {
            let (status, body) = app.call(method, path, &headers, true).await;
            assert_eq!(status, 403, "{method} {path} {headers:?}");
            assert_eq!(body["code"], "local_only", "{method} {path}");
        }
        let (status, body) = app.call("GET", "/api/account", &headers, true).await;
        assert_eq!((status, &body["local"]), (200, &json!(false)));
    }
    for path in ["/api/account/logout", "/api/account/check"] {
        let (status, body) = app.call("POST", path, &[], true).await;
        assert_eq!(status, 200);
        assert_eq!(body, json!({"state": "signed_out", "local": true}));
    }
    for host in ["localhost:5173", "[::1]:8765"] {
        let (_, body) = app
            .call("GET", "/api/account", &[("Host", host)], true)
            .await;
        assert_eq!(body["local"], true, "{host}");
    }
}

#[tokio::test]
async fn another_origin_cannot_act_or_watch() {
    let app = app().await;
    app.set(State::Active { grace_until: None });
    let upgrade = [
        ("Connection", "upgrade"),
        ("Upgrade", "websocket"),
        ("Sec-WebSocket-Version", "13"),
        ("Sec-WebSocket-Key", "dGhlIHNhbXBsZSBub25jZQ=="),
    ];
    // Another local port is the same site, so the browser sends the cookie.
    for origin in ["http://127.0.0.1:3000", "http://localhost", "null"] {
        let origin = [("Origin", origin)];
        for (method, path) in [
            ("POST", "/api/account/logout"),
            ("POST", "/api/account/login"),
            ("POST", "/api/auth/login"),
            ("POST", "/api/devices/a1b2c3d4/activate"),
            ("PUT", "/api/devices/a1b2c3d4/connection"),
            ("PATCH", "/api/devices/a1b2c3d4"),
            ("DELETE", "/api/devices/a1b2c3d4"),
            ("POST", "/api/devices"),
            ("POST", "/api/devices/a1b2c3d4/lock"),
            ("PUT", "/api/secrets/PIN"),
            ("DELETE", "/api/secrets/PIN"),
            ("POST", "/api/secret/type"),
        ] {
            let (status, body) = app.call(method, path, &origin, true).await;
            assert_eq!(status, 403, "{method} {path} {origin:?}");
            assert_eq!(body["detail"], "origin");
        }
        let headers = [&upgrade[..], &origin].concat();
        assert_eq!(app.call("GET", "/ws", &headers, true).await.0, 403);
    }

    // The panel itself, here and through remote access; MCP sends no `Origin`.
    let own: &'static str = app.base.clone().leak();
    for headers in [
        &[("Origin", own)][..],
        &[
            ("Origin", "https://pc.tail.ts.net:8444"),
            ("Host", "pc.tail.ts.net:8444"),
        ],
        &[],
    ] {
        let path = "/api/devices/a1b2c3d4/activate";
        let (status, _) = app.call("POST", path, headers, true).await;
        assert_eq!(status, 200, "{headers:?}");
        let headers = [&upgrade[..], headers].concat();
        assert_eq!(app.call("GET", "/ws", &headers, true).await.0, 101);
    }
}

#[tokio::test]
async fn the_version_needs_no_key() {
    let app = app().await;
    let (status, body) = app.call("GET", "/api/version", &[], false).await;
    assert_eq!(status, 200);
    assert_eq!(
        body,
        json!({"name": "ares-connect", "version": env!("CARGO_PKG_VERSION")})
    );
}

fn active(app: &App) {
    app.set(State::Active { grace_until: None });
}

/// A viewer that records what it is told to type, or fails.
fn typist(app: &App, works: bool) -> Arc<Mutex<Vec<String>>> {
    let (sender, mut commands) = mpsc::channel::<Request>(4);
    app.device.set_typist(Some(sender));
    let typed = Arc::new(Mutex::new(Vec::new()));
    let seen = typed.clone();
    tokio::spawn(async move {
        while let Some(Request { command, done }) = commands.recv().await {
            let Command::Secret(secret) = command else {
                panic!("only secrets are typed here");
            };
            seen.lock().unwrap().push(secret.expose().to_string());
            if works {
                let _ = done.send(());
            }
        }
    });
    typed
}

async fn save(app: &App, name: &str, value: &str) -> (u16, Value) {
    let path = format!("/api/secrets/{name}");
    let body = json!({ "value": value }).to_string();
    let (status, text) = app.send("PUT", &path, &[], true, body).await;
    (status, serde_json::from_str(&text).unwrap_or_default())
}

fn typing(app: &App, name: &str) -> JoinHandle<(u16, String)> {
    post_typing(app, json!({ "name": name }))
}

fn type_on(app: &App, name: &str, device: &str) -> JoinHandle<(u16, String)> {
    post_typing(app, json!({ "name": name, "device": device }))
}

fn post_typing(app: &App, body: Value) -> JoinHandle<(u16, String)> {
    post_typing_with(app, body, None)
}

fn post_typing_with(
    app: &App,
    body: Value,
    actor: Option<&'static str>,
) -> JoinHandle<(u16, String)> {
    let url = format!("{}/api/secret/type", app.base);
    let body = body.to_string();
    tokio::task::spawn_blocking(move || {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .proxy(None)
            .http_status_as_error(false)
            .build()
            .into();
        let mut request = agent
            .post(url)
            .header("Cookie", format!("iosrc_auth={KEY}"));
        if let Some(actor) = actor {
            request = request.header("x-ares-actor", actor);
        }
        let mut reply = request.send(body).unwrap();
        let text = reply.body_mut().read_to_string().unwrap();
        (reply.status().as_u16(), text)
    })
}

fn code(answer: &(u16, String)) -> (u16, String) {
    let body: Value = serde_json::from_str(&answer.1).unwrap();
    (answer.0, body["code"].as_str().unwrap_or("ok").to_string())
}

async fn type_now(app: &App, name: &str) -> (u16, String) {
    code(&typing(app, name).await.unwrap())
}

fn said(status: u16, code: &str) -> (u16, String) {
    (status, code.to_string())
}

async fn until_pending(app: &App, waiting: bool) -> Option<String> {
    for _ in 0..500 {
        let pending = app.shared.snapshot().secrets.unwrap().pending;
        if pending.is_some() == waiting {
            return pending.map(|p| p.id);
        }
        sleep(Duration::from_millis(10)).await;
    }
    panic!("pending never became {waiting}");
}

#[tokio::test]
async fn secrets_are_saved_listed_and_removed() {
    let app = app().await;
    assert_eq!(save(&app, "PIN", "1234").await, (200, json!({"ok": true})));
    assert_eq!(save(&app, "A_KEY", &"x".repeat(1024)).await.0, 200);
    let (_, list) = app.call("GET", "/api/secrets", &[], true).await;
    assert_eq!(list, json!({"names": ["A_KEY", "PIN"]}));
    assert_eq!(app.call("GET", "/api/secrets", &[], false).await.0, 401);
    for _ in 0..2 {
        let answer = app.call("DELETE", "/api/secrets/A_KEY", &[], true).await;
        assert_eq!(answer, (200, json!({"ok": true})));
    }
    let (_, list) = app.call("GET", "/api/secrets", &[], true).await;
    assert_eq!(list, json!({"names": ["PIN"]}));

    let (status, body) = save(&app, "pin", "1").await;
    assert_eq!((status, &body["code"]), (400, &json!("bad_name")));
    for value in [String::new(), "x".repeat(1025)] {
        let (status, body) = save(&app, "PIN", &value).await;
        assert_eq!((status, &body["code"]), (400, &json!("bad_value")));
    }
    app.store.broken.store(true, Relaxed);
    let (status, body) = save(&app, "PIN", "1").await;
    assert_eq!((status, &body["code"]), (500, &json!("key_store")));
}

#[tokio::test]
async fn typing_needs_the_owner_to_allow_it() {
    let app = app().await;
    active(&app);
    assert_eq!(type_now(&app, "PIN").await, said(404, "unknown_secret"));
    save(&app, "PIN", "1234").await;
    assert_eq!(type_now(&app, "PIN").await, said(503, "not_connected"));
    assert!(app.shared.snapshot().secrets.unwrap().pending.is_none());
    let typed = typist(&app, true);

    let asked = typing(&app, "PIN");
    let id = until_pending(&app, true).await.unwrap();
    assert_eq!(type_now(&app, "PIN").await, said(423, "ai_busy"));
    let second = typing_as_ai(&app, "PIN").await.unwrap();
    assert_eq!(code(&second), said(409, "busy"));
    app.approvals.decide(&id, false);
    assert_eq!(code(&asked.await.unwrap()), said(403, "denied"));

    // A new value asks again, denied or not.
    save(&app, "OTHER", "5678").await;
    let asked = typing(&app, "OTHER");
    until_pending(&app, true).await;
    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(56)).await;
    tokio::time::resume();
    assert_eq!(code(&asked.await.unwrap()), said(403, "no_answer"));
    assert!(typed.lock().unwrap().is_empty());

    let asked = typing(&app, "OTHER");
    let id = until_pending(&app, true).await.unwrap();
    app.approvals.decide(&id, true);
    assert_eq!(code(&asked.await.unwrap()), said(200, "ok"));
    assert_eq!(*typed.lock().unwrap(), ["5678"]);
    assert!(
        app.shared
            .logs()
            .contains(&"iPhone: clave OTHER: escrita".into())
    );
}

#[tokio::test]
async fn without_the_app_nothing_is_typed() {
    let app = owned_app(false).await;
    active(&app);
    save(&app, "PIN", "1234").await;
    let typed = typist(&app, true);
    assert_eq!(type_now(&app, "PIN").await, said(409, "no_app"));
    assert!(typed.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_account_closed_while_waiting_types_nothing() {
    let app = app().await;
    active(&app);
    save(&app, "PIN", "1234").await;
    let typed = typist(&app, true);
    let asked = typing(&app, "PIN");
    let id = until_pending(&app, true).await.unwrap();
    app.set(State::SignedOut);
    app.approvals.decide(&id, true);
    assert_eq!(code(&asked.await.unwrap()), said(403, "account_required"));
    assert!(typed.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_client_that_goes_away_withdraws_its_request() {
    let app = app().await;
    active(&app);
    save(&app, "PIN", "1234").await;
    let typed = typist(&app, true);
    let address = app.base.strip_prefix("http://").unwrap();
    let mut client = tokio::net::TcpStream::connect(address).await.unwrap();
    let body = r#"{"name":"PIN"}"#;
    let request = format!(
        "POST /api/secret/type HTTP/1.1\r\nHost: {address}\r\nCookie: iosrc_auth={KEY}\r\n\
         Content-Length: {}\r\n\r\n{body}",
        body.len()
    );
    client.write_all(request.as_bytes()).await.unwrap();
    until_pending(&app, true).await;
    drop(client);
    until_pending(&app, false).await;
    assert!(typed.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_value_is_never_given_back() {
    const VALUE: &str = "hunter2-never-to-be-seen";
    let app = app().await;
    active(&app);
    app.approvals.set_bypass(true);
    let mut seen = Vec::new();
    let body = json!({ "value": VALUE }).to_string();
    let bodies = [
        body.clone(),
        format!("\"{VALUE}\""),
        format!(r#"{{"value":["{VALUE}"]}}"#),
        format!(r#"{{"value":{{"{VALUE}":1}}}}"#),
        format!(r#"{{"value":"{VALUE}"#),
        format!(r#"{{"name":"{VALUE}"}}"#),
        json!({ "value": VALUE.repeat(50) }).to_string(),
        VALUE.repeat(1000),
    ];
    let routes = [
        ("GET", "/api/secrets"),
        ("PUT", "/api/secrets/PIN"),
        ("PUT", "/api/secrets/bad"),
        ("POST", "/api/secret/type"),
        ("GET", "/api/status"),
        ("GET", "/api/logs"),
        ("DELETE", "/api/secrets/OTHER"),
    ];
    for broken in [false, true] {
        app.store.broken.store(false, Relaxed);
        save(&app, "PIN", VALUE).await;
        app.store.broken.store(broken, Relaxed);
        for works in [true, false] {
            typist(&app, works);
            for body in &bodies {
                for (method, path) in routes {
                    seen.push(app.send(method, path, &[], true, body.clone()).await.1);
                }
            }
            seen.push(typing(&app, "PIN").await.unwrap().1);
        }
    }
    seen.push(serde_json::to_string(&app.shared.snapshot()).unwrap());
    seen.extend(app.shared.logs());
    let files = std::fs::read_dir(&app.dir).unwrap();
    // `locks/` holds no values.
    for file in files.map(|f| f.unwrap().path()).filter(|p| p.is_file()) {
        seen.push(String::from_utf8_lossy(&std::fs::read(file).unwrap()).into());
    }
    for text in seen {
        assert!(!text.contains("hunter2"), "{text}");
    }
    let logs = app.shared.logs();
    assert!(
        logs.contains(&"iPhone: clave PIN: typing_failed".into()),
        "{logs:?}"
    );
}

#[tokio::test]
async fn no_route_approves_or_turns_the_bypass_on() {
    let app = app().await;
    active(&app);
    save(&app, "PIN", "1234").await;
    let typed = typist(&app, true);
    let asked = typing(&app, "PIN");
    let id = until_pending(&app, true).await.unwrap();
    let before = app.shared.snapshot().secrets.unwrap();
    for path in ["approve", "allow", "decide", "bypass"] {
        let path = format!("/api/secret/{path}");
        let body = json!({"id": id, "allow": true, "on": true}).to_string();
        for method in ["POST", "PUT", "DELETE"] {
            app.send(method, &path, &[], true, body.clone()).await;
        }
    }
    let url = app.base.strip_prefix("http://").unwrap();
    let mut socket = tokio::net::TcpStream::connect(url).await.unwrap();
    let upgrade = format!(
        "GET /ws HTTP/1.1\r\nHost: {url}\r\nCookie: iosrc_auth={KEY}\r\nConnection: upgrade\r\n\
         Upgrade: websocket\r\nSec-WebSocket-Version: 13\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
    );
    socket.write_all(upgrade.as_bytes()).await.unwrap();
    sleep(Duration::from_millis(100)).await;
    for line in [
        format!(r#"{{"secret":"decide","id":"{id}","allow":true}}"#),
        r#"{"secret":"bypass","on":true}"#.to_string(),
    ] {
        // A masked text frame; a mask of zeros leaves the text as it is.
        let mut frame = vec![0x81, 0x80 | line.len() as u8, 0, 0, 0, 0];
        frame.extend_from_slice(line.as_bytes());
        socket.write_all(&frame).await.unwrap();
    }
    sleep(Duration::from_millis(200)).await;
    assert_eq!(app.shared.snapshot().secrets.unwrap(), before);
    assert!(typed.lock().unwrap().is_empty());
    asked.abort();
}

#[tokio::test]
async fn the_phone_of_the_mcp_server_lists_and_types_through_the_app() {
    let app = app().await;
    active(&app);
    std::fs::write(app.dir.join("access.key"), KEY).unwrap();
    let phone = Phone::new(app.dir.join("agent.json"), app.base.clone(), "a1b2c3d4");
    save(&app, "PIN", "1234").await;
    assert_eq!(phone.secret_names().await.unwrap(), ["PIN"]);
    let error = phone.type_secret("PIN").await.unwrap_err().to_string();
    assert_eq!(error, "el iPhone no está conectado");
    let typed = typist(&app, true);
    app.approvals.set_bypass(true);
    // As the MCP server does around the call.
    let _held = take_lock(&app).unwrap();
    phone.type_secret("PIN").await.unwrap();
    assert_eq!(*typed.lock().unwrap(), ["1234"]);

    let closed = Phone::new(app.dir.join("agent.json"), "http://127.0.0.1:9", "a1b2c3d4");
    let error = closed.secret_names().await.unwrap_err().to_string();
    assert!(error.starts_with("abre la app Ares Connect"), "{error}");
}

fn take_lock(app: &App) -> Option<turn::Turn> {
    turn::Turn::try_take(&turn::dir(&app.dir.join("agent.json")), "a1b2c3d4").unwrap()
}

/// As a 2.0 MCP asks: it says it already holds the iPhone's lock.
fn typing_as_ai(app: &App, name: &str) -> JoinHandle<(u16, String)> {
    post_typing_with(app, json!({ "name": name }), Some("ai"))
}

// A 1.x MCP holds no lock: it must not type into what another AI is doing.
#[tokio::test]
async fn a_caller_without_the_lock_gets_it_or_is_refused() {
    let app = app().await;
    active(&app);
    save(&app, "PIN", "1234").await;
    let typed = typist(&app, true);

    let other = take_lock(&app).unwrap();
    assert_eq!(type_now(&app, "PIN").await, said(423, "ai_busy"));
    assert!(app.shared.snapshot().secrets.unwrap().pending.is_none());
    drop(other);

    let asked = typing(&app, "PIN");
    let id = until_pending(&app, true).await.unwrap();
    assert!(take_lock(&app).is_none(), "the agent holds it meanwhile");
    app.approvals.decide(&id, true);
    assert_eq!(code(&asked.await.unwrap()), said(200, "ok"));
    assert!(take_lock(&app).is_some());
    assert_eq!(*typed.lock().unwrap(), ["1234"]);
}

#[tokio::test]
async fn taking_control_withdraws_a_secret_that_waits() {
    for ai in [true, false] {
        let app = app().await;
        active(&app);
        save(&app, "PIN", "1234").await;
        let typed = typist(&app, true);
        // The 2.0 MCP holds the lock until its call answers.
        let held = ai.then(|| take_lock(&app).unwrap());
        let asked = match ai {
            true => typing_as_ai(&app, "PIN"),
            false => typing(&app, "PIN"),
        };
        until_pending(&app, true).await;
        let person = app.device.kept.person().clone();
        let taken = tokio::spawn(async move { person.take().await });
        let answer = timeout(Duration::from_secs(5), asked).await;
        assert_eq!(code(&answer.unwrap().unwrap()), said(409, "person_control"));
        assert!(app.shared.snapshot().secrets.unwrap().pending.is_none());
        drop(held);
        assert!(taken.await.unwrap());
        // In control: nothing is even asked.
        assert_eq!(type_now(&app, "PIN").await, said(409, "person_control"));
        assert!(app.shared.snapshot().secrets.unwrap().pending.is_none());
        assert!(typed.lock().unwrap().is_empty());
    }
}

#[tokio::test]
async fn with_several_iphones_no_secret_is_typed_on_a_guess() {
    let app = app().await;
    active(&app);
    save(&app, "PIN", "1234").await;
    app.approvals.set_bypass(true);
    let typed = typist(&app, true);
    app.shared.add("e5f60718", None);
    assert_eq!(type_now(&app, "PIN").await, said(400, "device_required"));
    assert!(typed.lock().unwrap().is_empty());
}

async fn json_call(app: &App, method: &'static str, path: &str, body: Value) -> (u16, Value) {
    let (status, text) = app.send(method, path, &[], true, body.to_string()).await;
    (status, serde_json::from_str(&text).unwrap_or_default())
}

fn failed(answer: (u16, Value)) -> (u16, String) {
    (answer.0, answer.1["code"].as_str().unwrap_or("ok").into())
}

#[tokio::test]
async fn iphones_are_added_renamed_set_up_and_removed() {
    let app = app().await;
    active(&app);
    let (status, list) = json_call(&app, "GET", "/api/devices", json!({})).await;
    assert_eq!(
        (status, &list["limit"], &list["found"]),
        (200, &json!(10), &json!([]))
    );
    assert_eq!(list["devices"][0]["id"], "a1b2c3d4");
    // A UDID alone is not a pairing.
    assert_eq!(list["devices"][0]["paired"], false);

    let (status, added) = json_call(&app, "POST", "/api/devices", json!({"udid": "0000-B"})).await;
    assert_eq!(
        (status, &added["mode"], &added["udid"]),
        (200, &json!("usb"), &json!("0000-B"))
    );
    assert_eq!(added["paired"], false);
    let one = format!("/api/devices/{}", added["id"].as_str().unwrap());

    let again = json_call(&app, "POST", "/api/devices", json!({"udid": "0000-B"})).await;
    assert_eq!(failed(again), said(409, "duplicate"));
    for udid in ["", "../x"] {
        let bad = json_call(&app, "POST", "/api/devices", json!({ "udid": udid })).await;
        assert_eq!(failed(bad), said(400, "bad_udid"), "{udid}");
    }

    let (_, renamed) = json_call(&app, "PATCH", &one, json!({"name": " Beto "})).await;
    assert_eq!(renamed["name"], "Beto");
    for name in [String::new(), "  ".into(), "ñ".repeat(65)] {
        let bad = json_call(&app, "PATCH", &one, json!({ "name": name })).await;
        assert_eq!(failed(bad), said(400, "bad_name"));
    }
    let long = json_call(&app, "PATCH", &one, json!({"name": "ñ".repeat(64)})).await;
    assert_eq!(long.0, 200);

    let path = format!("{one}/connection");
    let body = json!({"mode": "auto", "host": "100.1.1.1", "port": 5});
    let (_, entry) = json_call(&app, "PUT", &path, body).await;
    assert_eq!(
        (&entry["mode"], &entry["port"]),
        (&json!("auto"), &json!(5))
    );
    let bad = json_call(&app, "PUT", &path, json!({"mode": "wifi"})).await;
    assert_eq!(failed(bad), said(400, "bad_connection"));

    for (method, path, body) in [
        ("PATCH", "/api/devices/00000000", json!({"name": "x"})),
        ("DELETE", "/api/devices/00000000", json!({})),
        (
            "PUT",
            "/api/devices/00000000/connection",
            json!({"mode": "usb"}),
        ),
        ("POST", "/api/devices/00000000/pair", json!({})),
        ("POST", "/api/devices/00000000/activate", json!({})),
        ("POST", "/api/devices/00000000/restart", json!({})),
    ] {
        let answer = json_call(&app, method, path, body).await;
        assert_eq!(
            failed(answer),
            said(404, "unknown_device"),
            "{method} {path}"
        );
    }

    for n in 0..8 {
        let udid = format!("U{n}");
        assert_eq!(
            json_call(&app, "POST", "/api/devices", json!({ "udid": udid }))
                .await
                .0,
            200
        );
    }
    let full = json_call(&app, "POST", "/api/devices", json!({"udid": "U8"})).await;
    assert_eq!(failed(full), said(409, "limit"));

    let removed = json_call(&app, "DELETE", &one, json!({})).await;
    assert_eq!(removed, (200, json!({"ok": true})));
    assert_eq!(app.registry.list().len(), 9);
}

#[tokio::test]
async fn several_iphones_need_to_be_named_and_the_approval_is_for_one() {
    let app = app().await;
    active(&app);
    save(&app, "PIN", "1234").await;
    let typed = typist(&app, true);
    let other = app
        .registry
        .add("0000-B".into(), Some("Beto".into()))
        .unwrap();
    let second = app.shared.add(&other.id, other.name.clone());
    let (sender, _commands) = mpsc::channel::<Request>(4);
    second.set_typist(Some(sender));

    assert_eq!(type_now(&app, "PIN").await, said(400, "device_required"));
    assert_eq!(
        type_on(&app, "PIN", "00000000")
            .await
            .map(|a| code(&a))
            .unwrap(),
        said(404, "unknown_device")
    );

    let asked = type_on(&app, "PIN", "a1b2c3d4");
    let id = until_pending(&app, true).await.unwrap();
    app.approvals.decide(&id, true);
    assert_eq!(code(&asked.await.unwrap()), said(200, "ok"));
    assert_eq!(*typed.lock().unwrap(), ["1234"]);

    // Allowed on one, asked again on the other; removing it refuses the waiter.
    let asked = type_on(&app, "PIN", &other.id);
    until_pending(&app, true).await;
    let pending = app.shared.snapshot().secrets.unwrap().pending.unwrap();
    assert_eq!(pending.device.as_deref(), Some(other.id.as_str()));
    assert_eq!(pending.device_name.as_deref(), Some("Beto"));
    let path = format!("/api/devices/{}", other.id);
    assert_eq!(json_call(&app, "DELETE", &path, json!({})).await.0, 200);
    assert_eq!(code(&asked.await.unwrap()), said(403, "denied"));
    assert!(
        app.shared
            .logs()
            .contains(&"Beto: clave PIN: denied".into())
    );
}

#[tokio::test]
async fn a_person_in_control_after_the_approval_types_nothing() {
    let app = app().await;
    active(&app);
    save(&app, "PIN", "1234").await;
    let typed = typist(&app, true);
    let asked = typing(&app, "PIN");
    let id = until_pending(&app, true).await.unwrap();
    let locks = turn::dir(&app.dir.join("agent.json"));
    assert!(app.device.kept.person().take().await);
    assert!(turn::person_in_control(&locks, "a1b2c3d4"));
    app.approvals.decide(&id, true);
    assert_eq!(code(&asked.await.unwrap()), said(409, "person_control"));
    assert!(typed.lock().unwrap().is_empty());
}

#[tokio::test]
async fn tiles_give_a_picture_and_lock_from_this_computer_or_remote_access() {
    let app = app().await;
    active(&app);
    let remote = [("Host", "pc.tail.ts.net:8444")];
    let thumb = "/api/devices/a1b2c3d4/thumb";
    // No picture and no viewer: nothing yet, and nothing to lock or capture.
    assert_eq!(app.call("GET", thumb, &remote, true).await.0, 204);
    for (method, path) in [GATED[10], GATED[11]] {
        let (status, body) = app.call(method, path, &remote, true).await;
        assert_eq!((status, &body["code"]), (503, &json!("not_connected")));
    }
    for (method, path) in [GATED[9], GATED[10], GATED[11]] {
        let other = path.replace("a1b2c3d4", "00000000");
        let other: &'static str = other.leak();
        let (status, body) = app.call(method, other, &[], true).await;
        assert_eq!((status, &body["code"]), (404, &json!("unknown_device")));
    }

    let (sender, mut asks) = mpsc::channel(4);
    app.device.set_asker(Some(sender));
    tokio::spawn(async move {
        while let Some(ask) = asks.recv().await {
            let mut png = std::io::Cursor::new(Vec::new());
            image::RgbImage::new(1170, 2532)
                .write_to(&mut png, image::ImageFormat::Png)
                .unwrap();
            match ask {
                Ask::Thumb(reply) => drop(reply.send(png.into_inner())),
                Ask::Screenshot(reply) => drop(reply.send(Ok(png.into_inner()))),
                _ => {}
            }
        }
    });
    let mut status = 204;
    for _ in 0..100 {
        status = app.send("GET", thumb, &remote, true, String::new()).await.0;
        if status != 204 {
            break;
        }
        sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(status, 200);
    let (status, _) = app.call("GET", GATED[10].1, &remote, true).await;
    assert_eq!(status, 200);

    let (sender, mut commands) = mpsc::channel::<Request>(4);
    app.device.set_typist(Some(sender));
    tokio::spawn(async move {
        while let Some(Request { command, done }) = commands.recv().await {
            assert!(matches!(command, Command::Button("lock")));
            let _ = done.send(());
        }
    });
    let ai = take_lock(&app).unwrap();
    let (status, body) = app.call("POST", GATED[11].1, &remote, true).await;
    assert_eq!((status, &body["code"]), (423, &json!("ai_busy")));
    drop(ai);
    let (status, body) = app.call("POST", GATED[11].1, &remote, true).await;
    assert_eq!((status, body), (200, json!({"ok": true})));
}

#[tokio::test]
async fn restart_retries_a_lost_iphone_at_once_and_leaves_the_wizard_alone() {
    let app = app().await;
    active(&app);
    for (stage, retried) in [
        ("unreachable", true),
        ("error", true),
        ("reconnecting", true),
        ("devmode", false),
        ("streaming", false),
    ] {
        app.device.publish(Snapshot::stage(stage));
        let (status, _) = app.call("POST", GATED[2].1, &[], true).await;
        assert_eq!(status, 200);
        let asked = timeout(Duration::from_millis(50), app.device.reconfigure.notified());
        assert_eq!(asked.await.is_ok(), retried, "{stage}");
    }
}

#[tokio::test]
async fn the_panel_types_a_secret_even_while_a_person_is_in_control() {
    let app = app().await;
    active(&app);
    let typed = typist(&app, true);
    assert_eq!(save(&app, "PIN", "1234").await.0, 200);
    app.approvals.set_bypass(true);
    assert!(app.device.kept.person().take().await);
    let refused = typing(&app, "PIN").await.unwrap();
    assert_eq!(code(&refused), said(409, "person_control"));
    let panel = post_typing_with(&app, json!({"name": "PIN"}), Some("person"));
    assert_eq!(panel.await.unwrap().0, 200);
    assert_eq!(*typed.lock().unwrap(), ["1234"]);
}

const ACTIVITY: &str = "/api/devices/a1b2c3d4/activity";

async fn entries(app: &App) -> Value {
    let (status, body) = app.call("GET", ACTIVITY, &[], true).await;
    assert_eq!(status, 200);
    body["entries"].clone()
}

async fn post(app: &App, actor: &'static str, body: Value) -> u16 {
    let headers = [("x-ares-actor", actor)];
    let sent = app.send("POST", ACTIVITY, &headers, true, body.to_string());
    sent.await.0
}

#[tokio::test]
async fn only_the_ai_adds_activity_and_only_what_it_may() {
    let app = app().await;
    active(&app);
    let opened = json!({"kind": "app_opened", "app": "Mail"});
    assert_eq!(post(&app, "person", opened.clone()).await, 400);
    assert_eq!(app.call("POST", ACTIVITY, &[], true).await.0, 400);
    for body in [
        json!({"kind": "used", "by": "person"}),
        json!({"kind": "text"}),
        json!({"kind": "app_opened"}),
        json!({"kind": "app_opened", "app": ""}),
        json!({"kind": "app_opened", "app": "a".repeat(65)}),
    ] {
        assert_eq!(post(&app, "ai", body.clone()).await, 400, "{body}");
    }
    assert_eq!(entries(&app).await, json!([]));
    assert_eq!(post(&app, "ai", opened.clone()).await, 200);
    assert_eq!(post(&app, "ai", opened).await, 200);
    assert_eq!(post(&app, "ai", json!({"kind": "apps_moved"})).await, 200);
    let listed = entries(&app).await;
    assert_eq!(listed[0]["kind"], "apps_moved");
    assert_eq!(
        (&listed[1]["app"], &listed[1]["by"], &listed[1]["count"]),
        (&json!("Mail"), &json!("ai"), &json!(2))
    );
    app.device.publish_activity();
    assert_eq!(
        app.shared.snapshot().devices[0].last_activity,
        listed[0]["at"].as_u64()
    );

    // The MCP's own notes, named by the bundle id it never listed.
    std::fs::write(app.dir.join("access.key"), KEY).unwrap();
    let phone = Phone::new(app.dir.join("agent.json"), &app.base, "a1b2c3d4");
    phone.note_launch("com.apple.Maps").await;
    assert_eq!(entries(&app).await[0]["app"], "com.apple.Maps");

    let (status, _) = app.call("DELETE", "/api/devices/a1b2c3d4", &[], true).await;
    assert_eq!(status, 200);
    assert!(app.device.kept.activity().list().is_empty());
}

#[tokio::test]
async fn both_servers_give_the_same_log_without_anything_typed() {
    let app = app().await;
    active(&app);
    let front = Front::bind(0).await.unwrap();
    let mut viewer = front.open("a1b2c3d4", "usb", app.device.kept.clone());
    app.device.set_typist(Some(viewer.sender.clone()));
    let cookie = format!("iosrc={}", viewer.token);
    tokio::spawn(async move {
        while let Some(request) = viewer.commands.recv().await {
            let _ = request.done.send(());
        }
    });
    let at = format!("http://127.0.0.1:{}/d/a1b2c3d4", front.port);
    let page = move |method: &'static str, route: &'static str, body: &'static str| {
        let (url, cookie) = (format!("{at}{route}"), cookie.clone());
        tokio::task::spawn_blocking(move || {
            let http: ureq::Agent = ureq::Agent::config_builder().proxy(None).build().into();
            let request = ureq::http::Request::builder()
                .method(method)
                .uri(url)
                .header("Cookie", cookie)
                .header("Content-Type", "application/json")
                .body(body)
                .unwrap();
            let mut reply = http.run(request).unwrap();
            reply.body_mut().read_to_string().unwrap()
        })
    };
    page("POST", "/clipboard", r#"{"text":"pasted words"}"#)
        .await
        .unwrap();
    page("POST", "/key", r#"{"usages":[4]}"#).await.unwrap();
    page("POST", "/key", r#"{"usages":[]}"#).await.unwrap();
    page("POST", "/button", r#"{"name":"lock"}"#).await.unwrap();
    page("POST", "/take", "{}").await.unwrap();
    assert_eq!(save(&app, "PIN", "7391").await.0, 200);
    app.approvals.set_bypass(true);
    let typed = post_typing_with(&app, json!({"name": "PIN"}), Some("person"));
    assert_eq!(typed.await.unwrap().0, 200);

    let log = page("GET", "/activity", "").await.unwrap();
    let both: Value = serde_json::from_str(&log).unwrap();
    assert_eq!(both["entries"], entries(&app).await);
    let kinds: Vec<&str> = both["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["secret", "took_control", "locked", "used", "text"]);
    assert_eq!(both["entries"][0]["outcome"], "ok");
    for private in ["pasted words", "7391", "usages"] {
        assert!(!log.contains(private), "{private}");
    }
}

#[tokio::test]
async fn keeping_the_activity_is_off_and_only_this_computer_turns_it_on() {
    let app = app().await;
    let off = json!({"keep_activity": false});
    assert_eq!(
        app.call("GET", "/api/settings", &[], true).await,
        (200, off)
    );
    let on = json!({"keep_activity": true}).to_string();
    let remote = [("Host", "pc.tail.ts.net:8444")];
    let (status, _) = app
        .send("PUT", "/api/settings", &remote, true, on.clone())
        .await;
    assert_eq!(status, 403);
    let (status, _) = app.send("PUT", "/api/settings", &[], true, on).await;
    assert_eq!(status, 200);
    assert!(app.registry.config().keep_activity && app.shared.keeps_activity());
}

const UNLOCK: &str = "/api/devices/a1b2c3d4/unlock";
const PIN: &str = "482913";

/// A locked iPhone that opens with `PIN`, and how many times a PIN was typed on it.
#[derive(Clone)]
struct Lockable {
    locked: Arc<AtomicBool>,
    typed: Arc<Mutex<Vec<bool>>>,
    /// The answer to the next typed PIN is lost.
    lose: Arc<AtomicBool>,
    /// The next typed PIN takes this many milliseconds to be answered.
    slow: Arc<AtomicU64>,
}

/// As the first reading after connecting says it.
fn connected_as(app: &App, model: &str) {
    app.device.set_vitals(Vitals {
        model: Some(model.into()),
        ..Vitals::default()
    });
}

fn lockable(app: &App) -> Lockable {
    connected_as(app, "iPhone17,1");
    let phone = Lockable {
        locked: Arc::new(AtomicBool::new(true)),
        typed: Arc::default(),
        lose: Arc::default(),
        slow: Arc::default(),
    };
    let (typist, mut commands) = mpsc::channel::<Request>(64);
    let (asker, mut asks) = mpsc::channel::<Ask>(8);
    app.device.set_typist(Some(typist));
    app.device.set_asker(Some(asker));
    let on = phone.clone();
    tokio::spawn(async move {
        while let Some(Request { command, done }) = commands.recv().await {
            if let Command::Secret(secret) = command {
                let right = secret.expose() == PIN;
                on.typed.lock().unwrap().push(right);
                on.locked.store(!right, Relaxed);
                sleep(Duration::from_millis(on.slow.swap(0, Relaxed))).await;
                if on.lose.swap(false, Relaxed) {
                    continue;
                }
            }
            let _ = done.send(());
        }
    });
    let on = phone.clone();
    tokio::spawn(async move {
        while let Some(ask) = asks.recv().await {
            if let Ask::Locked(reply) = ask {
                let _ = reply.send(on.locked.load(Relaxed));
            }
        }
    });
    phone
}

/// Every file under `dir`, as text.
fn files(dir: &std::path::Path) -> String {
    let mut all = String::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        all += &path.display().to_string();
        // The account lock holds nothing, and Windows refuses to read a locked file.
        if path.extension().is_some_and(|e| e == "lock") {
            continue;
        }
        match path.is_dir() {
            true => all += &files(&path),
            false => all += &String::from_utf8_lossy(&std::fs::read(path).unwrap()),
        }
    }
    all
}

#[tokio::test]
async fn an_ipad_unlocks_only_if_it_is_on_the_list() {
    let app = app().await;
    app.set(State::Active { grace_until: None });
    let phone = lockable(&app);
    let person = [("x-ares-actor", "person")];
    let enable = json!({"enabled": true, "pin": PIN}).to_string();
    let (status, _) = app.send("PUT", UNLOCK, &[], true, enable.clone()).await;
    assert_eq!(status, 200);

    // Touch ID in the top button: stored before the model was known, still never tried.
    connected_as(&app, "iPad13,1");
    assert_eq!(
        app.shared.snapshot().devices[0].vitals.unlock_supported,
        Some(false)
    );
    let (status, body) = app.call("POST", UNLOCK, &person, true).await;
    assert_eq!((status, &body["code"]), (409, &json!("unsupported_model")));
    let detail = body["detail"].as_str().unwrap();
    assert!(!detail.contains("iPhone"), "{detail}");
    let (status, text) = app.send("PUT", UNLOCK, &[], true, enable).await;
    assert!(
        status == 409 && text.contains("unsupported_model"),
        "{text}"
    );
    assert!(phone.typed.lock().unwrap().is_empty());

    connected_as(&app, "iPad12,1");
    let (status, body) = app.call("POST", UNLOCK, &person, true).await;
    assert_eq!((status, body), (200, json!({"was_locked": true})));
    assert_eq!(*phone.typed.lock().unwrap(), [true]);
}

#[tokio::test]
async fn an_unlock_pin_is_set_only_from_this_computer_and_only_digits() {
    let app = app().await;
    app.set(State::Active { grace_until: None });
    let enable = |pin: &str| json!({"enabled": true, "pin": pin}).to_string();
    let remote = [("Host", "pc.tail.ts.net:8444")];
    let (status, text) = app.send("PUT", UNLOCK, &remote, true, enable(PIN)).await;
    assert!(status == 403 && text.contains("local_only"), "{text}");
    for pin in ["", "123", "12345", "1234567", "12a4", "１２３４"] {
        let (status, text) = app.send("PUT", UNLOCK, &[], true, enable(pin)).await;
        assert!(status == 400 && text.contains("bad_pin"), "{pin:?}: {text}");
    }
    let (status, text) = app.send("PUT", UNLOCK, &[], true, "{".into()).await;
    assert!(status == 400 && text.contains("bad_body"), "{text}");
    app.store.broken.store(true, Relaxed);
    let (status, text) = app.send("PUT", UNLOCK, &[], true, enable(PIN)).await;
    assert!(status == 500 && text.contains("key_store"), "{text}");
    assert!(!text.contains(PIN));
    app.store.broken.store(false, Relaxed);
    assert!(app.store.values.lock().unwrap().is_empty());
    assert!(!app.registry.list()[0].auto_unlock);

    let (status, text) = app.send("PUT", UNLOCK, &[], true, enable(PIN)).await;
    assert_eq!((status, text.as_str()), (200, r#"{"ok":true}"#));
    assert!(app.registry.list()[0].auto_unlock);
    assert!(app.shared.snapshot().devices[0].auto_unlock);
    // Neither listed as a secret nor typed as one.
    let (_, names) = app.call("GET", "/api/secrets", &[], true).await;
    assert_eq!(names, json!({"names": []}));
    let body = json!({"name": "unlock-a1b2c3d4"}).to_string();
    let (_, text) = app.send("POST", "/api/secret/type", &[], true, body).await;
    assert!(text.contains("bad_name"), "{text}");

    let off = json!({"enabled": false}).to_string();
    app.store.broken.store(true, Relaxed);
    let (status, text) = app.send("PUT", UNLOCK, &[], true, off.clone()).await;
    assert!(status == 500 && text.contains("pin_left"), "{text}");
    assert!(!app.registry.list()[0].auto_unlock, "stays off");
    app.store.broken.store(false, Relaxed);
    assert_eq!(app.send("PUT", UNLOCK, &[], true, off).await.0, 200);
    assert!(app.store.values.lock().unwrap().is_empty());

    // Removing the iPhone removes its PIN.
    assert_eq!(app.send("PUT", UNLOCK, &[], true, enable(PIN)).await.0, 200);
    app.call("DELETE", "/api/devices/a1b2c3d4", &[], true).await;
    assert!(app.store.values.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_panel_and_the_ai_unlock_and_the_pin_is_typed_once() {
    let app = app().await;
    app.set(State::Active { grace_until: None });
    let phone = lockable(&app);
    let person = [("x-ares-actor", "person")];
    let ai = [("x-ares-actor", "ai")];
    let (status, body) = app.call("POST", UNLOCK, &person, true).await;
    assert_eq!((status, &body["code"]), (409, &json!("locked")));

    let mut bodies = String::new();
    let enable = |pin: &str| json!({"enabled": true, "pin": pin}).to_string();
    bodies += &app.send("PUT", UNLOCK, &[], true, enable(PIN)).await.1;
    // From a phone too, and two at once type it once.
    let remote = [("Host", "pc.tail.ts.net:8444"), ("x-ares-actor", "person")];
    let (first, second) = tokio::join!(
        app.send("POST", UNLOCK, &remote, true, "{}".into()),
        app.send("POST", UNLOCK, &person, true, "{}".into())
    );
    assert_eq!((first.0, second.0), (200, 200), "{} {}", first.1, second.1);
    let mut answers = [first.1, second.1];
    answers.sort();
    assert_eq!(
        answers,
        [r#"{"was_locked":false}"#, r#"{"was_locked":true}"#]
    );
    assert_eq!(*phone.typed.lock().unwrap(), [true]);
    let card = &app.shared.snapshot().devices[0];
    assert_eq!(card.vitals.locked, Some(false));
    assert!(!card.unlock_failed);

    // A wrong PIN: one attempt.
    bodies += &app.send("PUT", UNLOCK, &[], true, enable("000000")).await.1;
    phone.locked.store(true, Relaxed);
    // The panel's hold on the iPhone lasts 5 s: an AI could not have taken it before.
    sleep(Duration::from_millis(5200)).await;
    for _ in 0..2 {
        let (status, text) = app.send("POST", UNLOCK, &ai, true, "{}".into()).await;
        assert!(status == 409 && text.contains("unlock_failed"), "{text}");
        bodies += &text;
    }
    assert_eq!(*phone.typed.lock().unwrap(), [true, false]);
    assert!(app.shared.snapshot().devices[0].unlock_failed);
    // A new PIN allows another one.
    bodies += &app.send("PUT", UNLOCK, &[], true, enable(PIN)).await.1;
    assert!(!app.shared.snapshot().devices[0].unlock_failed);

    // The AI never types while a person is in control.
    assert!(app.device.kept.person().act(None));
    let (status, body) = app.call("POST", UNLOCK, &ai, true).await;
    assert_eq!((status, &body["code"]), (409, &json!("person_control")));
    assert_eq!(phone.typed.lock().unwrap().len(), 2);

    let activity = app.device.kept.activity().list();
    let activity = serde_json::to_string(&activity).unwrap();
    assert!(
        activity.contains(r#""kind":"unlocked","by":"person""#),
        "{activity}"
    );
    assert!(
        activity.contains(r#""kind":"unlock_failed","by":"ai""#),
        "{activity}"
    );
    let logs = app.shared.logs().join("\n");
    let status = serde_json::to_string(&app.shared.snapshot()).unwrap();
    for text in [bodies, activity, logs, status, files(&app.dir)] {
        assert!(!text.contains(PIN) && !text.contains("000000"), "{text}");
    }
}

const PROMPTS: &str = "/api/devices/a1b2c3d4/prompts";
const PROMPT: &str = "/api/devices/a1b2c3d4/prompt";

#[tokio::test]
async fn a_prompt_gets_the_pin_only_once_the_owner_allows_it_and_it_has_opened_the_iphone() {
    let app = app().await;
    app.set(State::Active { grace_until: None });
    let phone = lockable(&app);
    phone.locked.store(false, Relaxed);
    let ai = [("x-ares-actor", "ai")];
    let on = json!({"enabled": true}).to_string();
    let enable = json!({"enabled": true, "pin": PIN}).to_string();
    let mut bodies = String::new();

    let remote = [("Host", "pc.tail.ts.net:8444")];
    let (status, text) = app.send("PUT", PROMPTS, &remote, true, on.clone()).await;
    assert!(status == 403 && text.contains("local_only"), "{text}");
    let (status, text) = app.send("PUT", PROMPTS, &[], true, on.clone()).await;
    assert!(status == 409 && text.contains("unlock_required"), "{text}");
    let (status, text) = app.send("POST", PROMPT, &ai, true, "{}".into()).await;
    assert!(status == 409 && text.contains("prompts_off"), "{text}");
    bodies += &text;

    bodies += &app.send("PUT", UNLOCK, &[], true, enable.clone()).await.1;
    let (status, text) = app.send("PUT", PROMPTS, &[], true, on.clone()).await;
    assert_eq!((status, text.as_str()), (200, r#"{"ok":true}"#));
    assert!(app.shared.snapshot().devices[0].complete_prompts);
    // Saved, but it has opened nothing yet.
    let (status, text) = app.send("POST", PROMPT, &ai, true, "{}".into()).await;
    assert!(status == 409 && text.contains("pin_unproven"), "{text}");
    bodies += &text;
    assert!(phone.typed.lock().unwrap().is_empty());

    phone.locked.store(true, Relaxed);
    let (status, text) = app.send("POST", PROMPT, &ai, true, "{}".into()).await;
    assert!(status == 409 && text.contains(r#""locked""#), "{text}");
    assert_eq!(
        app.send("POST", UNLOCK, &ai, true, "{}".into()).await.0,
        200
    );
    let (status, text) = app.send("POST", PROMPT, &ai, true, "{}".into()).await;
    assert_eq!((status, text.as_str()), (200, r#"{"completed":true}"#));
    assert_eq!(*phone.typed.lock().unwrap(), [true, true]);

    assert!(app.device.kept.person().act(None));
    let (status, text) = app.send("POST", PROMPT, &ai, true, "{}".into()).await;
    assert!(status == 409 && text.contains("person_control"), "{text}");
    bodies += &text;
    assert_eq!(phone.typed.lock().unwrap().len(), 2);

    // Turning automatic unlock off takes this with it.
    let off = json!({"enabled": false}).to_string();
    assert_eq!(app.send("PUT", UNLOCK, &[], true, off).await.0, 200);
    assert!(!app.registry.list()[0].complete_prompts);
    assert!(!app.shared.snapshot().devices[0].complete_prompts);

    let activity = app.device.kept.activity().list();
    let activity = serde_json::to_string(&activity).unwrap();
    for outcome in [
        "prompts_off",
        "pin_unproven",
        "locked",
        "ok",
        "person_control",
    ] {
        let line = format!(r#""kind":"prompt","by":"ai","outcome":"{outcome}""#);
        assert!(activity.contains(&line), "{outcome}: {activity}");
    }
    let logs = app.shared.logs().join("\n");
    let status = serde_json::to_string(&app.shared.snapshot()).unwrap();
    for text in [bodies, activity, logs, status, files(&app.dir)] {
        assert!(!text.contains(PIN), "{text}");
    }
}

/// Unlocked once with the PIN, with confirmations inside apps turned on.
async fn confirming() -> (App, Lockable) {
    let app = app().await;
    app.set(State::Active { grace_until: None });
    let phone = lockable(&app);
    let enable = json!({"enabled": true, "pin": PIN}).to_string();
    assert_eq!(app.send("PUT", UNLOCK, &[], true, enable).await.0, 200);
    let on = json!({"enabled": true}).to_string();
    assert_eq!(app.send("PUT", PROMPTS, &[], true, on).await.0, 200);
    let (status, _) = app.send("POST", UNLOCK, &[], true, "{}".into()).await;
    assert_eq!(status, 200);
    (app, phone)
}

fn logged(app: &App) -> String {
    serde_json::to_string(&app.device.kept.activity().list()).unwrap()
}

#[tokio::test]
async fn a_fourth_confirmation_and_a_lost_answer_are_told_apart_from_ok() {
    let (app, phone) = confirming().await;
    let ai = [("x-ares-actor", "ai")];
    let ask = || app.send("POST", PROMPT, &ai, true, "{}".into());
    phone.lose.store(true, Relaxed);
    let (status, text) = ask().await;
    assert!(status == 502 && text.contains("prompt_unsure"), "{text}");
    assert!(text.contains("no repitas"), "{text}");
    assert_eq!(ask().await.0, 200);
    assert_eq!(ask().await.0, 200);
    // The fourth waits for the owner, who says no.
    let owner = async {
        let id = until_pending(&app, true).await.unwrap();
        app.approvals.decide(&id, false);
    };
    let ((status, text), ()) = tokio::join!(ask(), owner);
    assert!(status == 403 && text.contains("prompt_denied"), "{text}");
    assert_eq!(phone.typed.lock().unwrap().len(), 4);
    let log = logged(&app);
    assert!(log.contains(r#""outcome":"prompt_unsure""#), "{log}");
}

#[tokio::test]
async fn a_client_that_hangs_up_withdraws_the_question() {
    let (app, phone) = confirming().await;
    let ai = [("x-ares-actor", "ai")];
    for _ in 0..3 {
        assert_eq!(
            app.send("POST", PROMPT, &ai, true, "{}".into()).await.0,
            200
        );
    }
    let address = app.base.trim_start_matches("http://");
    let mut client = std::net::TcpStream::connect(address).unwrap();
    let request = format!(
        "POST {PROMPT} HTTP/1.1\r\nHost: {address}\r\nCookie: iosrc_auth={KEY}\r\n\
         x-ares-actor: ai\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}"
    );
    std::io::Write::write_all(&mut client, request.as_bytes()).unwrap();
    let id = until_pending(&app, true).await.unwrap();
    drop(client);
    assert!(until_pending(&app, false).await.is_none());
    app.approvals.decide(&id, true);
    // One for the unlock and the three that went alone.
    assert_eq!(phone.typed.lock().unwrap().len(), 4);
}

#[tokio::test]
async fn a_client_that_hangs_up_leaves_no_marker_and_no_silence() {
    let (app, phone) = confirming().await;
    phone.slow.store(500, Relaxed);
    let address = app.base.trim_start_matches("http://");
    let mut client = std::net::TcpStream::connect(address).unwrap();
    let request = format!(
        "POST {PROMPT} HTTP/1.1\r\nHost: {address}\r\nCookie: iosrc_auth={KEY}\r\n\
         x-ares-actor: ai\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}"
    );
    std::io::Write::write_all(&mut client, request.as_bytes()).unwrap();
    while phone.typed.lock().unwrap().len() < 2 {
        sleep(Duration::from_millis(10)).await;
    }
    drop(client);
    sleep(Duration::from_secs(1)).await;
    let log = logged(&app);
    assert!(
        log.contains(r#""kind":"prompt","by":"ai","outcome":"ok""#),
        "{log}"
    );
    assert!(!app.device.marker().unwrap().exists());
}

#[tokio::test]
async fn a_pin_saved_while_an_unlock_runs_is_not_taken_as_proven() {
    let (app, phone) = confirming().await;
    phone.locked.store(true, Relaxed);
    let other = json!({"enabled": true, "pin": "000000"}).to_string();
    let (opened, saved) = tokio::join!(app.send("POST", UNLOCK, &[], true, "{}".into()), async {
        sleep(Duration::from_millis(500)).await;
        app.send("PUT", UNLOCK, &[], true, other).await
    });
    assert_eq!((opened.0, saved.0), (200, 200), "{} {}", opened.1, saved.1);
    let (status, text) = app.send("POST", PROMPT, &[], true, "{}".into()).await;
    assert!(status == 409 && text.contains("pin_unproven"), "{text}");
}

impl App {
    fn stored_pin(&self) -> bool {
        let values = self.store.values.lock().unwrap();
        values.values().any(|value| value == PIN)
    }

    /// What the next start does.
    async fn restart_sweep(&self) {
        let vault = Vault::new(
            Box::new(self.store.clone()),
            self.dir.join("secret-names.json"),
        );
        let (shared, registry) = (self.shared.clone(), self.registry.clone());
        agent::forget_leftover_pins(shared, registry, Arc::new(vault)).await;
    }
}

#[tokio::test]
async fn no_pin_outlives_the_option_or_the_iphone() {
    let app = app().await;
    active(&app);
    let enable = json!({"enabled": true, "pin": PIN}).to_string();
    let disable = json!({"enabled": false}).to_string();

    // The settings cannot be written: a folder where the temporary file goes.
    let blocked = app.dir.join(format!("agent.tmp{}", std::process::id()));
    std::fs::create_dir(&blocked).unwrap();
    let (status, text) = app.send("PUT", UNLOCK, &[], true, enable.clone()).await;
    assert!(status == 500 && text.contains("write"), "{text}");
    assert!(!app.stored_pin(), "stored with the option off");
    std::fs::remove_dir(&blocked).unwrap();

    // Turned off with the key store locked: said, and done at the next start.
    assert_eq!(
        app.send("PUT", UNLOCK, &[], true, enable.clone()).await.0,
        200
    );
    app.restart_sweep().await;
    assert!(app.stored_pin(), "the option is on");
    app.store.broken.store(true, Relaxed);
    let (status, text) = app.send("PUT", UNLOCK, &[], true, disable).await;
    assert!(status == 500 && text.contains("pin_left"), "{text}");
    app.store.broken.store(false, Relaxed);
    app.restart_sweep().await;
    assert!(!app.stored_pin(), "not retried");

    // The same when its iPhone is removed.
    assert_eq!(app.send("PUT", UNLOCK, &[], true, enable).await.0, 200);
    app.store.broken.store(true, Relaxed);
    let answer = app.call("DELETE", "/api/devices/a1b2c3d4", &[], true).await;
    assert_eq!(answer, (200, json!({"ok": true, "pin_left": true})));
    app.store.broken.store(false, Relaxed);
    app.restart_sweep().await;
    assert!(!app.stored_pin(), "nobody else knows its id");
}

#[tokio::test]
async fn a_secret_approved_after_the_iphone_locked_is_not_typed() {
    let app = app().await;
    active(&app);
    let phone = lockable(&app);
    phone.locked.store(false, Relaxed);
    let enable = json!({"enabled": true, "pin": PIN}).to_string();
    assert_eq!(app.send("PUT", UNLOCK, &[], true, enable).await.0, 200);
    save(&app, "OTHER", "5678").await;
    let asked = typing_as_ai(&app, "OTHER");
    let id = until_pending(&app, true).await.unwrap();
    phone.locked.store(true, Relaxed);
    app.approvals.decide(&id, true);
    assert_eq!(code(&asked.await.unwrap()), said(409, "locked"));
    assert!(phone.typed.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_iphone_of_unknown_model_is_not_connected_rather_than_unsupported() {
    let app = app().await;
    app.set(State::Active { grace_until: None });
    app.registry.set_auto_unlock("a1b2c3d4", true).unwrap();
    let on = json!({"enabled": true}).to_string();
    let (status, text) = app.send("PUT", PROMPTS, &[], true, on).await;
    assert!(status == 503 && text.contains("not_connected"), "{text}");
}

#[tokio::test]
async fn the_statistics_have_sixty_points_for_each_period() {
    let app = app().await;
    active(&app);
    for (path, step) in [
        ("/api/devices/a1b2c3d4/stats?minutes=5", 5),
        ("/api/devices/a1b2c3d4/stats?minutes=30", 30),
        ("/api/devices/a1b2c3d4/stats?minutes=60", 60),
    ] {
        let (status, body) = app.call("GET", path, &[], true).await;
        assert_eq!((status, &body["step"]), (200, &json!(step)), "{path}");
        assert_eq!(body["points"].as_array().unwrap().len(), 60);
        assert_eq!(body["video"]["state"], "off");
    }
    for path in [
        "/api/devices/a1b2c3d4/stats",
        "/api/devices/a1b2c3d4/stats?minutes=6",
        "/api/devices/a1b2c3d4/stats?minutes=abc",
    ] {
        let (status, body) = app.call("GET", path, &[], true).await;
        assert_eq!((status, &body["code"]), (400, &json!("bad_minutes")));
    }
    let other = "/api/devices/00000000/stats?minutes=5";
    let (status, body) = app.call("GET", other, &[], true).await;
    assert_eq!((status, &body["code"]), (404, &json!("unknown_device")));
}

#[tokio::test]
async fn the_statistics_carry_no_name_address_or_secret() {
    let app = app().await;
    active(&app);
    assert_eq!(save(&app, "PIN", "739182").await.0, 200);
    app.device.set_name(Some("Private Name".into()));
    app.device.publish(Snapshot {
        viewer_token: Some("private-token".into()),
        detail: Some("private-host.invalid:49152 no responde".into()),
        ..Snapshot::stage("streaming")
    });
    // Over the network, so the Tailscale path of the host is looked up too.
    app.device.kept.stats().connected(Link::Network, 1);
    let path = "/api/devices/a1b2c3d4/stats?minutes=5";
    let (status, text) = app.send("GET", path, &[], true, String::new()).await;
    assert_eq!(status, 200);
    assert!(text.contains(r#""route":"network""#), "{text}");
    for private in ["private", "Private", "0000-A", "739182"] {
        assert!(!text.contains(private), "{private}: {text}");
    }
}

/// The open app on `/ws/decoder`, frame by frame: what a browser sends is masked,
/// here with zeros, which leaves it as it is.
struct Panel(tokio::net::TcpStream);

impl Panel {
    async fn open(app: &App, headers: &str) -> (u16, Panel) {
        let url = app.base.strip_prefix("http://").unwrap();
        let mut socket = tokio::net::TcpStream::connect(url).await.unwrap();
        let host = match headers.contains("Host: ") {
            true => String::new(),
            false => format!("Host: {url}\r\n"),
        };
        let upgrade = format!(
            "GET /ws/decoder HTTP/1.1\r\n{host}{headers}Connection: upgrade\r\n\
             Upgrade: websocket\r\nSec-WebSocket-Version: 13\r\n\
             Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
        );
        socket.write_all(upgrade.as_bytes()).await.unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            head.push(socket.read_u8().await.unwrap());
        }
        let status = std::str::from_utf8(&head[9..12]).unwrap().parse().unwrap();
        (status, Panel(socket))
    }

    /// Signed in and saying what it can decode.
    async fn connect(app: &App, hevc: bool) -> Panel {
        let (status, mut panel) = Panel::open(app, &format!("Cookie: iosrc_auth={KEY}\r\n")).await;
        assert_eq!(status, 101);
        let before = app.shared.decoders.count();
        panel
            .send(1, format!(r#"{{"hevc":{hevc}}}"#).as_bytes())
            .await;
        while app.shared.decoders.count() == before {
            sleep(Duration::from_millis(5)).await;
        }
        panel
    }

    /// The head of a frame that says it is `length` long.
    async fn head(&mut self, opcode: u8, length: usize) {
        let mut head = vec![0x80 | opcode, 0x80 | 127];
        head.extend((length as u64).to_be_bytes());
        head.extend([0; 4]);
        self.0.write_all(&head).await.unwrap();
    }

    async fn send(&mut self, opcode: u8, data: &[u8]) {
        self.head(opcode, data.len()).await;
        self.0.write_all(data).await.unwrap();
    }

    async fn answer(&mut self, id: u32, jpeg: &[u8]) {
        self.send(2, &[&id.to_be_bytes()[..], jpeg].concat()).await;
    }

    /// `None` once the agent closed it.
    async fn recv(&mut self) -> Option<(u8, Vec<u8>)> {
        let mut head = [0; 2];
        self.0.read_exact(&mut head).await.ok()?;
        let length = match head[1] {
            126 => self.0.read_u16().await.ok()?.into(),
            127 => self.0.read_u64().await.ok()?,
            short => short.into(),
        };
        let mut data = vec![0; usize::try_from(length).unwrap()];
        self.0.read_exact(&mut data).await.ok()?;
        Some((head[0] & 0x0f, data))
    }

    /// The id of the next picture to decode.
    async fn asked(&mut self) -> u32 {
        let (opcode, data) = self.recv().await.unwrap();
        assert_eq!(opcode, 2);
        u32::from_be_bytes(data[..4].try_into().unwrap())
    }
}

fn jpeg(width: u32, height: u32) -> Vec<u8> {
    let mut jpeg = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(width, height)
        .write_to(&mut jpeg, image::ImageFormat::Jpeg)
        .unwrap();
    jpeg.into_inner()
}

fn decode(app: &App) -> JoinHandle<anyhow::Result<Vec<u8>>> {
    let decoders = app.shared.decoders.clone();
    let picture = KeyPicture {
        codec: "hev1.1.6.L150.90".into(),
        annexb: vec![0, 0, 0, 1, 9].into(),
    };
    tokio::spawn(async move { decoders.jpeg(picture, Some((1170, 2532))).await })
}

#[tokio::test]
async fn only_the_panel_of_this_computer_opens_the_decoder_socket() {
    let app = app().await;
    let key = format!("Cookie: iosrc_auth={KEY}\r\n");
    // Without the key: closed with the code the panel knows.
    let (_, mut panel) = Panel::open(&app, "").await;
    assert_eq!(
        panel.recv().await.unwrap().1[..2],
        4401u16.to_be_bytes()[..]
    );
    for headers in [
        "Origin: http://127.0.0.1:3000\r\n",
        "X-Forwarded-For: 100.64.0.1\r\n",
        "Host: pc.tail.ts.net:8444\r\n",
    ] {
        let (status, _) = Panel::open(&app, &format!("{key}{headers}")).await;
        assert_eq!(status, 403, "{headers}");
    }
    assert_eq!(app.shared.decoders.any(), None);
    let _panel = Panel::connect(&app, false).await;
    assert_eq!(app.shared.decoders.any(), Some(false));
}

#[tokio::test]
async fn a_picture_goes_to_the_panel_and_comes_back_as_a_jpeg() {
    let app = app().await;
    assert!(decode(&app).await.unwrap().is_err(), "no decoder yet");
    let mut panel = Panel::connect(&app, true).await;
    let asked = decode(&app);
    let (opcode, data) = panel.recv().await.unwrap();
    let id = u32::from_be_bytes(data[..4].try_into().unwrap());
    assert_eq!(opcode, 2);
    let expected = [
        &1170u16.to_be_bytes()[..],
        &2532u16.to_be_bytes(),
        &[16],
        b"hev1.1.6.L150.90",
        &[0, 0, 0, 1, 9],
    ]
    .concat();
    assert_eq!(data[4..], expected);
    // Another id is ignored.
    panel.answer(id.wrapping_add(1), &jpeg(1, 1)).await;
    let picture = jpeg(1170, 2532);
    panel.answer(id, &picture).await;
    assert_eq!(asked.await.unwrap().unwrap(), picture);
    // And the socket goes on.
    let asked = decode(&app);
    let id = panel.asked().await;
    panel.answer(id, &picture).await;
    assert!(asked.await.unwrap().is_ok());
}

#[tokio::test]
async fn a_decoder_that_fails_is_closed() {
    let app = app().await;
    let answers: [Option<Vec<u8>>; 4] = [
        // It cannot.
        Some(Vec::new()),
        Some(b"\x89PNG\r\n\x1a\n".to_vec()),
        // Wider than any screen.
        Some(jpeg(8193, 1)),
        // Silence.
        None,
    ];
    for answer in answers {
        let mut panel = Panel::connect(&app, true).await;
        let asked = decode(&app);
        let id = panel.asked().await;
        if let Some(answer) = &answer {
            panel.answer(id, answer).await;
        }
        assert!(asked.await.unwrap().is_err(), "{answer:?}");
        assert_eq!(panel.recv().await, None);
        assert_eq!(app.shared.decoders.any(), None);
    }
    let mut panel = Panel::connect(&app, true).await;
    let asked = decode(&app);
    panel.asked().await;
    panel.head(2, 16 * 1024 * 1024 + 1).await;
    assert!(asked.await.unwrap().is_err(), "too large");
}

#[tokio::test]
async fn the_newest_decoder_is_used_and_the_other_once_it_goes() {
    let app = app().await;
    let mut old = Panel::connect(&app, false).await;
    let new = Panel::connect(&app, true).await;
    assert_eq!(app.shared.decoders.any(), Some(true));
    drop(new);
    while app.shared.decoders.any() != Some(false) {
        sleep(Duration::from_millis(5)).await;
    }
    let decoders = app.shared.decoders.clone();
    let picture = KeyPicture {
        codec: "avc1.640033".into(),
        annexb: vec![0].into(),
    };
    let asked = tokio::spawn(async move { decoders.jpeg(picture, None).await });
    let id = old.asked().await;
    old.answer(id, &jpeg(2, 2)).await;
    assert!(asked.await.unwrap().is_ok());
}
