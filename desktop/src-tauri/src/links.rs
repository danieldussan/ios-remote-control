//! `target="_blank"` links of the panel: the webview opens no window for them on its own.

use std::process::{Command, Stdio};

use tauri::Url;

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
    fn only_https_leaves_the_app() {
        let allows = |url: &str| allowed(&url.parse().unwrap());
        assert!(allows("https://aresbot.app/plan"));
        assert!(!allows("http://127.0.0.1:8765/"));
        assert!(!allows("file:///etc/passwd"));
        assert!(!allows("ares-connect://update"));
    }
}
