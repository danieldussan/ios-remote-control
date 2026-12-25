//! Secrets live in the app: it asks its owner and types them. Values never come here.

use std::time::Duration;

use anyhow::{anyhow, bail};
use serde_json::Value;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

use super::Phone;
use crate::config::Config;

const NO_APP: &str = "abre la app Ares Connect: ella guarda y escribe las claves";
const OLD_APP: &str = "actualiza la app Ares Connect: esta versión no sabe en qué iPhone escribir";
const LIST_WITHIN: Duration = Duration::from_secs(5);
/// Covers the approval, the key store and the typing.
const TYPE_WITHIN: Duration = Duration::from_secs(140);

impl Phone {
    /// Without a body it is a `GET`. Async down to the socket: dropping this closes the
    /// connection, which is how the app learns that nobody waits any more.
    async fn ask_app(
        &self,
        route: &str,
        body: Option<Value>,
        within: Duration,
    ) -> anyhow::Result<Value> {
        let key_path = self.config_path.with_file_name("access.key");
        let key = std::fs::read_to_string(key_path).map_err(|_| anyhow!(NO_APP))?;
        let host = self
            .agent_url
            .strip_prefix("http://")
            .ok_or_else(|| anyhow!(NO_APP))?;
        let host = host.trim_end_matches('/');
        let (method, body) = match body {
            Some(body) => ("POST", body.to_string()),
            None => ("GET", String::new()),
        };
        // What types is only called holding the iPhone's lock: the app must not take it again.
        let request = format!(
            "{method} {route} HTTP/1.1\r\nHost: {host}\r\nCookie: iosrc_auth={}\r\n\
             x-ares-actor: ai\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n{body}",
            key.trim(),
            body.len(),
        );
        // ponytail: enough for our own agent, which sends the whole body and closes.
        let exchange = async {
            let mut stream = TcpStream::connect(host).await?;
            stream.write_all(request.as_bytes()).await?;
            let mut reply = String::new();
            stream.read_to_string(&mut reply).await?;
            Ok::<_, std::io::Error>(reply)
        };
        let reply = timeout(within, exchange)
            .await
            .map_err(|_| anyhow!(NO_APP))?
            .map_err(|_| anyhow!(NO_APP))?;
        // An error status is an answer too: its `detail` is read.
        let (head, text) = reply
            .split_once("\r\n\r\n")
            .ok_or_else(|| anyhow!(NO_APP))?;
        let ok = head
            .split(' ')
            .nth(1)
            .is_some_and(|status| status.starts_with('2'));
        let answer: Value = serde_json::from_str(text).map_err(|_| anyhow!(NO_APP))?;
        if !ok {
            bail!("{}", answer["detail"].as_str().unwrap_or(NO_APP));
        }
        Ok(answer)
    }

    pub async fn secret_names(&self) -> anyhow::Result<Vec<String>> {
        let mut answer = self.ask_app("/api/secrets", None, LIST_WITHIN).await?;
        serde_json::from_value(answer["names"].take()).map_err(|_| anyhow!(NO_APP))
    }

    /// `true` when the value went through the pasteboard, so it may not have landed.
    pub async fn type_secret(&self, name: &str) -> anyhow::Result<bool> {
        // A 1.x app ignores `device` and would type on its own iPhone.
        if Config::read(&self.config_path)?.devices.len() > 1 {
            let status = self.ask_app("/api/status", None, LIST_WITHIN).await?;
            let knows = |devices: &Vec<Value>| devices.iter().any(|d| d["id"] == self.id.as_str());
            if !status["devices"].as_array().is_some_and(knows) {
                bail!(OLD_APP);
            }
        }
        let body = serde_json::json!({ "name": name, "device": self.id });
        self.ask_app("/api/secret/type", Some(body), TYPE_WITHIN)
            .await
            .map(|answer| answer["pasted"] == true)
    }
}
