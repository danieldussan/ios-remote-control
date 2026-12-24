//! The flow from "just plugged in" to "streaming", and the only reconnection loop.

use std::{future::pending, path::PathBuf, sync::Arc, time::Duration};

use anyhow::{Context, anyhow};
use tokio::{
    net::TcpStream,
    sync::watch,
    time::{sleep, timeout},
};

use super::{
    devmode::{Backend, Event, State, Wizard},
    gate,
    state::{Shared, Snapshot},
};
use crate::{
    config::{Config, Entry, Mode},
    device::{AccessUnit, Device, Target, ddi, lockdown::DeviceInfo},
    viewer::{
        Viewer,
        session::{self, Ended, Held},
        side,
    },
};

/// `serve-web`, and so the viewer, only exists from iOS 27.
const MIN_IOS: u32 = 27;
const CABLE_POLL: Duration = Duration::from_secs(3);
const REACH_TIMEOUT: Duration = Duration::from_secs(5);
/// What a flow gets to stop cleanly before it is dropped.
const STOP_GRACE: Duration = Duration::from_millis(1500);

/// Runs `work` until `interrupt` resolves, then asks it to stop through `stop`.
/// `None` when it was interrupted.
async fn until<T>(
    work: impl Future<Output = T>,
    interrupt: impl Future<Output = ()>,
    stop: &watch::Sender<bool>,
) -> Option<T> {
    let mut work = std::pin::pin!(work);
    tokio::select! {
        done = &mut work => return Some(done),
        () = interrupt => {}
    }
    stop.send_replace(true);
    let _ = timeout(STOP_GRACE, work).await;
    None
}

/// Resolves after two readings in a row that differ from `was`: a single failed
/// one does not drop the viewer. A missing usbmuxd reads as unplugged.
async fn cable_changed<B: Backend>(backend: &B, was: bool) {
    let mut changes = 0;
    while changes < 2 {
        sleep(CABLE_POLL).await;
        let now = backend.present().await.unwrap_or(false);
        changes = if now == was { 0 } else { changes + 1 };
    }
}

/// USB when there is a cable, the network otherwise; ends when the cable changes.
async fn follow_cable<B: Backend>(
    backend: &B,
    stop: &watch::Sender<bool>,
    route: impl AsyncFnOnce(bool),
) {
    let usb = backend.present().await.unwrap_or(false);
    until(route(usb), cable_changed(backend, usb), stop).await;
}

async fn reachable(host: &str, port: u16) -> bool {
    matches!(
        timeout(REACH_TIMEOUT, TcpStream::connect((host, port))).await,
        Ok(Ok(_))
    )
}

fn streaming(viewer: &Viewer, mode: Option<&'static str>, device: &DeviceInfo) -> Snapshot {
    Snapshot {
        mode,
        device: Some(device.into()),
        viewer_port: Some(viewer.port),
        viewer_token: Some(viewer.token.clone()),
        viewer_url: Some(format!(
            "http://127.0.0.1:{}/?t={}",
            viewer.port, viewer.token
        )),
        ..Snapshot::stage("streaming")
    }
}

pub struct Supervisor<B> {
    wizard: Wizard<B>,
    shared: Arc<Shared>,
    config_path: PathBuf,
}

impl<B: Backend> Supervisor<B> {
    pub fn new(backend: B, shared: Arc<Shared>, config_path: PathBuf) -> Supervisor<B> {
        Supervisor {
            wizard: Wizard { backend },
            shared,
            config_path,
        }
    }

    /// Restarts the flow on every change of settings, until `shutdown`.
    pub async fn run(&self, shutdown: watch::Receiver<bool>) {
        let mut held = Held::default();
        let flow = async |config: &Config, stop: &watch::Sender<bool>| {
            self.flow(config, stop, &mut held).await
        };
        self.gated(shutdown, flow).await;
    }

