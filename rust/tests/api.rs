//! The account gate of the panel API. Gated routes are only called while closed,
//! or when all they do is write a temporary file: nothing here reaches an iPhone.

use std::{path::PathBuf, sync::Arc};

use ios_viewer::{
    account::{Account, Settings, State, Status},
    agent::{
        api::{self, Api},
        state::Shared,
    },
};
use serde_json::{Value, json};

const KEY: &str = "the-access-key";

struct App {
    base: String,
    shared: Arc<Shared>,
    dir: PathBuf,
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

async fn app() -> App {
    let dir = std::env::temp_dir().join(format!("iosrc-api-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    // Ports nothing else uses, so that `remote/disable` finds nothing of ours.
    let config_path = dir.join("agent.json");
    std::fs::write(&config_path, r#"{"viewer_port":1}"#).unwrap();
    let account = Account::new(Settings {
        issuer: "http://127.0.0.1:9".into(),
        service: "http://127.0.0.1:9/v1".into(),
        keys: Vec::new(),
        path: dir.join("account.json"),
    });
    let shared = Arc::new(Shared::new());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let router = api::router(Arc::new(Api {
        shared: shared.clone(),
        account,
        open_browser: |_| {},
        config_path,
        key: KEY.into(),
        port,
        replay: true,
    }));
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    App {
        base: format!("http://127.0.0.1:{port}"),
        shared,
        dir,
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
        let url = format!("{}{path}", self.base);
        let body = match path {
            "/api/auth/login" => json!({ "key": KEY }),
            "/api/connection" => json!({"mode": "usb"}),
            _ => json!({}),
        }
        .to_string();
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
                _ => reply.body_mut().read_to_string().unwrap(),
            };
            (status, serde_json::from_str(&text).unwrap_or_default())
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

const GATED: [(&str, &str); 5] = [
    ("POST", "/api/activate"),
    ("POST", "/api/restart"),
    ("POST", "/api/pair-network"),
    ("POST", "/api/remote/enable"),
    ("PUT", "/api/connection"),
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
    assert_eq!(app.call("POST", "/api/activate", &[], false).await.0, 401);

    app.set(State::Active { grace_until: None });
    for (method, path) in [GATED[0], GATED[1], GATED[4]] {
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
        ("GET", "/api/connection"),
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
            ("POST", "/api/activate"),
            ("PUT", "/api/connection"),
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
        let (status, _) = app.call("POST", "/api/activate", headers, true).await;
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
