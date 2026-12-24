//! The agent the app runs as a child.

use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Agent(Mutex<Option<Child>>);

impl Agent {
    pub fn start(&self) -> std::io::Result<()> {
        *self.0.lock().unwrap() = Some(spawn_agent()?);
        Ok(())
    }

    /// Stops it if the app started it; says whether there was one.
    pub fn stop(&self) -> bool {
        let child = self.0.lock().unwrap().take();
        child.map(|mut child| stop_child(&mut child)).is_some()
    }
}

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
