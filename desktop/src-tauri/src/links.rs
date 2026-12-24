//! `target="_blank"` links of the panel: the webview opens no window for them on its own.

use std::process::{Command, Stdio};

use tauri::Url;

#[derive(Debug, PartialEq)]
pub enum Navigation {
    Stay,
    /// The panel's "update now".
    Update,
    Outside,
}

/// What a navigation of the page is.
pub fn route(url: &Url) -> Navigation {
    let stays = match url.scheme() {
        // The panel and the viewer (its port is a setting); `tauri.localhost` is the notice on Windows.
        "http" => matches!(url.host_str(), Some("127.0.0.1" | "tauri.localhost")),
        "tauri" | "about" | "blob" | "data" => true,
        "ares-connect" if url.host_str() == Some("update") => return Navigation::Update,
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
        let to = |url: &str| route(&url.parse().unwrap());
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
    fn only_https_leaves_the_app() {
        let allows = |url: &str| allowed(&url.parse().unwrap());
        assert!(allows("https://aresbot.app/plan"));
        assert!(!allows("http://127.0.0.1:8765/"));
        assert!(!allows("file:///etc/passwd"));
        assert!(!allows("ares-connect://update"));
    }
}
