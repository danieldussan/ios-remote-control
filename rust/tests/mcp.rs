//! Runs the real binary over stdio. None of this reaches the iPhone.

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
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

/// Two registered iPhones with the same name, and one with its own.
const SEVERAL: &str = r#"{"devices":[
    {"id":"aaaaaaaa","udid":"test-udid","name":"Ana"},
    {"id":"bbbbbbbb","udid":"test-udid-b","name":"Beto"},
    {"id":"cccccccc","udid":"test-udid-c","name":"ana"}]}"#;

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
        Server::spawn(home, signed_in, agent)
    }

    fn spawn(home: PathBuf, signed_in: bool, agent: &str) -> (Server, Value) {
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

    /// Whether it failed, and the text of the answer.
    fn call(&mut self, name: &str, arguments: Value) -> (bool, String) {
        let result = self.request("tools/call", json!({"name": name, "arguments": arguments}));
        let text = result["content"][0]["text"].as_str().unwrap_or_default();
        (result["isError"] == true, text.to_owned())
    }

    /// Settings with several iPhones, read by every call.
    fn several(&self) {
        std::fs::write(self.home.join("agent.json"), SEVERAL).unwrap();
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
        ("complete_passcode", json!({})),
        ("list_devices", json!({})),
    ];
    assert_eq!(calls.len(), golden["tools"].as_array().unwrap().len());
    let (mut server, _) = Server::start();
    // Even with no way to tell which iPhone.
    server.several();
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
    // First it asks which iPhones the app has: a 1.x answer.
    let (mut status, _) = app.accept().unwrap();
    assert!(status.read(&mut [0; 1024]).unwrap() > 0);
    status
        .write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{\"stage\":\"streaming\"}")
        .unwrap();
    drop(status);
    let (mut request, _) = app.accept().unwrap();
    request
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut read = Vec::new();
    while !read.ends_with(br#"{"device":"default","name":"PIN"}"#) {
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

#[cfg_attr(not(debug_assertions), ignore)]
#[test]
fn with_several_iphones_none_is_guessed() {
    let (mut server, _) = Server::launch(true);
    server.several();
    let (failed, text) = server.call("press_button", json!({"button": "home"}));
    assert!(failed);
    for named in ["Ana (aaaaaaaa)", "Beto (bbbbbbbb)", "ana (cccccccc)"] {
        assert!(text.contains(named), "{text}");
    }
    let (failed, text) = server.call("list_apps", json!({"device": "Carla"}));
    assert!(failed && text.contains("no hay ningún iPhone"), "{text}");
    let (failed, text) = server.call("list_apps", json!({"device": "ANA"}));
    assert!(failed && text.contains("varios iPhone se llaman"), "{text}");
    assert!(!text.contains("bbbbbbbb"), "{text}");
}

#[cfg_attr(not(debug_assertions), ignore)]
#[test]
fn an_iphone_the_app_does_not_list_is_refused() {
    let app = FakeApp::start();
    let (mut server, _) = Server::with_agent(true, &app.url);
    std::fs::write(server.home.join("access.key"), "key").unwrap();
    let config = json!({"devices":[{"id":"dddddddd","udid":"test-udid"}]});
    std::fs::write(server.home.join("agent.json"), config.to_string()).unwrap();
    let (failed, text) = server.call("press_button", json!({"button": "home"}));
    assert!(failed && text.contains("la app no tiene"), "{text}");
    assert!(app.posts().is_empty());
}

#[cfg_attr(not(debug_assertions), ignore)]
#[test]
fn coordinates_belong_to_the_screenshot_of_that_iphone() {
    let app = FakeApp::start();
    let (mut server, _) = Server::with_agent(true, &app.url);
    server.several();
    let (failed, text) = server.call("tap", json!({"x": 1, "y": 1, "device": "beto"}));
    assert!(
        failed && text.contains("toma una screenshot antes"),
        "{text}"
    );
    assert!(app.posts().is_empty());
}

#[cfg_attr(not(debug_assertions), ignore)]
#[test]
fn list_devices_says_who_is_connected_and_busy() {
    let app = FakeApp::start();
    let (mut server, _) = Server::with_agent(true, &app.url);
    server.several();
    // Without the key the app cannot be asked, as when it is closed.
    let (_, text) = server.call("list_devices", json!({}));
    let listed: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        listed[0],
        json!({"id": "aaaaaaaa", "name": "Ana", "kind": null, "connected": null, "busy": null, "locked": null})
    );
    std::fs::write(server.home.join("access.key"), "key").unwrap();
    let (_, text) = server.call("list_devices", json!({}));
    let listed: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        listed[0],
        json!({"id": "aaaaaaaa", "name": "Ana", "kind": null, "connected": true, "busy": "person", "locked": null})
    );
    assert_eq!(listed[2]["connected"], false);
    assert!(!text.contains("test-udid"), "{text}");
}

