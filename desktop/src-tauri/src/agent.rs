//! The agent the app runs as a child.

use crate::links::Order;
use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The child and our end of its stdin.
struct Running {
    child: Child,
    orders: Option<Box<dyn Write + Send>>,
}

#[derive(Default)]
pub struct Agent(Mutex<Option<Running>>);

impl Agent {
    pub fn start(&self) -> std::io::Result<()> {
        *self.0.lock().unwrap() = Some(spawn_agent()?);
        Ok(())
    }

    /// Stops it if the app started it; says whether there was one.
    pub fn stop(&self) -> bool {
        let running = self.0.lock().unwrap().take();
        running.map(stop_child).is_some()
    }

    /// Writes an order to our own agent; false without one.
    pub fn tell(&self, order: &Order) -> bool {
        let Some(line) = order.line() else {
            return false;
        };
        let mut running = self.0.lock().unwrap();
        let Some(pipe) = running.as_mut().and_then(|r| r.orders.as_mut()) else {
            return false;
        };
        pipe.write_all(line.as_bytes())
            .and_then(|()| pipe.flush())
            .is_ok()
    }
}

/// Starts `cmd` with a stdin that only we can write to. On Linux another program of the user can
/// reopen a pipe through `/proc/<pid>/fd/0`, but not a socket.
#[cfg(unix)]
fn spawn_with(mut cmd: Command) -> std::io::Result<Running> {
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;

    let (ours, theirs) = UnixStream::pair()?;
    // Orders are written from the window's thread.
    ours.set_write_timeout(Some(Duration::from_secs(1)))?;
    // `cmd` is dropped here, and with it our copy of the child's end.
    let child = cmd.stdin(Stdio::from(OwnedFd::from(theirs))).spawn()?;
    Ok(Running {
        child,
        orders: Some(Box::new(ours)),
    })
}

#[cfg(not(unix))]
fn spawn_with(mut cmd: Command) -> std::io::Result<Running> {
    let mut child = cmd.stdin(Stdio::piped()).spawn()?;
    let orders = child.stdin.take().map(|pipe| Box::new(pipe) as _);
    Ok(Running { child, orders })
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

fn spawn_agent() -> std::io::Result<Running> {
    if let Some(bin) = sidecar() {
        let mut cmd = Command::new(bin);
        // El pipe de stdin es la correa: si la app muere, el agente ve EOF y termina.
        cmd.arg("serve").env("IOSRC_EXIT_ON_STDIN_EOF", "1");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        }
        return spawn_with(cmd);
    }
    // Desarrollo: el agente compilado en ../../rust.
    let dev = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../rust/target/debug/ares-connect-agent"
    );
    let missing = |_| std::io::Error::other("falta el agente: ejecuta `cargo build` en rust/");
    let mut cmd = Command::new(dev);
    cmd.arg("serve").env("IOSRC_EXIT_ON_STDIN_EOF", "1");
    spawn_with(cmd).map_err(missing)
}

/// SIGTERM primero para que el agente cierre serve-web; kill si no responde.
fn stop_child(Running { mut child, orders }: Running) {
    // En Windows no hay SIGTERM y kill() solo alcanza al lanzador: cerrar el pipe llega al agente.
    drop(orders);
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

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::Read;

    fn sh(script: &str) -> Command {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", script]).stdout(Stdio::piped());
        cmd
    }

    #[test]
    fn an_order_arrives_and_dropping_our_end_is_eof() {
        let mut running = spawn_with(sh("cat")).unwrap();
        let mut out = running.child.stdout.take().unwrap();
        let agent = Agent(Mutex::new(Some(running)));
        assert!(agent.tell(&Order::Bypass(true)));
        agent.0.lock().unwrap().as_mut().unwrap().orders.take();
        let mut got = String::new();
        out.read_to_string(&mut got).unwrap(); // returns only at EOF
        assert_eq!(got, Order::Bypass(true).line().unwrap());
        assert!(agent.stop());
    }

    #[test]
    fn nobody_to_tell_without_a_child() {
        let agent = Agent::default();
        assert!(!agent.tell(&Order::Bypass(true)));
        assert!(!agent.stop());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn another_process_cannot_reopen_the_channel() {
        let running = spawn_with(sh("exec cat")).unwrap();
        let path = format!("/proc/{}/fd/0", running.child.id());
        assert!(std::fs::File::options().write(true).open(path).is_err());
        assert!(Agent(Mutex::new(Some(running))).stop());
    }
}