    /// Runs `flow` only while the account is open.
    async fn gated(
        &self,
        mut shutdown: watch::Receiver<bool>,
        mut flow: impl AsyncFnMut(&Config, &watch::Sender<bool>),
    ) {
        let mut account = self.shared.watch_account();
        while !*shutdown.borrow() {
            if !gate::is_open(&account.borrow_and_update()) {
                self.shared.publish(Snapshot::stage("account"));
                tokio::select! {
                    _ = account.wait_for(gate::is_open) => {}
                    _ = shutdown.wait_for(|down| *down) => {}
                }
                continue;
            }
            let config = Config::load(&self.config_path);
            let (stop, _) = watch::channel(false);
            let interrupt = async {
                tokio::select! {
                    () = self.shared.reconfigure.notified() => {}
                    _ = account.wait_for(|status| !gate::is_open(status)) => {}
                    _ = shutdown.wait_for(|down| *down) => {}
                }
            };
            until(flow(&config, &stop), interrupt, &stop).await;
        }
    }

    async fn flow(&self, config: &Config, stop: &watch::Sender<bool>, held: &mut Held) {
        let config = config.first();
        let done = match config.mode {
            Mode::Usb => self.usb(true, stop, held).await,
            Mode::Network => self.network(config, stop, held).await,
            Mode::Auto => {
                let mut done = Ok(());
                follow_cable(&self.wizard.backend, stop, async |usb| {
                    done = if usb {
                        // The route already watches the cable.
                        self.usb(false, stop, held).await
                    } else {
                        self.network(config, stop, held).await
                    };
                })
                .await;
                done
            }
        };
        if let Err(error) = done {
            let detail = format!("{error:#}");
            self.shared.log(&detail);
            self.shared.publish(Snapshot {
                detail: Some(detail),
                ..Snapshot::stage("error")
            });
            sleep(Duration::from_secs(3)).await;
        }
    }

    fn publish_wizard(&self, event: &Event, device: Option<&DeviceInfo>) {
        self.shared.publish(Snapshot {
            state: Some(event.state.name()),
            phase: event.phase.map(|p| p.name()),
            device: event.device.as_ref().or(device).map(Into::into),
            detail: Some(event.detail.clone()),
            ..Snapshot::stage("devmode")
        });
    }

    /// Waits for an iPhone on the cable with Developer Mode on.
    async fn ensure_ready(&self) -> DeviceInfo {
        loop {
            let last = self.wizard.check(|e| self.publish_wizard(e, None)).await;
            match (last.state, last.device) {
                (State::Success, Some(device)) if device.ios_major() >= MIN_IOS => return device,
                (State::Success, Some(device)) => {
                    self.shared.publish(Snapshot {
                        detail: Some(format!("iOS {}: se requiere iOS {MIN_IOS}+", device.ios)),
                        device: Some((&device).into()),
                        ..Snapshot::stage("unsupported")
                    });
                    sleep(Duration::from_secs(5)).await;
                }
                // Developer Mode is off: wait for the panel to ask.
                (State::Ready, device) => {
                    let asked = timeout(Duration::from_secs(3), self.shared.activate.notified());
                    if asked.await.is_ok() {
                        self.wizard
                            .activate(|e| self.publish_wizard(e, device.as_ref()))
                            .await;
                    }
                }
                _ => sleep(Duration::from_secs(3)).await,
            }
        }
    }

    async fn usb(
        &self,
        watch_cable: bool,
        stop: &watch::Sender<bool>,
        held: &mut Held,
    ) -> anyhow::Result<()> {
        let device = self.ensure_ready().await;
        let target = Target::Usb {
            udid: Some(device.udid.clone()),
        };
        let gone = async {
            if watch_cable {
                cable_changed(&self.wizard.backend, true).await;
                self.shared.log("iPhone unplugged: stopping the viewer");
            } else {
                pending::<()>().await;
            }
        };
        // Boxed: the futures of `idevice` are too large to nest on a stack.
        Box::pin(self.stream(&target, &device, "usb", gone, stop, held)).await
    }

