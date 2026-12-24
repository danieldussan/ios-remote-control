mod links;
mod server;

use server::AGENT_ADDR;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::image::Image;
use tauri::webview::NewWindowResponse;
use tauri::{Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};

struct Agent(Mutex<Option<Child>>);

/// Binario del agente: IOSRC_AGENT_BIN, o el sidecar junto al ejecutable (app empaquetada).
fn sidecar() -> Option<std::path::PathBuf> {
    if let Ok(p) = std::env::var("IOSRC_AGENT_BIN") {
        return Some(p.into());
    }
    let name = if cfg!(windows) {
        "ares-connect-agent.exe"
    } else {
        "ares-connect-agent"
    };
    let p = std::env::current_exe().ok()?.parent()?.join(name);
    p.exists().then_some(p)
}

fn spawn_agent() -> std::io::Result<Child> {
    if let Some(bin) = sidecar() {
        let mut cmd = Command::new(bin);
        // El pipe de stdin es la correa: si la app muere, el agente ve EOF y termina.
        cmd.arg("serve")
            .stdin(Stdio::piped())
            .env("IOSRC_EXIT_ON_STDIN_EOF", "1");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        }
        return cmd.spawn();
    }
    // Desarrollo: el agente compilado en ../../rust.
    let dev = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../rust/target/debug/ares-connect-agent"
    );
    let missing = |_| std::io::Error::other("falta el agente: ejecuta `cargo build` en rust/");
    Command::new(dev)
        .arg("serve")
        .stdin(Stdio::piped())
        .env("IOSRC_EXIT_ON_STDIN_EOF", "1")
        .spawn()
        .map_err(missing)
}

/// SIGTERM primero para que el agente cierre serve-web; kill si no responde.
fn stop_child(child: &mut Child) {
    // En Windows no hay SIGTERM y kill() solo alcanza al lanzador: cerrar el pipe llega al agente.
    drop(child.stdin.take());
    #[cfg(unix)]
    let _ = Command::new("kill").arg(child.id().to_string()).status();
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end {
        if let Ok(Some(_)) = child.try_wait() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn main() {
    let app = tauri::Builder::default()
        .manage(Agent(Mutex::new(None)))
        .setup(|app| {
            if !server::up() {
                let child = spawn_agent()?;
                *app.state::<Agent>().0.lock().unwrap() = Some(child);
            }
            let start = Instant::now();
            while !server::up() {
                if start.elapsed() > Duration::from_secs(60) {
                    return Err("el agente no arranco en 60 s".into());
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            // The key is only for our own agent: whatever else holds the port gets the notice.
            let url = if server::is_ours() {
                let key = server::access_key().map_or(String::new(), |k| format!("?key={k}"));
                WebviewUrl::External(format!("http://{AGENT_ADDR}/{key}").parse()?)
            } else {
                WebviewUrl::App("index.html".into())
            };
            WebviewWindowBuilder::new(app, "main", url)
                .title("Ares Connect")
                .inner_size(1000.0, 800.0)
                .min_inner_size(420.0, 520.0)
                .icon(Image::from_bytes(include_bytes!("../icons/icon.png"))?)?
                .on_new_window(|url, _| {
                    links::open_outside(&url);
                    NewWindowResponse::Deny
                })
                .build()?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error al iniciar la app");

    app.run(|handle, event| {
        if let RunEvent::Exit = event {
            if let Some(mut child) = handle.state::<Agent>().0.lock().unwrap().take() {
                stop_child(&mut child);
            }
        }
    });
}
