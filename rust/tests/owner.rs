//! Runs `serve` itself. Linux only: elsewhere the bypass line would write the key
//! store of whoever runs the tests. No secret is saved or read.
#![cfg(target_os = "linux")]

use std::{
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use serde_json::Value;

struct Agent {
    child: Child,
    base: String,
    home: PathBuf,
}

impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

fn serve(owned: bool) -> Agent {
    let home = std::env::temp_dir().join(format!("iosrc-owner-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&home).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_ares-connect-agent"));
    command
        .args(["serve", "--port", "0"])
        .env("IOSRC_CONFIG", home.join("agent.json"))
        .env("HOME", &home)
        // No session bus: the key store cannot be reached.
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
        .env("USBMUXD_SOCKET_ADDRESS", "127.0.0.1:9")
        .env("IOSRC_ACCOUNT_ISSUER", "http://127.0.0.1:9")
        .env("IOSRC_ACCOUNT_SERVICE", "http://127.0.0.1:9/v1")
        .env_remove("IOSRC_EXIT_ON_STDIN_EOF")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    if owned {
        command.env("IOSRC_EXIT_ON_STDIN_EOF", "1");
    }
    let mut child = command.spawn().unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let base = line.split_whitespace().last().unwrap().to_string();
    Agent { child, base, home }
}

impl Agent {
    fn secrets(&self) -> Value {
        let key = std::fs::read_to_string(self.home.join("access.key")).unwrap();
        let agent: ureq::Agent = ureq::Agent::config_builder().proxy(None).build().into();
        let body = agent
            .get(format!("{}/api/status", self.base))
            .header("Cookie", format!("iosrc_auth={key}"))
            .call()
            .unwrap()
            .body_mut()
            .read_to_string()
            .unwrap();
        serde_json::from_str::<Value>(&body).unwrap()["secrets"].clone()
    }

    fn say(&mut self, line: &str) {
        writeln!(self.child.stdin.as_mut().unwrap(), "{line}").unwrap();
    }
}

const BYPASS: &str = r#"{"secret":"bypass","on":true}"#;

#[test]
fn only_the_app_that_holds_stdin_can_turn_the_bypass_on() {
    let mut owned = serve(true);
    assert_eq!(owned.secrets()["owner"], true);
    assert_eq!(owned.secrets()["bypass"], false);
    let mut other = serve(false);
    other.say(BYPASS);
    owned.say(BYPASS);
    let deadline = Instant::now() + Duration::from_secs(5);
    while owned.secrets()["bypass"] != true {
        assert!(Instant::now() < deadline, "not heard");
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(other.secrets()["owner"], false);
    assert_eq!(other.secrets()["bypass"], false);

    drop(owned.child.stdin.take());
    while owned.child.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "still running");
        std::thread::sleep(Duration::from_millis(20));
    }
}