    async fn network(
        &self,
        config: &Entry,
        stop: &watch::Sender<bool>,
        held: &mut Held,
    ) -> anyhow::Result<()> {
        let (host, udid) = config
            .host
            .clone()
            .zip(config.udid.clone())
            .context("network mode needs host and udid: pair over USB first")?;
        let port = config.port;
        let device = DeviceInfo {
            name: config.name.clone().unwrap_or_else(|| "iPhone (red)".into()),
            udid: udid.clone(),
            ..DeviceInfo::default()
        };
        let at = |stage, detail: String| Snapshot {
            mode: Some("network"),
            device: Some((&device).into()),
            detail: Some(detail),
            ..Snapshot::stage(stage)
        };
        self.shared
            .publish(at("connecting", format!("{host}:{port}")));
        if !reachable(&host, port).await {
            let why = "no responde (iPhone apagado, sin Tailscale o puerto distinto)";
            self.shared
                .publish(at("unreachable", format!("{host}:{port} {why}")));
            sleep(Duration::from_secs(5)).await;
            return Ok(());
        }
        let target = Target::Network { host, port, udid };
        Box::pin(self.stream(&target, &device, "network", pending(), stop, held)).await
    }

    /// Image, viewer and video until something ends the session.
    async fn stream(
        &self,
        target: &Target,
        info: &DeviceInfo,
        mode: &'static str,
        gone: impl Future<Output = ()>,
        stop: &watch::Sender<bool>,
        held: &mut Held,
    ) -> anyhow::Result<()> {
        let at = |stage| Snapshot {
            mode: Some(mode),
            device: Some(info.into()),
            ..Snapshot::stage(stage)
        };
        self.shared.publish(at("mounting"));
        let mut device = Device::connect(target).await?;
        ddi::ensure(&mut device, target, &|line| self.shared.log(line)).await?;
        self.shared.publish(at("starting_viewer"));
        let port = Config::load(&self.config_path).viewer_port;
        let mut viewer = Viewer::bind(port, mode).await?;

        let ready = viewer.hub.clone();
        let announcement = streaming(&viewer, Some(mode), info);
        let typist = viewer.sender.clone();
        let mut healthy = false;
        let announce = async {
            ready.ready().await;
            healthy = true;
            self.shared.set_typist(Some(typist));
            self.shared.publish(announcement);
            pending::<()>().await
        };
        let video = async {
            let mut stopped = stop.subscribe();
            let mut device = Some(device);
            loop {
                let mut connected = match device.take() {
                    Some(device) => device,
                    // Reconnects without replaying what was pressed meanwhile.
                    None => {
                        let connect =
                            session::discarding(&mut viewer.commands, Device::connect(target));
                        // Told to stop while reconnecting: the viewer must still be closed.
                        tokio::select! {
                            connected = connect => connected?,
                            _ = stopped.wait_for(|stop| *stop) => return Ok(()),
                        }
                    }
                };
                let ended = Box::pin(session::live(
                    &mut connected,
                    &viewer.hub,
                    &mut viewer.commands,
                    held,
                    &mut stopped,
                ))
                .await?;
                if ended == Ended::Stopped {
                    return anyhow::Ok(());
                }
            }
        };
        let interrupt = async {
            tokio::select! {
                () = self.shared.restart.notified() => {}
                () = gone => {}
            }
        };
        let asks = &mut viewer.asks;
        let ended = tokio::select! {
            ended = until(video, interrupt, stop) => ended.unwrap_or(Ok(())),
            () = announce => Err(anyhow!("unreachable")),
            () = side::run(Some(target), asks) => Err(anyhow!("unreachable")),
        };
        viewer.close().await;
        self.shared.set_typist(None);
        match ended {
            // Once it has shown pictures, a failure is only a dropped stream.
            Err(error) if healthy => self.shared.log(&format!("{error:#}")),
            other => other?,
        }
        self.reconnecting().await;
        Ok(())
    }

    async fn reconnecting(&self) {
        self.shared.publish(Snapshot {
            detail: Some("el visor se detuvo".into()),
            ..Snapshot::stage("reconnecting")
        });
        sleep(Duration::from_secs(2)).await;
    }

