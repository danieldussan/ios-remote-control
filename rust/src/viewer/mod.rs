//! The live screen and input of one iPhone, served to a browser on this machine.
//! One `Viewer` is one stream session: its listener and token live as long as it.

pub mod codec;
pub mod decoder;
pub mod http;
pub mod key_picture;
pub mod level;
pub mod light;
pub mod private;
pub mod session;
pub mod side;

use std::{
    collections::HashMap,
    sync::{Arc, PoisonError, RwLock},
};

use std::time::Duration;

use anyhow::Context;
use tokio::{net::TcpListener, sync::mpsc, task::JoinHandle};
use uuid::Uuid;

/// The viewers open now, by device id.
pub(crate) type Apps = Arc<RwLock<HashMap<String, Arc<http::App>>>>;

/// The one listener behind every viewer.
pub struct Front {
    pub port: u16,
    apps: Apps,
    server: JoinHandle<()>,
}

/// One session's viewer: its token lives as long as it. Dropping it ends its
/// videos and refuses what is waiting.
pub struct Viewer {
    pub port: u16,
    pub token: String,
    pub hub: session::Hub,
    /// For input that does not come over HTTP.
    pub sender: mpsc::Sender<session::Request>,
    pub commands: mpsc::Receiver<session::Request>,
    pub asks: mpsc::Receiver<side::Ask>,
    /// For requests that do not come over HTTP.
    pub asker: mpsc::Sender<side::Ask>,
    id: String,
    apps: Apps,
}

/// 122 random bits from the system.
pub fn random_token() -> String {
    Uuid::new_v4().simple().to_string()
}

impl Front {
    /// Listens on `wanted`, or on a free port if it stays taken. Remote access only
    /// publishes the former, so it is waited for: an app just closed may still hold it.
    pub async fn bind(wanted: u16) -> anyhow::Result<Front> {
        let mut bound = TcpListener::bind(("127.0.0.1", wanted)).await;
        for _ in 0..20 {
            if bound.is_ok() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
            bound = TcpListener::bind(("127.0.0.1", wanted)).await;
        }
        let listener = match bound {
            Ok(listener) => listener,
            Err(_) => TcpListener::bind(("127.0.0.1", 0))
                .await
                .context("cannot listen on 127.0.0.1")?,
        };
        let port = listener.local_addr()?.port();
        let apps = Apps::default();
        let router = http::router(apps.clone());
        let server = tokio::spawn(async move {
            if let Err(error) = axum::serve(listener, router).await {
                eprintln!("viewer server: {error}");
            }
        });
        Ok(Front { port, apps, server })
    }

    pub fn open(&self, id: &str, link: &'static str, kept: session::Kept) -> Viewer {
        let token = random_token();
        let hub = session::Hub::with(kept);
        let (sender, commands) = mpsc::channel(session::QUEUE);
        let (ask_sender, asks) = mpsc::channel(4);
        let app = Arc::new(http::App {
            id: id.into(),
            token: token.clone(),
            link,
            hub: hub.clone(),
            commands: sender.clone(),
            asks: ask_sender.clone(),
        });
        let mut apps = self.apps.write().unwrap_or_else(PoisonError::into_inner);
        apps.insert(id.into(), app);
        Viewer {
            port: self.port,
            token,
            hub,
            sender,
            commands,
            asks,
            asker: ask_sender,
            id: id.into(),
            apps: self.apps.clone(),
        }
    }
}

impl Drop for Front {
    fn drop(&mut self) {
        self.server.abort();
    }
}

impl Viewer {
    pub fn url(&self) -> String {
        format!(
            "http://127.0.0.1:{}/d/{}/?t={}",
            self.port, self.id, self.token
        )
    }

    pub fn close(self) {}
}

impl Drop for Viewer {
    fn drop(&mut self) {
        let mut apps = self.apps.write().unwrap_or_else(PoisonError::into_inner);
        // A newer session of the same iPhone may have replaced it.
        if apps
            .get(&self.id)
            .is_some_and(|app| app.token == self.token)
        {
            apps.remove(&self.id);
        }
        drop(apps);
        self.hub.close();
    }
}

#[cfg(test)]
mod tests {
    use tokio::sync::oneshot;

    use super::*;

    const ID: &str = "a1b2c3d4";

    async fn viewer() -> (Front, Viewer) {
        let front = Front::bind(0).await.unwrap();
        let viewer = front.open(ID, "replay", session::Kept::default());
        (front, viewer)
    }

