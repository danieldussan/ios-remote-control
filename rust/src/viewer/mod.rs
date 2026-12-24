//! The live screen and input of one iPhone, served to a browser on this machine.
//! One `Viewer` is one stream session: its listener and token live as long as it.

pub mod codec;
pub mod http;
pub mod session;
pub mod side;

use std::{sync::Arc, time::Duration};

use anyhow::Context;
use tokio::{
    net::TcpListener,
    sync::{mpsc, oneshot},
    task::JoinHandle,
    time::timeout,
};
use uuid::Uuid;

const CLOSE_TIMEOUT: Duration = Duration::from_millis(500);

pub struct Viewer {
    pub port: u16,
    pub token: String,
    pub hub: session::Hub,
    /// For input that does not come over HTTP.
    pub sender: mpsc::Sender<session::Request>,
    pub commands: mpsc::Receiver<session::Request>,
    pub asks: mpsc::Receiver<side::Ask>,
    closing: oneshot::Sender<()>,
    server: JoinHandle<()>,
}

/// 122 random bits from the system.
pub fn random_token() -> String {
    Uuid::new_v4().simple().to_string()
}

impl Viewer {
    /// Listens on `wanted`, or on a free port if it is taken: remote access only
    /// publishes the former.
    pub async fn bind(wanted: u16, link: &'static str) -> anyhow::Result<Viewer> {
        let listener = match TcpListener::bind(("127.0.0.1", wanted)).await {
            Ok(listener) => listener,
            Err(_) => TcpListener::bind(("127.0.0.1", 0))
                .await
                .context("cannot listen on 127.0.0.1")?,
        };
        let port = listener.local_addr()?.port();
        let token = random_token();
        let hub = session::Hub::new();
        let (command_sender, commands) = mpsc::channel(session::QUEUE);
        let (ask_sender, asks) = mpsc::channel(4);
        let router = http::router(Arc::new(http::App {
            token: token.clone(),
            link,
            hub: hub.clone(),
            commands: command_sender.clone(),
            asks: ask_sender,
        }));
        let (closing, closed) = oneshot::channel::<()>();
        let server = tokio::spawn(async move {
            let served = axum::serve(listener, router).with_graceful_shutdown(async {
                let _ = closed.await;
            });
            if let Err(error) = served.await {
                eprintln!("viewer server: {error}");
            }
        });
        Ok(Viewer {
            port,
            token,
            hub,
            sender: command_sender,
            commands,
            asks,
            closing,
            server,
        })
    }

    /// Ends the videos, refuses what is waiting and frees the port.
    pub async fn close(mut self) {
        self.hub.close();
        drop((self.commands, self.asks));
        let _ = self.closing.send(());
        if timeout(CLOSE_TIMEOUT, &mut self.server).await.is_err() {
            self.server.abort();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_sender_kept_after_close_fails_at_once() {
        let viewer = Viewer::bind(0, "replay").await.unwrap();
        let sender = viewer.sender.clone();
        let (done, answer) = oneshot::channel();
        let command = session::Command::Restart;
        assert!(sender.try_send(session::Request { command, done }).is_ok());
        viewer.close().await;
        assert!(answer.await.is_err());
        assert!(sender.is_closed());
    }

    /// The Python MCP posts its JSON without saying so. A browser always says
    /// where it comes from, and then the type is what stops another local page.
    #[tokio::test]
    async fn input_without_a_content_type_is_only_taken_from_outside_a_browser() {
        let mut viewer = Viewer::bind(0, "replay").await.unwrap();
        let url = format!("http://127.0.0.1:{}/touch", viewer.port);
        let cookie = format!("iosrc={}", viewer.token);
        let post = move |origin: Option<&'static str>| {
            let (url, cookie) = (url.clone(), cookie.clone());
            tokio::task::spawn_blocking(move || {
                let http: ureq::Agent = ureq::Agent::config_builder()
                    .proxy(None)
                    .http_status_as_error(false)
                    .build()
                    .into();
                let mut request = http
                    .post(url)
                    .header("Cookie", cookie)
                    .header("Content-Type", "application/x-www-form-urlencoded");
                if let Some(origin) = origin {
                    request = request.header("Origin", origin);
                }
                let answer = request.send(r#"{"type":"tap","x":1,"y":2}"#).unwrap();
                answer.status().as_u16()
            })
        };
        let phone = async {
            while let Some(request) = viewer.commands.recv().await {
                let _ = request.done.send(());
            }
        };
        let page = async {
            assert_eq!(post(None).await.unwrap(), 204);
            assert_eq!(post(Some("http://localhost:3000")).await.unwrap(), 415);
        };
        tokio::select! {
            () = page => {}
            () = phone => unreachable!("the viewer outlives the page"),
        }
    }
}
