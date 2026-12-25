//! Input routed through a fake app and viewer on one local port.

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use ios_viewer::phone::Phone;
use serde_json::{Value, json};

type Posts = Arc<Mutex<Vec<(String, Value)>>>;

type Heads = Arc<Mutex<Vec<String>>>;

fn fake_app(name: &str) -> (Phone, Posts) {
    let (dir, url, posts, _) = serve(name, None);
    (Phone::new(dir.join("agent.json"), url, "default"), posts)
}

/// `devices` makes it a 2.0 app; without it, a 1.x one.
fn serve(name: &str, devices: Option<Value>) -> (PathBuf, String, Posts, Heads) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let posts: Posts = Arc::default();
    let seen = posts.clone();
    let actors: Heads = Arc::default();
    let acted = actors.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut reader = BufReader::new(stream.unwrap());
            let mut head = Vec::new();
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line.trim().is_empty() {
                    break;
                }
                head.push(line.trim().to_owned());
            }
            let header = |name: &str| {
                head.iter()
                    .filter_map(|l| l.split_once(": "))
                    .find(|(k, _)| k.eq_ignore_ascii_case(name))
                    .map(|(_, v)| v.to_owned())
            };
            let mut request = head[0].split(' ');
            let (method, path) = (request.next().unwrap(), request.next().unwrap());
            let mut body = vec![0; header("content-length").map_or(0, |v| v.parse().unwrap())];
            reader.read_exact(&mut body).unwrap();
            let reply = if method == "GET" {
                assert_eq!(header("cookie").unwrap(), "iosrc_auth=the-key");
                let status = match &devices {
                    None => {
                        json!({"stage": "streaming", "viewer_port": port, "viewer_token": "tok"})
                    }
                    Some(devices) => {
                        let mut devices = devices.clone();
                        for device in devices.as_array_mut().unwrap() {
                            device["viewer_port"] = json!(port);
                            device["viewer_token"] = json!("tok");
                        }
                        json!({"stage": "multiple", "devices": devices})
                    }
                };
                status.to_string()
            } else {
                assert_eq!(header("cookie").unwrap(), "iosrc=tok");
                acted.lock().unwrap().extend(header("x-ares-actor"));
                seen.lock()
                    .unwrap()
                    .push((path.to_owned(), serde_json::from_slice(&body).unwrap()));
                "ok".to_owned()
            };
            write!(
                reader.get_mut(),
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{reply}",
                reply.len()
            )
            .unwrap();
        }
    });
    let dir: PathBuf = std::env::temp_dir().join(format!("iosrc-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("access.key"), "the-key\n").unwrap();
    (dir, format!("http://127.0.0.1:{port}"), posts, actors)
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

#[test]
fn tap_is_a_single_request_so_a_slow_link_cannot_stretch_it() {
    let (phone, posts) = fake_app("tap");
    runtime().block_on(phone.tap((10, 20))).unwrap();
    assert_eq!(
        *posts.lock().unwrap(),
        [("/touch".into(), json!({"type": "tap", "x": 10, "y": 20}))]
    );
}

#[test]
fn drag_holds_at_both_ends_before_releasing() {
    let (phone, posts) = fake_app("drag");
    let ms = Duration::from_millis;
    runtime()
        .block_on(phone.swipe((0, 0), (100, 200), ms(20), ms(10), ms(10)))
        .unwrap();
    let posts = posts.lock().unwrap();
    let start = json!({"type": "contact", "x": 0, "y": 0});
    assert_eq!((&posts[0].1, &posts[1].1), (&start, &start));
    assert_eq!(
        posts[posts.len() - 2].1,
        json!({"type": "contact", "x": 100, "y": 200})
    );
    assert_eq!(
        posts[posts.len() - 1].1,
        json!({"type": "release", "x": 100, "y": 200})
    );
    assert!(
        posts[..posts.len() - 1]
            .iter()
            .all(|(p, b)| p == "/touch" && b["type"] == "contact")
    );
}

// The viewer pastes what it receives: keys sent on top would write the text twice.
#[test]
fn text_is_sent_to_the_app_once_and_it_pastes_it() {
    let (phone, posts) = fake_app("text");
    runtime().block_on(phone.type_text("ñandú")).unwrap();
    assert_eq!(
        *posts.lock().unwrap(),
        [("/clipboard".into(), json!({"text": "ñandú"}))]
    );
}

#[test]
fn with_two_iphones_the_input_goes_to_the_one_asked_for_as_the_ai() {
    let devices = json!([
        {"id": "aaaaaaaa", "stage": "streaming"},
        {"id": "bbbbbbbb", "stage": "streaming"},
    ]);
    let (dir, url, posts, actors) = serve("two", Some(devices));
    let phone = Phone::new(dir.join("agent.json"), url, "bbbbbbbb");
    runtime().block_on(phone.tap((1, 2))).unwrap();
    assert_eq!(posts.lock().unwrap()[0].0, "/d/bbbbbbbb/touch");
    assert_eq!(*actors.lock().unwrap(), ["ai"]);
}

// A 1.x app ignores `device`: it would type on its own iPhone, whichever was asked for.
#[test]
fn with_two_iphones_no_secret_is_sent_to_a_1x_app() {
    let (dir, url, posts, _) = serve("old-secret", None);
    let config =
        json!({"devices": [{"id": "aaaaaaaa", "udid": "A"}, {"id": "bbbbbbbb", "udid": "B"}]});
    std::fs::write(dir.join("agent.json"), config.to_string()).unwrap();
    let phone = Phone::new(dir.join("agent.json"), url, "bbbbbbbb");
    let error = runtime().block_on(phone.type_secret("PIN")).unwrap_err();
    assert!(error.to_string().starts_with("actualiza la app"), "{error}");
    assert!(posts.lock().unwrap().is_empty());
}
