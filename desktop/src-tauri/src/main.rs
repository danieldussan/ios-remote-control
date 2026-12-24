use std::net::{SocketAddr, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::image::Image;
use tauri::{Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};

const AGENT_ADDR: &str = "127.0.0.1:8765";

struct Agent(Mutex<Option<Child>>);

/// Misma ruta que `config.access_key_path()` del agente (la clave la crea el agente al arrancar).
fn access_key() -> Option<String> {
    use std::path::PathBuf;
    let path = match std::env::var("IOSRC_CONFIG") {
        Ok(p) => PathBuf::from(p).with_file_name("access.key"),
        Err(_) => {
            let base = std::env::var("XDG_CONFIG_HOME").map(PathBuf::from).ok().or_else(|| {
                let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).ok()?;
                Some(PathBuf::from(home).join(".config"))
            })?;
            base.join("ios-remote-control").join("access.key")
        }
    };
    std::fs::read_to_string(path).ok().map(|k| k.trim().to_string()).filter(|k| !k.is_empty())
}

fn agent_up() -> bool {
    let addr: SocketAddr = AGENT_ADDR.parse().unwrap();
    TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_ok()
}

/// Binario del agente: IOSRC_AGENT_BIN, o el sidecar junto al ejecutable (app empaquetada).
fn sidecar() -> Option<std::path::PathBuf> {
    if let Ok(p) = std::env::var("IOSRC_AGENT_BIN") {
        return Some(p.into());
    }
    let name = if cfg!(windows) { "ios-agent.exe" } else { "ios-agent" };
    let p = std::env::current_exe().ok()?.parent()?.join(name);
    p.exists().then_some(p)
}

fn spawn_agent() -> std::io::Result<Child> {
    if let Some(bin) = sidecar() {
        let mut cmd = Command::new(bin);
        // El pipe de stdin es la correa: si la app muere, el agente ve EOF y termina.
        cmd.arg("serve").stdin(Stdio::piped()).env("IOSRC_EXIT_ON_STDIN_EOF", "1");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        }
        return cmd.spawn();
    }
    // Desarrollo: el agente compilado en ../../rust.
    let dev = concat!(env!("CARGO_MANIFEST_DIR"), "/../../rust/target/debug/ios-agent");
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
            if !agent_up() {
                let child = spawn_agent()?;
                *app.state::<Agent>().0.lock().unwrap() = Some(child);
            }
            let start = Instant::now();
            while !agent_up() {
                if start.elapsed() > Duration::from_secs(60) {
                    return Err("el agente no arranco en 60 s".into());
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            let url = match access_key() {
                Some(k) => format!("http://{AGENT_ADDR}/?key={k}"),
                None => format!("http://{AGENT_ADDR}/"),
            };
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url.parse()?))
                .title("iOS Remote Control")
                .inner_size(1000.0, 800.0)
                .min_inner_size(420.0, 520.0)
                .icon(Image::from_bytes(include_bytes!("../icons/icon.png"))?)?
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
