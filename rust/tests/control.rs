//! Who acts on an iPhone: a person on the viewer page against an AI process.

use std::{
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command as Process, Stdio},
    time::Duration,
};

use ios_viewer::{
    turn::{self, Turn},
    viewer::{Front, Viewer, session},
};
use tokio::time::sleep;

const ID: &str = "a1b2c3d4";

/// Run by the tests below in another process: holds the lock until its stdin ends.
#[test]
fn child_holder() {
    let Some(dir) = std::env::var_os("HOLD_DIR") else {
        return;
    };
    let _turn = Turn::try_take(dir.as_ref(), ID).unwrap().unwrap();
    println!("held");
    let _ = std::io::stdin().read_line(&mut String::new());
    drop(_turn);
    // Before the harness writes to a pipe nobody reads any more.
    std::process::exit(0);
}

fn hold(dir: &Path) -> Child {
    let mut child = Process::new(std::env::current_exe().unwrap())
        .args(["child_holder", "--exact", "--nocapture"])
        .env("HOLD_DIR", dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    assert!(lines.any(|line| line.unwrap().ends_with("held")));
    child
}

fn let_go(mut child: Child) {
    let _ = child.stdin.take().unwrap().write_all(b"\n");
    child.wait().unwrap();
}

struct Page {
    dir: PathBuf,
    front: Front,
    cookie: String,
    kept: session::Kept,
    _viewer_hub: session::Hub,
}

impl Drop for Page {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A viewer whose iPhone answers everything.
fn page(front: Front) -> Page {
    let dir = std::env::temp_dir().join(format!("iosrc-control-{}", uuid::Uuid::new_v4()));
    let kept = session::Kept::locked(dir.clone(), ID);
    let mut viewer: Viewer = front.open(ID, "usb", kept.clone());
    let cookie = format!("iosrc={}", viewer.token);
    let hub = viewer.hub.clone();
    tokio::spawn(async move {
        while let Some(request) = viewer.commands.recv().await {
            let _ = request.done.send(());
        }
    });
    Page {
        dir,
        front,
        cookie,
        kept,
        _viewer_hub: hub,
    }
}

impl Page {
    async fn send(
        &self,
        method: &'static str,
        path: &str,
        body: &'static str,
        ai: bool,
    ) -> (u16, String) {
        let url = format!("http://127.0.0.1:{}/d/{ID}{path}", self.front.port);
        let cookie = self.cookie.clone();
        tokio::task::spawn_blocking(move || {
            let http: ureq::Agent = ureq::Agent::config_builder()
                .proxy(None)
                .http_status_as_error(false)
                .build()
                .into();
            let mut request = ureq::http::Request::builder()
                .method(method)
                .uri(url)
                .header("Cookie", cookie)
                .header("Content-Type", "application/json");
            if ai {
                request = request.header("x-ares-actor", "ai");
            }
            let mut reply = http.run(request.body(body).unwrap()).unwrap();
            let text = reply.body_mut().read_to_string().unwrap();
            (reply.status().as_u16(), text)
        })
        .await
        .unwrap()
    }

    async fn post(&self, path: &str, body: &'static str) -> u16 {
        self.send("POST", path, body, false).await.0
    }

    async fn info(&self) -> String {
        self.send("GET", "/info", "", false).await.1
    }
}

const TAP: &str = r#"{"type":"tap","x":1,"y":2}"#;

#[tokio::test]
async fn a_person_is_refused_while_an_ai_holds_the_iphone_but_can_always_release() {
    let page = page(Front::bind(0).await.unwrap());
    let ai = hold(&page.dir);
    for (path, body) in [
        ("/touch", TAP),
        ("/touch", r#"{"type":"contact","x":1,"y":2}"#),
        ("/key", r#"{"usages":[4]}"#),
        ("/button", r#"{"name":"home"}"#),
        ("/clipboard", r#"{"text":"hola"}"#),
    ] {
        let (status, text) = page.send("POST", path, body, false).await;
        assert_eq!(
            (status, text.as_str()),
            (423, r#"{"code":"ai_busy"}"#),
            "{path}"
        );
    }
    let release = r#"{"type":"release","x":1,"y":2}"#;
    assert_eq!(page.post("/touch", release).await, 204);
    assert_eq!(page.post("/key", r#"{"usages":[]}"#).await, 204);
    // The AI itself, which holds the lock.
    assert_eq!(page.send("POST", "/touch", TAP, true).await.0, 204);
    assert_eq!(
        page.info().await,
        r#"{"auto":false,"auto_unlock":false,"busy":"ai","level":"normal","link":"usb","unlock_failed":false}"#
    );
    let_go(ai);
    assert_eq!(
        page.info().await,
        r#"{"auto":false,"auto_unlock":false,"busy":null,"level":"normal","link":"usb","unlock_failed":false}"#
    );
}

#[tokio::test]
async fn input_takes_the_iphone_until_5_seconds_after_the_last_one() {
    let page = page(Front::bind(0).await.unwrap());
    assert_eq!(page.post("/touch", TAP).await, 204);
    assert!(Turn::try_take(&page.dir, ID).unwrap().is_none());
    assert_eq!(
        page.info().await,
        r#"{"auto":false,"auto_unlock":false,"busy":"person","level":"normal","link":"usb","unlock_failed":false}"#
    );
    assert!(
        !turn::person_in_control(&page.dir, ID),
        "only `take` says so"
    );
    sleep(Duration::from_millis(5300)).await;
    assert!(Turn::try_take(&page.dir, ID).unwrap().is_some());
}

#[tokio::test]
async fn take_waits_for_the_holder_and_later_input_renews_it() {
    let page = page(Front::bind(0).await.unwrap());
    let ai = hold(&page.dir);
    let release = async {
        sleep(Duration::from_millis(500)).await;
        // The AI is told first: it lets go on its own.
        assert!(turn::person_in_control(&page.dir, ID));
        let_go(ai);
    };
    let (status, ()) = tokio::join!(page.post("/take", "{}"), release);
    assert_eq!(status, 204);
    assert!(Turn::try_take(&page.dir, ID).unwrap().is_none());
    assert!(page.kept.person().in_control());
    let first = turn::person_until(&page.dir, ID);
    assert!(first > turn::now_ms() + 55_000);
    assert_eq!(page.post("/touch", TAP).await, 204);
    assert_eq!(
        turn::person_until(&page.dir, ID),
        first,
        "more than 30 s left"
    );
}

#[tokio::test]
async fn take_gives_up_after_10_seconds() {
    let page = page(Front::bind(0).await.unwrap());
    let ai = hold(&page.dir);
    assert_eq!(page.post("/take", "{}").await, 503);
    let_go(ai);
}
