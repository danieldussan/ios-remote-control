//! Looks for a new version, tells the panel, and installs it when the panel asks.

use std::ffi::OsString;
use std::path::Path;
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
    checking: AtomicBool,
}

/// `install` where the updater can replace the app; a `.deb` or a native install cannot.
fn mode(appimage: bool) -> &'static str {
    if cfg!(any(target_os = "windows", target_os = "macos")) || appimage {
        "install"
    } else {
        "manual"
    }
}

/// Child processes inherit `APPIMAGE`: started from an editor that is an AppImage, it names the
/// editor, and the updater would write over it. Ours only if we run from inside its mount.
fn own_appimage(appimage: Option<OsString>, appdir: Option<OsString>, exe: &Path) -> bool {
    appimage.is_some()
        && appdir.is_some_and(|dir| !dir.is_empty() && exe.starts_with(Path::new(&dir)))
}

fn current_mode() -> &'static str {
    let var = std::env::var_os;
    mode(
        std::env::current_exe().is_ok_and(|exe| own_appimage(var("APPIMAGE"), var("APPDIR"), &exe)),
    )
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

/// What the panel's button waits for. Never more than one at a time.
pub fn check_now(app: AppHandle) {
    if app.state::<Updates>().checking.swap(true, Ordering::SeqCst) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let ok = check(&app).await;
        app.state::<Updates>()
            .checking
            .store(false, Ordering::SeqCst);
        if let Some(window) = app.get_webview_window("main") {
            if let Err(error) = window.eval(checked(ok)) {
                eprintln!("actualización: {error}");
            }
        }
    });
}

fn checked(ok: bool) -> String {
    let result = if ok { "ok" } else { "error" };
    format!("dispatchEvent(new CustomEvent(\"ares:update-checked\", {{ detail: \"{result}\" }}))")
}

/// False when it could not find out.
async fn check(app: &AppHandle) -> bool {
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
            true
        }
        Ok(None) => true,
        Err(error) => {
            eprintln!("actualización: {error}");
            false
        }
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
    replace(
        || agent.stop(),
        || update.install(bytes),
        || {
            if let Err(error) = agent.start() {
                eprintln!("actualización: el agente no volvió a arrancar: {error}");
            }
        },
    )?;
    app.restart()
}

/// The agent's file must be free while it is replaced, and come back if the replacing fails.
fn replace<E>(
    stop: impl FnOnce() -> bool,
    install: impl FnOnce() -> Result<(), E>,
    start: impl FnOnce(),
) -> Result<(), E> {
    let stopped = stop();
    let installed = install();
    if installed.is_err() && stopped {
        start();
    }
    installed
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
    fn an_appimage_of_someone_else_is_never_ours() {
        let exe = Path::new("/tmp/.mount_ares/usr/bin/ares-connect");
        let var = |value: &str| Some(OsString::from(value));
        let ours = var("/tmp/.mount_ares");
        assert!(own_appimage(var("/a/ares.AppImage"), ours.clone(), exe));
        assert!(!own_appimage(
            var("/a/editor.AppImage"),
            var("/tmp/.mount_edit"),
            exe
        ));
        assert!(!own_appimage(var("/a/editor.AppImage"), var(""), exe));
        assert!(!own_appimage(var("/a/editor.AppImage"), None, exe));
        assert!(!own_appimage(None, ours, exe));
    }

    #[test]
    fn a_failed_install_brings_the_agent_back() {
        for (stopped, result, restarts) in [
            (true, Err("no"), 1),
            (false, Err("no"), 0),
            (true, Ok(()), 0),
        ] {
            let mut started = 0;
            assert_eq!(replace(|| stopped, || result, || started += 1), result);
            assert_eq!(started, restarts);
        }
    }

    #[test]
    fn the_notice_cannot_break_out_of_its_string() {
        let script = notice("1.0\"};alert(1);//", "install");
        assert!(script.contains(r#""version":"1.0\"};alert(1);//""#));
    }
}
