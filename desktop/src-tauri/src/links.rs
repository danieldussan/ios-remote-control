//! `target="_blank"` links of the panel: the webview opens no window for them on its own.

use std::process::{Command, Stdio};

use serde_json::json;
use tauri::Url;

#[derive(Debug, PartialEq)]
pub enum Navigation {
    Stay,
    /// The panel's "update now".
    Update,
    /// The panel's "check for updates".
    Check,
    /// A decision about secrets: only the app window can give it.
    Secret(Order),
    /// Cancelled and nothing else.
    Ignore,
    Outside,
}

#[derive(Debug, PartialEq)]
pub enum Order {
    Decide {
        id: String,
        allow: bool,
    },
    Bypass(bool),
    /// For the window, not for the agent.
    Attention,
}

impl Order {
    /// The line the agent reads on its stdin.
    pub fn line(&self) -> Option<String> {
        let order = match self {
            Order::Decide { id, allow } => json!({"secret": "decide", "id": id, "allow": allow}),
            Order::Bypass(on) => json!({"secret": "bypass", "on": on}),
            Order::Attention => return None,
        };
        Some(format!("{order}\n"))
    }
}

/// `nonce` is what only our main frame knows.
fn order(url: &Url, nonce: &str) -> Option<Order> {
    if url.query() != Some(format!("k={nonce}").as_str()) || url.fragment().is_some() {
        return None;
    }
    let decide = |id: &str, allow| {
        let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        (id.len() == 32 && id.bytes().all(hex)).then(|| Order::Decide {
            id: id.to_owned(),
            allow,
        })
    };
    match url.path().split('/').collect::<Vec<_>>()[..] {
        ["", "allow", id] => decide(id, true),
        ["", "deny", id] => decide(id, false),
        ["", "bypass", "on"] => Some(Order::Bypass(true)),
        ["", "bypass", "off"] => Some(Order::Bypass(false)),
        ["", "attention"] => Some(Order::Attention),
        _ => None,
    }
}

/// What a navigation of the page is.
pub fn route(url: &Url, nonce: &str) -> Navigation {
    let stays = match url.scheme() {
        // The panel and the viewer (its port is a setting); `tauri.localhost` is the notice on Windows.
        "http" => matches!(url.host_str(), Some("127.0.0.1" | "tauri.localhost")),
        "tauri" | "about" | "blob" | "data" => true,
        "ares-connect" if url.host_str() == Some("update") => return Navigation::Update,
        "ares-connect" if url.as_str() == "ares-connect://check" => return Navigation::Check,
        "ares-connect" if url.host_str() == Some("secret") => {
            return order(url, nonce).map_or(Navigation::Ignore, Navigation::Secret)
        }
        _ => false,
    };
    if stays {
        Navigation::Stay
    } else {
        Navigation::Outside
    }
}

/// Hands the address to the system browser.
pub fn open_outside(url: &Url) {
    if !allowed(url) {
        return;
    }
    let (program, args): (&str, &[&str]) = if cfg!(target_os = "windows") {
        ("rundll32", &["url.dll,FileProtocolHandler"])
    } else if cfg!(target_os = "macos") {
        ("open", &[])
    } else {
        ("xdg-open", &[])
    };
    if let Err(error) = Command::new(program)
        .args(args)
        .arg(url.as_str())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        eprintln!("no se pudo abrir el navegador: {error}");
    }
}

/// The page decides the address, so only the web gets out.
fn allowed(url: &Url) -> bool {
    url.scheme() == "https"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_pages_stay_in_the_window() {
        let to = |url: &str| route(&url.parse().unwrap(), "n0");
        for url in [
            "http://127.0.0.1:8765/?key=x",
            "http://127.0.0.1:8766/?t=x",
            "tauri://localhost/index.html",
            "http://tauri.localhost/index.html",
            "about:blank",
        ] {
            assert_eq!(to(url), Navigation::Stay, "{url}");
        }
        assert_eq!(to("ares-connect://update"), Navigation::Update);
        for url in [
            "https://aresbot.app/plan",
            "http://example.com/",
            "http://127.0.0.1.example.com/",
            "file:///etc/passwd",
            "ares-connect://other",
        ] {
            assert_eq!(to(url), Navigation::Outside, "{url}");
        }
    }

    #[test]
    fn a_check_for_updates_needs_the_exact_address() {
        let to = |url: &str| route(&url.parse().unwrap(), "n0");
        assert_eq!(to("ares-connect://check"), Navigation::Check);
        for url in [
            "ares-connect://check/",
            "ares-connect://check/now",
            "ares-connect://check?k=n0",
            "ares-connect://check#x",
            "ares-connect://checks",
        ] {
            assert_ne!(to(url), Navigation::Check, "{url}");
        }
    }

    const ID: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn a_decision_needs_the_exact_address_and_the_nonce() {
        let to = |url: String| route(&url.parse().unwrap(), "n0");
        let secret = |rest: &str| to(format!("ares-connect://secret/{rest}"));
        let decide = |allow| {
            Navigation::Secret(Order::Decide {
                id: ID.into(),
                allow,
            })
        };
        assert_eq!(secret(&format!("allow/{ID}?k=n0")), decide(true));
        assert_eq!(secret(&format!("deny/{ID}?k=n0")), decide(false));
        for (rest, order) in [
            ("bypass/on?k=n0", Order::Bypass(true)),
            ("bypass/off?k=n0", Order::Bypass(false)),
            ("attention?k=n0", Order::Attention),
        ] {
            assert_eq!(secret(rest), Navigation::Secret(order), "{rest}");
        }
        for rest in [
            format!("allow/{ID}"),
            format!("allow/{ID}?k=n1"),
            format!("allow/{ID}?k=n0&x=1"),
            format!("allow/{ID}?k=n0#x"),
            format!("allow/{ID}/?k=n0"),
            format!("allow/{ID}/more?k=n0"),
            format!("allow/{}?k=n0", ID.to_uppercase()),
            format!("allow/{}?k=n0", &ID[1..]),
            format!("allow/{ID}%0a?k=n0"),
            "bypass/on/now?k=n0".into(),
            "bypass?k=n0".into(),
            "?k=n0".into(),
        ] {
            assert_eq!(secret(&rest), Navigation::Ignore, "{rest}");
        }
        assert_eq!(to("ares-connect://secret".into()), Navigation::Ignore);
    }

    #[test]
    fn an_order_is_one_line_of_json() {
        let decide = Order::Decide {
            id: ID.into(),
            allow: true,
        };
        let line = decide.line().unwrap();
        assert_eq!(line.matches('\n').count(), 1);
        assert!(line.ends_with('\n'));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&line).unwrap(),
            serde_json::json!({"secret": "decide", "id": ID, "allow": true})
        );
        assert_eq!(
            Order::Bypass(false).line().unwrap(),
            "{\"on\":false,\"secret\":\"bypass\"}\n"
        );
        assert_eq!(Order::Attention.line(), None);
    }

    #[test]
    fn only_https_leaves_the_app() {
        let allows = |url: &str| allowed(&url.parse().unwrap());
        assert!(allows("https://aresbot.app/plan"));
        assert!(!allows("http://127.0.0.1:8765/"));
        assert!(!allows("file:///etc/passwd"));
        assert!(!allows("ares-connect://update"));
    }
}
