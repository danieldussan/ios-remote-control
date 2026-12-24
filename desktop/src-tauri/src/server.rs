//! Who answers on the agent's port, and the key to sign in to it.

use std::{
    ffi::OsString,
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    path::PathBuf,
    time::Duration,
};

pub const AGENT_ADDR: &str = "127.0.0.1:8765";

pub fn up() -> bool {
    connect().is_ok()
}

fn connect() -> std::io::Result<TcpStream> {
    let addr: SocketAddr = AGENT_ADDR.parse().unwrap();
    TcpStream::connect_timeout(&addr, Duration::from_millis(300))
}

/// Whether the one listening is the agent of this very version.
pub fn is_ours() -> bool {
    ask_version().is_ok_and(|response| same_agent(&response, env!("CARGO_PKG_VERSION")))
}

fn ask_version() -> std::io::Result<Vec<u8>> {
    let mut stream = connect()?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    // HTTP/1.0: the answer ends when the connection does.
    write!(
        stream,
        "GET /api/version HTTP/1.0\r\nHost: {AGENT_ADDR}\r\n\r\n"
    )?;
    let mut response = Vec::new();
    stream.take(64 * 1024).read_to_end(&mut response)?;
    Ok(response)
}

fn same_agent(response: &[u8], version: &str) -> bool {
    let response = String::from_utf8_lossy(response);
    let Some((head, body)) = response.split_once("\r\n\r\n") else {
        return false;
    };
    let ok = head.split_whitespace().nth(1) == Some("200");
    let said: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    ok && said["name"] == "ares-connect" && said["version"] == version
}

/// Same path as the agent's `config.access_key_path()`; the agent creates the key.
pub fn access_key() -> Option<String> {
    let path = key_path(|name| std::env::var_os(name));
    let key = std::fs::read_to_string(path).ok()?.trim().to_string();
    Some(key).filter(|key| !key.is_empty())
}

fn key_path(env: impl Fn(&str) -> Option<OsString>) -> PathBuf {
    let env = |name| env(name).filter(|value| !value.is_empty());
    if let Some(config) = env("IOSRC_CONFIG") {
        return PathBuf::from(config).with_file_name("access.key");
    }
    env("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = env("HOME").or_else(|| env("USERPROFILE"));
            PathBuf::from(home.unwrap_or_default()).join(".config")
        })
        .join("ares-connect")
        .join("access.key")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(status: &str, body: &str) -> Vec<u8> {
        format!("HTTP/1.0 {status}\r\ncontent-type: application/json\r\n\r\n{body}").into_bytes()
    }

    #[test]
    fn only_the_same_name_and_version_is_ours() {
        let body = r#"{"name":"ares-connect","version":"1.0.0"}"#;
        assert!(same_agent(&reply("200 OK", body), "1.0.0"));
        assert!(!same_agent(&reply("200 OK", body), "1.0.1"));
        assert!(!same_agent(&reply("404 Not Found", body), "1.0.0"));
        let other = r#"{"name":"other","version":"1.0.0"}"#;
        assert!(!same_agent(&reply("200 OK", other), "1.0.0"));
        assert!(!same_agent(&reply("200 OK", "<html>"), "1.0.0"));
        assert!(!same_agent(b"", "1.0.0"));
    }

    #[test]
    fn the_key_sits_next_to_the_agent_settings() {
        let of = |vars: &[(&str, &str)]| {
            key_path(|name| {
                vars.iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, v)| OsString::from(v))
            })
        };
        assert_eq!(
            of(&[("IOSRC_CONFIG", "/x/agent.json"), ("HOME", "/h")]),
            PathBuf::from("/x/access.key")
        );
        assert_eq!(
            of(&[("IOSRC_CONFIG", ""), ("XDG_CONFIG_HOME", "/c")]),
            PathBuf::from("/c/ares-connect/access.key")
        );
        assert_eq!(
            of(&[("XDG_CONFIG_HOME", ""), ("HOME", "/h")]),
            PathBuf::from("/h/.config/ares-connect/access.key")
        );
        assert_eq!(
            of(&[("USERPROFILE", "/u")]),
            PathBuf::from("/u/.config/ares-connect/access.key")
        );
    }
}
