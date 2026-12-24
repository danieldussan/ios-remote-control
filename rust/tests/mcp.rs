//! Runs the real binary over stdio. None of this reaches the iPhone.

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use ed25519_dalek::{Signer, SigningKey};
use serde_json::{Value, json};

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn lease() -> String {
    let claims = json!({"v":1,"org":"o","usr":"u","iat":now(),"exp":now() + 1000});
    let payload = B64.encode(claims.to_string());
    let signature = SigningKey::from_bytes(&[7; 32])
        .sign(format!("ares-connect-lease-v1\n{payload}").as_bytes());
    format!("{payload}.{}", B64.encode(signature.to_bytes()))
}

struct Server {
    home: PathBuf,
    child: Child,
    lines: std::io::Lines<BufReader<std::process::ChildStdout>>,
}

impl Server {
    fn start() -> (Server, Value) {
        Server::launch(false)
    }

    /// An empty home whose settings point at a closed port: a tool that got past
    /// the account would still not reach an iPhone.
    fn launch(signed_in: bool) -> (Server, Value) {
        Server::with_agent(signed_in, "http://127.0.0.1:9")
    }

    fn with_agent(signed_in: bool, agent: &str) -> (Server, Value) {
        let home = std::env::temp_dir().join(format!("iosrc-mcp-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&home).unwrap();
        let config = json!({"mode":"network","host":"127.0.0.1","port":9,"udid":"test-udid"});
        std::fs::write(home.join("agent.json"), config.to_string()).unwrap();
        if signed_in {
            let account = json!({"client_id":"c","access_token":"a","refresh_token":"r",
                "access_expires":now() + 3600,"lease":lease()});
            std::fs::write(home.join("account.json"), account.to_string()).unwrap();
        }
        let key = B64.encode(SigningKey::from_bytes(&[7; 32]).verifying_key().to_bytes());
        let mut child = Command::new(env!("CARGO_BIN_EXE_ares-connect-agent"))
            .arg("mcp")
            .env("IOSRC_CONFIG", home.join("agent.json"))
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .env("USBMUXD_SOCKET_ADDRESS", "127.0.0.1:9")
            .env("IOSRC_ACCOUNT_ISSUER", "http://127.0.0.1:9")
            .env("IOSRC_ACCOUNT_SERVICE", "http://127.0.0.1:9/v1")
            .env("IOSRC_LEASE_KEYS", key)
            .env("IOSRC_AGENT_URL", agent)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut server = Server { home, child, lines };
        let hello = server.request(
            "initialize",
            json!({"protocolVersion": "2025-06-18", "capabilities": {},
                   "clientInfo": {"name": "test", "version": "0"}}),
        );
        server.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        (server, hello)
    }

    fn send(&mut self, message: &Value) {
        writeln!(self.child.stdin.as_mut().unwrap(), "{message}").unwrap();
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.send(&json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}));
        let line = self.lines.next().expect("server closed").unwrap();
        serde_json::from_str::<Value>(&line).unwrap()["result"].clone()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

/// Only what a client acts on: schema noise such as `title` or `format` is ignored.
fn contract(tool: &Value) -> Value {
    let schema = &tool["inputSchema"];
    let properties: serde_json::Map<String, Value> = schema["properties"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, p)| {
            let mut kept = serde_json::Map::new();
            for field in ["type", "enum", "items"] {
                if let Some(value) = p.get(field) {
                    kept.insert(field.into(), value.clone());
                }
            }
            if let Some(default) = p.get("default") {
                // 0 and 0.0 are the same default.
                kept.insert("default".into(), json!(default.as_f64()));
            }
            (name.clone(), Value::Object(kept))
        })
        .collect();
    let mut required: Vec<&str> = schema["required"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    required.sort_unstable();
    json!({
        "name": tool["name"],
        "description": tool["description"],
        "readOnly": tool["annotations"]["readOnlyHint"].as_bool().unwrap_or(false),
        "properties": properties,
        "required": required,
    })
}

#[test]
fn tools_match_the_python_server() {
    let golden: Value = serde_json::from_str(include_str!("golden/tools.json")).unwrap();
    let (mut server, hello) = Server::start();
    assert_eq!(hello["instructions"], golden["instructions"]);
    assert_eq!(hello["serverInfo"]["name"], golden["serverName"]);

    let sorted = |tools: &Value| {
        let mut all: Vec<Value> = tools.as_array().unwrap().iter().map(contract).collect();
        all.sort_by_key(|t| t["name"].to_string());
        all
    };
    let ours = server.request("tools/list", json!({}));
    let (ours, theirs) = (sorted(&ours["tools"]), sorted(&golden["tools"]));
    assert_eq!(ours.len(), theirs.len());
    for (a, b) in ours.iter().zip(&theirs) {
        assert_eq!(a, b);
    }
}

#[test]
fn signed_out_every_tool_asks_to_sign_in() {
    let golden: Value = serde_json::from_str(include_str!("golden/tools.json")).unwrap();
    let calls = [
        ("screenshot", json!({})),
        ("tap", json!({"x": 1, "y": 1})),
        ("swipe", json!({"x1": 1, "y1": 1, "x2": 2, "y2": 2})),
        ("type_text", json!({"text": "a"})),
        ("press_key", json!({"key": "enter"})),
        ("press_button", json!({"button": "home"})),
        ("list_apps", json!({})),
        ("launch_app", json!({"bundle_id": "x"})),
        ("home_layout", json!({})),
        (
            "move_to_folder",
            json!({"folder": "f", "apps": ["a"], "page": 1}),
        ),
        ("list_secrets", json!({})),
        ("type_secret", json!({"name": "PIN"})),
    ];
    assert_eq!(calls.len(), golden["tools"].as_array().unwrap().len());
    let (mut server, _) = Server::start();
    for (name, arguments) in calls {
        let result = server.request("tools/call", json!({"name": name, "arguments": arguments}));
        assert_eq!(result["isError"], true, "{name}");
        assert_eq!(
            result["content"][0]["text"],
            "Ares Connect: inicia sesión en la app o ejecuta `ares-connect-agent login`.",
            "{name}"
        );
    }
}

// A release build ignores the `IOSRC_*` overrides: it would call the real servers.
#[cfg_attr(not(debug_assertions), ignore)]
#[test]
fn tap_without_a_screenshot_is_a_tool_error() {
    let (mut server, _) = Server::launch(true);
    let result = server.request(
        "tools/call",
        json!({"name": "tap", "arguments": {"x": 1, "y": 1}}),
    );
    assert_eq!(result["isError"], true);
    let text = result["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("toma una screenshot antes"), "{text}");
}

#[test]
fn the_process_ends_when_stdin_closes() {
    let (mut server, _) = Server::start();
    drop(server.child.stdin.take());
    let deadline = Instant::now() + Duration::from_secs(5);
    while server.child.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "still running");
        std::thread::sleep(Duration::from_millis(20));
    }
}

// The agent withdraws the request when this connection closes.
#[cfg_attr(not(debug_assertions), ignore)]
#[test]
fn cancelling_type_secret_closes_the_connection_to_the_app() {
    let app = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", app.local_addr().unwrap());
    let (mut server, _) = Server::with_agent(true, &url);
    std::fs::write(server.home.join("access.key"), "key").unwrap();
    server.send(&json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call",
        "params": {"name": "type_secret", "arguments": {"name": "PIN"}}}));
    let (mut request, _) = app.accept().unwrap();
    request
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut read = Vec::new();
    while !read.ends_with(br#"{"name":"PIN"}"#) {
        let mut part = [0; 256];
        let got = request.read(&mut part).unwrap();
        assert!(got > 0, "closed before the whole request");
        read.extend_from_slice(&part[..got]);
    }
    server.send(
        &json!({"jsonrpc": "2.0", "method": "notifications/cancelled",
        "params": {"requestId": 7}}),
    );
    let closed = request.read(&mut [0; 1]);
    assert!(matches!(closed, Ok(0)), "still open: {closed:?}");
}