#[cfg_attr(not(debug_assertions), ignore)]
#[test]
fn two_assistants_take_turns_on_one_iphone_but_not_on_two() {
    let app = FakeApp::start();
    let (mut first, _) = Server::with_agent(true, &app.url);
    first.several();
    std::fs::write(first.home.join("access.key"), "key").unwrap();
    let (mut second, _) = Server::spawn(first.home.clone(), true, &app.url);
    let home = |device| json!({"button": "home", "device": device});
    let (failed, text) = first.call("press_button", home("aaaaaaaa"));
    assert!(!failed, "{text}");
    let (failed, text) = second.call("press_button", home("aaaaaaaa"));
    assert!(failed);
    assert_eq!(
        text,
        "otro asistente o la persona está usando Ana; inténtalo más tarde o usa otro iPhone"
    );
    let (failed, text) = second.call("press_button", home("bbbbbbbb"));
    assert!(!failed, "{text}");
    assert_eq!(app.posts(), ["/d/aaaaaaaa/button", "/d/bbbbbbbb/button"]);

    // A person takes control.
    let until = (now() + 60) * 1000;
    std::fs::write(first.home.join("locks/aaaaaaaa.person"), until.to_string()).unwrap();
    let (failed, text) = first.call("press_button", home("aaaaaaaa"));
    assert!(failed);
    assert_eq!(
        text,
        "la persona tomó el control de Ana; no sigas hasta que te lo pida"
    );
}

#[cfg_attr(not(debug_assertions), ignore)]
#[test]
fn a_locked_iphone_is_unlocked_before_acting_only_where_that_is_safe() {
    let app = FakeApp::start();
    let (mut server, _) = Server::with_agent(true, &app.url);
    std::fs::write(server.home.join("access.key"), "key").unwrap();
    let config = json!({"devices":[
        {"id":"aaaaaaaa","udid":"test-udid","auto_unlock":true},
        {"id":"bbbbbbbb","udid":"test-udid-b","auto_unlock":true}]});
    std::fs::write(server.home.join("agent.json"), config.to_string()).unwrap();
    let a = |mut arguments: Value| {
        arguments["device"] = "aaaaaaaa".into();
        arguments
    };
    let (failed, text) = server.call("press_button", a(json!({"button": "lock"})));
    assert!(!failed, "{text}");
    // It was locked: what was asked for belonged to the lock screen.
    let (failed, text) = server.call("type_text", a(json!({"text": "hola"})));
    assert!(failed && text.contains("no se hizo la acción"), "{text}");
    // Just confirmed unlocked: not asked again.
    let (failed, text) = server.call("press_key", a(json!({"key": "enter"})));
    assert!(!failed, "{text}");
    // `lock` forgets that; `home` goes on after unlocking.
    server.call("press_button", a(json!({"button": "lock"})));
    let (failed, text) = server.call("press_button", a(json!({"button": "home"})));
    assert!(!failed, "{text}");
    let route = |route: &str| format!("/d/aaaaaaaa/{route}");
    let unlock = "/api/devices/aaaaaaaa/unlock".to_string();
    let posts = app.posts();
    assert_eq!(posts[..2], [route("button"), unlock.clone()]);
    let after = &posts[posts.len() - 3..];
    assert_eq!(after, [route("button"), unlock, route("button")]);
    assert!(!posts.contains(&route("clipboard")));

    // A refusal stops the tool.
    let sent = app.posts().len();
    let (failed, text) = server.call(
        "press_button",
        json!({"button": "home", "device": "bbbbbbbb"}),
    );
    assert!(failed && text.contains("está bloqueado"), "{text}");
    assert_eq!(app.posts()[sent..], ["/api/devices/bbbbbbbb/unlock"]);
}

