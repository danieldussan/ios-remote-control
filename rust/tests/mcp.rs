//! Runs the real binary over stdio. None of this reaches the iPhone.

use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use serde_json::{Value, json};

struct Server {
    child: Child,
    lines: std::io::Lines<BufReader<std::process::ChildStdout>>,
}

impl Server {
    fn start() -> (Server, Value) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_ios-agent"))
            .arg("mcp")
            .env("IOSRC_CONFIG", "/nonexistent/agent.json")
            .env("IOSRC_AGENT_URL", "http://127.0.0.1:9")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut server = Server { child, lines };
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
fn tap_without_a_screenshot_is_a_tool_error() {
    let (mut server, _) = Server::start();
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