    /// Serves a recording: everything but the iPhone.
    pub async fn replay(&self, units: Vec<AccessUnit>, mut shutdown: watch::Receiver<bool>) {
        let device = DeviceInfo {
            name: "Grabación".into(),
            ..DeviceInfo::default()
        };
        while !*shutdown.borrow() {
            let port = Config::load(&self.config_path).viewer_port;
            let mut viewer = match Viewer::bind(port, "replay").await {
                Ok(viewer) => viewer,
                Err(error) => return self.shared.log(&format!("{error:#}")),
            };
            let announcement = streaming(&viewer, None, &device);
            let ready = viewer.hub.clone();
            let typist = viewer.sender.clone();
            let (stop, mut stopped) = watch::channel(false);
            let source = session::replay(
                &units,
                viewer.hub.clone(),
                &mut viewer.commands,
                &mut stopped,
            );
            let announce = async {
                ready.ready().await;
                self.shared.set_typist(Some(typist));
                self.shared.publish(announcement);
                pending::<()>().await
            };
            let interrupt = async {
                tokio::select! {
                    () = self.shared.restart.notified() => {}
                    () = self.shared.reconfigure.notified() => {}
                    _ = shutdown.wait_for(|down| *down) => {}
                }
            };
            tokio::select! {
                _ = until(source, interrupt, &stop) => {}
                () = announce => {}
                () = side::run(None, &mut viewer.asks) => {}
            }
            viewer.close().await;
            self.shared.set_typist(None);
            if !*shutdown.borrow() {
                self.reconnecting().await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;
    use crate::{
        account::{self, Status},
        agent::devmode::tests::{Answer, Script},
        device::lockdown::DeviceError,
    };

    /// Windows gives a thread 1 MiB, and a future is built on the stack before it is boxed.
    /// This one reached 519 KB and overflowed there: box the large operation where it is called.
    #[test]
    fn the_connection_flow_stays_small() {
        let supervisor = Supervisor::new(
            super::super::devmode::Usb::default(),
            Arc::default(),
            "x".into(),
        );
        let (stop, _) = watch::channel(false);
        let (target, info) = (Target::Usb { udid: None }, DeviceInfo::default());
        let mut held = Held::default();
        let flow = supervisor.stream(&target, &info, "usb", pending(), &stop, &mut held);
        let bytes = std::mem::size_of_val(&flow);
        assert!(bytes < 64 * 1024, "{bytes} bytes");
    }

    fn status(state: account::State) -> Status {
        Status {
            state,
            contact_url: None,
        }
    }

    fn active(grace_until: Option<u64>) -> Status {
        status(account::State::Active { grace_until })
    }

    #[tokio::test(start_paused = true)]
    async fn closed_at_start_never_looks_for_an_iphone() {
        let supervisor = supervisor(on("27.2"));
        let (_keep, shutdown) = watch::channel(false);
        let run = supervisor.run(shutdown);
        assert!(timeout(Duration::from_secs(60), run).await.is_err());
        assert!(supervisor.wizard.backend.calls.borrow().is_empty());
        assert_eq!(supervisor.shared.snapshot().stage, "account");
    }

    #[tokio::test(start_paused = true)]
    async fn opening_starts_the_flow() {
        let supervisor = supervisor(on("18.1"));
        let (_keep, shutdown) = watch::channel(false);
        let open = async {
            sleep(Duration::from_secs(10)).await;
            supervisor.shared.set_account(active(None));
            sleep(Duration::from_secs(1)).await;
        };
        tokio::select! {
            () = supervisor.run(shutdown) => unreachable!("nothing shut it down"),
            () = open => {}
        }
        assert_eq!(supervisor.shared.snapshot().stage, "unsupported");
    }

    #[tokio::test(start_paused = true)]
    async fn only_leaving_active_ends_the_stream_and_frees_the_viewer_port() {
        let supervisor = supervisor(Script::default());
        supervisor.shared.set_account(active(None));
        let (_keep, shutdown) = watch::channel(false);
        let port = Cell::new(0);
        let started = Cell::new(0);
        let flow = async |_: &Config, stop: &watch::Sender<bool>| {
            let viewer = Viewer::bind(0, "replay").await.unwrap();
            port.set(viewer.port);
            started.set(started.get() + 1);
            let _ = stop.subscribe().wait_for(|stop| *stop).await;
            viewer.close().await;
        };
        let reachable = async || TcpStream::connect(("127.0.0.1", port.get())).await.is_ok();
        let script = async {
            sleep(Duration::from_secs(1)).await;
            supervisor.shared.set_account(active(Some(5)));
            sleep(Duration::from_secs(1)).await;
            assert!(reachable().await);
            assert_eq!(started.get(), 1);
            supervisor
                .shared
                .set_account(status(account::State::SignedOut));
            sleep(Duration::from_secs(1)).await;
            assert!(!reachable().await);
            assert_eq!(started.get(), 1);
            assert_eq!(supervisor.shared.snapshot().stage, "account");
        };
        tokio::select! {
            () = supervisor.gated(shutdown, flow) => unreachable!("nothing shut it down"),
            () = script => {}
        }
    }

    fn supervisor(script: Script) -> Supervisor<Script> {
        Supervisor::new(script, Arc::default(), PathBuf::new())
    }

    fn on(ios: &'static str) -> Script {
        Script::default()
            .with("status", &[Answer::Yes])
            .with("detect", &[Answer::Ios(ios)])
    }

    #[tokio::test(start_paused = true)]
    async fn ready_when_developer_mode_is_on() {
        let supervisor = supervisor(on("27.2"));
        assert_eq!(supervisor.ensure_ready().await.ios, "27.2");
        assert_eq!(supervisor.shared.snapshot().state, Some("success"));
    }

    #[tokio::test(start_paused = true)]
    async fn waits_for_the_panel_before_activating() {
        let script = Script::default()
            .with("detect", &[Answer::Ios("27.2")])
            .with("status", &[Answer::No, Answer::No, Answer::Yes]);
        let supervisor = supervisor(script);
        let waited = timeout(Duration::from_secs(1), supervisor.ensure_ready()).await;
        assert!(waited.is_err());
        assert!(!supervisor.wizard.backend.calls.borrow().contains(&"reveal"));
        supervisor.shared.activate.notify_one();
        assert_eq!(supervisor.ensure_ready().await.ios, "27.2");
        assert!(supervisor.wizard.backend.calls.borrow().contains(&"enable"));
    }

    #[tokio::test(start_paused = true)]
    async fn old_ios_is_unsupported() {
        let supervisor = supervisor(on("18.1"));
        let waited = timeout(Duration::from_secs(1), supervisor.ensure_ready()).await;
        assert!(waited.is_err());
        assert_eq!(supervisor.shared.snapshot().stage, "unsupported");
    }

    struct Cable {
        plugged: Cell<bool>,
    }

    impl Backend for Cable {
        async fn present(&self) -> Result<bool, DeviceError> {
            Ok(self.plugged.get())
        }
        async fn detect(&self) -> Result<DeviceInfo, DeviceError> {
            unreachable!()
        }
        async fn status(&self) -> Result<bool, DeviceError> {
            unreachable!()
        }
        async fn reveal(&self) -> Result<(), DeviceError> {
            unreachable!()
        }
        async fn enable(&self) -> Result<(), DeviceError> {
            unreachable!()
        }
        async fn accept(&self) -> Result<(), DeviceError> {
            unreachable!()
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_route_follows_the_cable_and_is_told_to_stop() {
        let cable = Cable {
            plugged: Cell::new(false),
        };
        let routes = RefCell::new(Vec::new());
        for plugged in [false, true, false] {
            cable.plugged.set(plugged);
            let (stop, mut stopped) = watch::channel(false);
            let route = async |usb| {
                routes.borrow_mut().push(usb);
                cable.plugged.set(!plugged);
                let _ = stopped.wait_for(|s| *s).await;
            };
            let followed = follow_cable(&cable, &stop, route);
            timeout(Duration::from_secs(30), followed).await.unwrap();
            assert!(*stop.borrow());
        }
        assert_eq!(*routes.borrow(), [false, true, false]);
    }

    #[tokio::test]
    async fn an_unreachable_iphone_is_reported_with_its_address() {
        let supervisor = supervisor(Script::default());
        let config = Entry {
            host: Some("127.0.0.1".into()),
            port: 1,
            udid: Some("U".into()),
            ..Entry::default()
        };
        let (stop, _) = watch::channel(false);
        let mut held = Held::default();
        let route = supervisor.network(&config, &stop, &mut held);
        // Windows retries a refused connection for about 2 s before failing.
        assert!(timeout(Duration::from_secs(4), route).await.is_err());
        let snapshot = supervisor.shared.snapshot();
        assert_eq!(snapshot.stage, "unreachable");
        assert!(snapshot.detail.unwrap().contains("127.0.0.1:1"));
    }
}