#[cfg_attr(not(debug_assertions), ignore)]
#[test]
fn complete_passcode_asks_the_app_and_passes_its_refusal_on() {
    let app = FakeApp::start();
    let (mut server, _) = Server::with_agent(true, &app.url);
    std::fs::write(server.home.join("access.key"), "key").unwrap();
    let config = json!({"devices":[
        {"id":"aaaaaaaa","udid":"test-udid"},
        {"id":"cccccccc","udid":"test-udid-c"}]});
    std::fs::write(server.home.join("agent.json"), config.to_string()).unwrap();
    let (failed, text) = server.call("complete_passcode", json!({"device": "aaaaaaaa"}));
    assert!(!failed && text.contains("captura"), "{text}");
    assert_eq!(app.posts(), ["/api/devices/aaaaaaaa/prompt"]);
    let (failed, text) = server.call("complete_passcode", json!({"device": "cccccccc"}));
    assert!(failed && text.contains("está desactivada"), "{text}");
}

/// A 2.0 app streaming the first two iPhones of `SEVERAL`.
struct FakeApp {
    url: String,
    posts: Arc<Mutex<Vec<String>>>,
}

impl FakeApp {
    fn start() -> FakeApp {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let posts: Arc<Mutex<Vec<String>>> = Arc::default();
        let seen = posts.clone();
        std::thread::spawn(move || {
            let device = |id, stage, busy| {
                json!({"id": id, "stage": stage, "busy": busy,
                       "viewer_port": port, "viewer_token": "tok"})
            };
            let status = json!({"stage": "multiple", "devices": [
                device("aaaaaaaa", "streaming", Some("person")),
                device("bbbbbbbb", "streaming", None),
                device("cccccccc", "no_device", None),
            ]})
            .to_string();
            for stream in listener.incoming() {
                let mut reader = BufReader::new(stream.unwrap());
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    let lower = line.to_ascii_lowercase();
                    if let Some(value) = lower.strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                }
                reader.read_exact(&mut vec![0; length]).unwrap();
                let (method, rest) = first.split_once(' ').unwrap();
                let mut code = 200;
                let reply = if method == "GET" {
                    status.as_str()
                } else {
                    let path = rest.split(' ').next().unwrap().to_owned();
                    let reply = match path.as_str() {
                        "/api/devices/aaaaaaaa/unlock" => r#"{"was_locked":true}"#,
                        "/api/devices/aaaaaaaa/prompt" => r#"{"completed":true}"#,
                        "/api/devices/cccccccc/prompt" => {
                            code = 409;
                            r#"{"code":"prompts_off","detail":"está desactivada"}"#
                        }
                        "/api/devices/bbbbbbbb/unlock" => {
                            code = 409;
                            r#"{"code":"locked","detail":"está bloqueado"}"#
                        }
                        _ => "",
                    };
                    seen.lock().unwrap().push(path);
                    reply
                };
                write!(
                    reader.get_mut(),
                    "HTTP/1.1 {code} X\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{reply}",
                    reply.len()
                )
                .unwrap();
            }
        });
        FakeApp {
            url: format!("http://127.0.0.1:{port}"),
            posts,
        }
    }

    fn posts(&self) -> Vec<String> {
        self.posts.lock().unwrap().clone()
    }
}
