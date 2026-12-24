//! Looks for a new version, tells the panel, and installs it when the panel asks.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Manager, WebviewWindow};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::agent::Agent;
use crate::links;

const RELEASES_PAGE: &str = "https://github.com/danieldussan/ares-connect-releases/releases/latest";
const FIRST_CHECK: Duration = Duration::from_secs(10);
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Default)]
pub struct Updates {
    found: Mutex<Option<Update>>,
    installing: AtomicBool,
}

/// `install` where the updater can replace the app; a `.deb` or a native install cannot.
fn mode(appimage: bool) -> &'static str {
    if cfg!(any(target_os = "windows", target_os = "macos")) || appimage {
        "install"
    } else {
        "manual"
    }
}

fn current_mode() -> &'static str {
    mode(std::env::var_os("APPIMAGE").is_some())
}

/// The script that hands the notice to the panel. JSON keeps the version from being code.
fn notice(version: &str, mode: &str) -> String {
    let update = serde_json::json!({ "version": version, "mode": mode });
    format!("window.__aresUpdate = {update}; dispatchEvent(new Event(\"ares:update\"))")
}

pub fn announce(window: &WebviewWindow) {
    let found = window.state::<Updates>();
    let found = found.found.lock().unwrap();
    if let Some(update) = found.as_ref() {
        if let Err(error) = window.eval(notice(&update.version, current_mode())) {
            eprintln!("actualización: {error}");
        }
    }
}

pub fn watch(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(FIRST_CHECK);
        loop {
            tauri::async_runtime::block_on(check(&app));
            std::thread::sleep(CHECK_EVERY);
        }
    });
}

async fn check(app: &AppHandle) {
    let found = match app.updater() {
        Ok(updater) => updater.check().await,
        Err(error) => Err(error),
    };
    match found {
        Ok(Some(update)) => {
            *app.state::<Updates>().found.lock().unwrap() = Some(update);
            if let Some(window) = app.get_webview_window("main") {
                announce(&window);
            }
        }
        Ok(None) => {}
        Err(error) => eprintln!("actualización: {error}"),
    }
}

/// The panel asked for it. Runs off the window's thread.
pub fn apply(app: AppHandle) {
    let updates = app.state::<Updates>();
    let Some(update) = updates.found.lock().unwrap().clone() else {
        return;
    };
    if current_mode() == "manual" {
        if let Ok(page) = RELEASES_PAGE.parse() {
            links::open_outside(&page);
        }
        return;
    }
    if updates.installing.swap(true, Ordering::SeqCst) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        if let Err(error) = install(&app, update).await {
            eprintln!("actualización: {error}");
        }
        app.state::<Updates>()
            .installing
            .store(false, Ordering::SeqCst);
    });
}

async fn install(app: &AppHandle, update: Update) -> tauri_plugin_updater::Result<()> {
    // Downloaded with the agent still up: a failed download changes nothing.
    let bytes = update.download(|_, _| {}, || {}).await?;
    let agent = app.state::<Agent>();
    let stopped = agent.stop();
    if let Err(error) = update.install(bytes) {
        if stopped {
            if let Err(start) = agent.start() {
                eprintln!("actualización: el agente no volvió a arrancar: {start}");
            }
        }
        return Err(error);
    }
    app.restart()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_replaceable_app_installs_by_itself() {
        assert_eq!(mode(true), "install");
        let bare = if cfg!(target_os = "linux") {
            "manual"
        } else {
            "install"
        };
        assert_eq!(mode(false), bare);
    }

    #[test]
    fn the_notice_cannot_break_out_of_its_string() {
        let script = notice("1.0\"};alert(1);//", "install");
        assert!(script.contains(r#""version":"1.0\"};alert(1);//""#));
    }
}