    /// Status of a request, and where it sends the browser.
    async fn call(
        port: u16,
        method: &'static str,
        path: String,
        headers: Vec<(&'static str, String)>,
        body: &'static str,
    ) -> (u16, Option<String>, Option<String>) {
        tokio::task::spawn_blocking(move || {
            let http: ureq::Agent = ureq::Agent::config_builder()
                .proxy(None)
                .http_status_as_error(false)
                .max_redirects(0)
                .build()
                .into();
            let mut request = ureq::http::Request::builder()
                .method(method)
                .uri(format!("http://127.0.0.1:{port}{path}"));
            for (name, value) in headers {
                request = request.header(name, value);
            }
            let answer = http.run(request.body(body).unwrap()).unwrap();
            let header = |name| {
                let value = answer.headers().get(name)?;
                Some(value.to_str().ok()?.to_owned())
            };
            (
                answer.status().as_u16(),
                header("location"),
                header("set-cookie"),
            )
        })
        .await
        .unwrap()
    }

    async fn get(port: u16, path: &str, cookie: &str) -> u16 {
        let headers = vec![("Cookie", cookie.to_owned())];
        call(port, "GET", path.into(), headers, "").await.0
    }

    #[tokio::test]
    async fn a_port_that_is_about_to_be_free_is_waited_for() {
        let holder = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let wanted = holder.local_addr().unwrap().port();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(600)).await;
            drop(holder);
        });
        assert_eq!(Front::bind(wanted).await.unwrap().port, wanted);
    }

    #[tokio::test]
    async fn each_token_opens_only_its_own_iphone() {
        let (front, a) = viewer().await;
        let b = front.open("e5f60718", "usb", session::Kept::default());
        let port = front.port;
        let (ca, cb) = (format!("iosrc={}", a.token), format!("iosrc={}", b.token));
        assert_eq!(get(port, "/d/a1b2c3d4/info", &ca).await, 200);
        assert_eq!(get(port, "/d/e5f60718/info", &ca).await, 401);
        assert_eq!(get(port, "/d/00000000/info", &ca).await, 401);
        assert_eq!(get(port, "/d/e5f60718/still", &ca).await, 401);
        // A 1.x cookie of `Path=/` may come along with the right one.
        let both = format!("iosrc=stale; {ca}; {cb}");
        assert_eq!(get(port, "/d/a1b2c3d4/info", &both).await, 200);
        assert_eq!(get(port, "/d/e5f60718/info", &both).await, 200);
        assert_eq!(get(port, "/d/e5f60718/", &cb).await, 200);
        // The 1.x paths at the root: the token says which iPhone.
        assert_eq!(get(port, "/info", &cb).await, 200);
        assert_eq!(get(port, "/info", "iosrc=stale").await, 401);
        for path in [
            format!("/?t={}", b.token),
            format!("/d/e5f60718/?t={}", b.token),
        ] {
            let (status, location, cookie) = call(port, "GET", path, Vec::new(), "").await;
            assert_eq!((status, location.as_deref()), (303, Some("/d/e5f60718/")));
            assert!(cookie.unwrap().contains("Path=/d/e5f60718/;"));
        }
        let wrong = format!("/d/a1b2c3d4/?t={}", b.token);
        assert_eq!(call(port, "GET", wrong, Vec::new(), "").await.0, 401);
        b.close();
        assert_eq!(get(port, "/info", &cb).await, 401);
        assert_eq!(get(port, "/info", &ca).await, 200);
    }

    #[tokio::test]
    async fn a_sender_kept_after_close_fails_at_once() {
        let (_front, viewer) = viewer().await;
        let sender = viewer.sender.clone();
        let (done, answer) = oneshot::channel();
        let command = session::Command::Restart;
        assert!(sender.try_send(session::Request { command, done }).is_ok());
        viewer.close();
        assert!(answer.await.is_err());
        assert!(sender.is_closed());
    }

    #[tokio::test]
    async fn a_page_that_goes_away_holds_nothing_down() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let front = Front::bind(0).await.unwrap();
        let dir = std::env::temp_dir().join(format!("iosrc-page-{}", Uuid::new_v4()));
        let mut viewer = front.open(ID, "replay", session::Kept::locked(dir.clone(), ID));
        let person = viewer.hub.person().clone();
        let cookie = format!("iosrc={}", viewer.token);
        tokio::spawn(async move {
            while let Some(request) = viewer.commands.recv().await {
                let _ = request.done.send(());
            }
        });
        let mut page = tokio::net::TcpStream::connect(("127.0.0.1", front.port))
            .await
            .unwrap();
        let watch = format!("GET /stream.bin HTTP/1.1\r\nHost: x\r\nCookie: {cookie}\r\n\r\n");
        page.write_all(watch.as_bytes()).await.unwrap();
        assert!(page.read(&mut [0; 64]).await.unwrap() > 0);
        let headers = vec![
            ("Cookie", cookie),
            ("Content-Type", "application/json".into()),
        ];
        let body = r#"{"type":"contact","x":1,"y":2}"#;
        let pressed = call(front.port, "POST", "/touch".into(), headers, body).await;
        assert_eq!(pressed.0, 204);
        assert!(person.held_down());
        drop(page);
        let gone = async {
            while person.held_down() {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(std::time::Duration::from_secs(5), gone)
            .await
            .unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The Python MCP posts its JSON without saying so. A browser always says
    /// where it comes from, and then the type is what stops another local page.
    #[tokio::test]
    async fn input_without_a_content_type_is_only_taken_from_outside_a_browser() {
        let (front, mut viewer) = viewer().await;
        let (port, cookie) = (front.port, format!("iosrc={}", viewer.token));
        let post = async |origin: Option<&'static str>| {
            let mut headers = vec![
                ("Cookie", cookie.clone()),
                ("Content-Type", "application/x-www-form-urlencoded".into()),
            ];
            headers.extend(origin.map(|origin| ("Origin", origin.to_owned())));
            let body = r#"{"type":"tap","x":1,"y":2}"#;
            call(port, "POST", "/touch".into(), headers, body).await.0
        };
        let phone = async {
            while let Some(request) = viewer.commands.recv().await {
                let _ = request.done.send(());
            }
        };
        let page = async {
            assert_eq!(post(None).await, 204);
            assert_eq!(post(Some("http://localhost:3000")).await, 415);
        };
        tokio::select! {
            () = page => {}
            () = phone => unreachable!("the viewer outlives the page"),
        }
    }
}
