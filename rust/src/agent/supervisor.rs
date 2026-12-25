//! One iPhone's flow from "just plugged in" to "streaming", and its only reconnection loop.

use std::{cell::Cell, future::pending, sync::Arc, time::Duration};

use anyhow::{Context, anyhow};
use tokio::{
    net::TcpStream,
    sync::watch,
    time::{Instant, sleep, timeout},
};

use super::{
    devmode::{Backend, Event, State, Wizard},
    gate,
    state::{DeviceState, Snapshot},
};
use crate::{
    activity::{Kind, Link},
    config::{Entry, Mode},
    device::{Device, Target, ddi, lockdown::DeviceInfo},
    registry::Registry,
    turn::now_ms,
    viewer::{
        Front, Viewer,
        session::{self, Ended, Held},
        side,
    },
};

mod replay;
#[cfg(test)]
mod tests;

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
        viewer_url: Some(viewer.url()),
        ..Snapshot::stage("streaming")
    }
}

/// Tells the panel when pictures start and stop. Never returns.
async fn follow_video(state: &DeviceState, mut video: watch::Receiver<bool>) {
    loop {
        state.set_video(*video.borrow_and_update());
        if video.changed().await.is_err() {
            pending::<()>().await;
        }
    }
}

pub struct Supervisor<B> {
    wizard: Wizard<B>,
    id: String,
    state: Arc<DeviceState>,
    registry: Arc<Registry>,
    front: Arc<Front>,
}

impl<B: Backend> Supervisor<B> {
    pub fn new(
        backend: B,
        state: Arc<DeviceState>,
        registry: Arc<Registry>,
        front: Arc<Front>,
    ) -> Supervisor<B> {
        Supervisor {
            wizard: Wizard { backend },
            id: state.id(),
            state,
            registry,
            front,
        }
    }

    /// This iPhone's settings, read anew: they change while it runs.
    fn entry(&self) -> Entry {
        let entries = self.registry.list();
        entries
            .into_iter()
            .find(|entry| entry.id == self.id)
            .unwrap_or_default()
    }

    /// Restarts the flow on every change of settings, until `shutdown`.
    pub async fn run(&self, shutdown: watch::Receiver<bool>) {
        let mut held = Held::default();
        let flow = async |config: &Entry, stop: &watch::Sender<bool>| {
            self.flow(config, stop, &mut held).await
        };
        self.gated(shutdown, flow).await;
    }

    /// Runs `flow` only while the account is open.
    async fn gated(
        &self,
        mut shutdown: watch::Receiver<bool>,
        mut flow: impl AsyncFnMut(&Entry, &watch::Sender<bool>),
    ) {
        let mut account = self.state.shared.watch_account();
        while !*shutdown.borrow() {
            if !gate::is_open(&account.borrow_and_update()) {
                self.state.publish(Snapshot::stage("account"));
                tokio::select! {
                    _ = account.wait_for(gate::is_open) => {}
                    _ = shutdown.wait_for(|down| *down) => {}
                }
                continue;
            }
            let config = self.entry();
            let (stop, _) = watch::channel(false);
            let interrupt = async {
                tokio::select! {
                    () = self.state.reconfigure.notified() => {}
                    _ = account.wait_for(|status| !gate::is_open(status)) => {}
                    _ = shutdown.wait_for(|down| *down) => {}
                }
            };
            until(flow(&config, &stop), interrupt, &stop).await;
        }
    }

    async fn flow(&self, config: &Entry, stop: &watch::Sender<bool>, held: &mut Held) {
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
            self.state.log(&detail);
            self.state.publish(Snapshot {
                detail: Some(detail),
                ..Snapshot::stage("error")
            });
            sleep(Duration::from_secs(3)).await;
        }
    }

    fn publish_wizard(&self, event: &Event, device: Option<&DeviceInfo>) {
        self.state.publish(Snapshot {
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
                    self.state.publish(Snapshot {
                        // No words: the panel shows it under a text in the person's language.
                        detail: Some(format!(
                            "{} {} → {MIN_IOS}+",
                            if device.model.starts_with("iPad") {
                                "iPadOS"
                            } else {
                                "iOS"
                            },
                            device.ios
                        )),
                        device: Some((&device).into()),
                        ..Snapshot::stage("unsupported")
                    });
                    sleep(Duration::from_secs(5)).await;
                }
                // Developer Mode is off: wait for the panel to ask.
                (State::Ready, device) => {
                    let asked = timeout(Duration::from_secs(3), self.state.activate.notified());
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
        // From here on this entry is this iPhone, and no other.
        let entry = self
            .registry
            .claim(&self.id, device.udid.clone(), device.name.clone())?;
        self.state.set_name(entry.name);
        let target = Target::Usb {
            udid: Some(device.udid.clone()),
        };
        let gone = async {
            if watch_cable {
                cable_changed(&self.wizard.backend, true).await;
                self.state.log("iPhone unplugged: stopping the viewer");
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
        self.state
            .publish(at("connecting", format!("{host}:{port}")));
        if !reachable(&host, port).await {
            self.state.kept.stats().unreachable(now_ms());
            let why = "no responde (iPhone apagado, sin Tailscale o puerto distinto)";
            self.state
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
        self.state.publish(at("mounting"));
        let meter = self.state.kept.stats().meter();
        let mut device = Device::connect(target, &meter).await?;
        ddi::ensure(&mut device, target, &|line| self.state.log(line)).await?;
        self.state.publish(at("starting_viewer"));
        let mut viewer = self.front.open(&self.id, mode, self.state.kept.clone());

        let announcement = streaming(&viewer, Some(mode), info);
        self.state.set_typist(Some(viewer.sender.clone()));
        self.state.set_asker(Some(viewer.asker.clone()));
        self.state.set_screen(Some(viewer.hub.clone()));
        let link = match mode {
            "usb" => Link::Usb,
            _ => Link::Network,
        };
        self.state.record(Kind::Connected { link });
        self.state.kept.stats().connected(link, now_ms());
        self.state.publish(announcement);
        let pictures = follow_video(&self.state, viewer.hub.video());
        // Already said to be disconnected.
        let down = Cell::new(false);
        let disconnected = || {
            if !down.replace(true) {
                self.state.forget_vitals();
                self.state.record(Kind::Disconnected);
                self.state.kept.stats().dropped(now_ms());
            }
        };
        let session = async {
            let mut stopped = stop.subscribe();
            let mut device = Some(device);
            loop {
                let mut connected = match device.take() {
                    Some(device) => device,
                    // Reconnects without replaying what was pressed meanwhile.
                    None => {
                        let connect = session::discarding(
                            &mut viewer.commands,
                            self.state.kept.stats(),
                            held,
                            Device::connect(target, &meter),
                        );
                        // Told to stop while reconnecting: the viewer must still be closed.
                        let connected = tokio::select! {
                            connected = connect => connected?,
                            _ = stopped.wait_for(|stop| *stop) => return Ok(()),
                        };
                        if down.replace(false) {
                            self.state.record(Kind::Connected { link });
                            self.state.kept.stats().connected(link, now_ms());
                        }
                        self.state.set_link_down(false);
                        connected
                    }
                };
                let since = Instant::now();
                let ended = Box::pin(session::live(
                    &mut connected,
                    &viewer.hub,
                    &mut viewer.commands,
                    held,
                    &mut stopped,
                ))
                .await;
                match ended {
                    Ok(Ended::Stopped) => return anyhow::Ok(()),
                    Ok(Ended::Restart) => {}
                    // A dropped link: the viewer and its page stay, paused or not.
                    Err(error) if session::reconnect_here(since.elapsed()) => {
                        self.state.log(&format!("{error:#}"));
                        disconnected();
                        self.state.set_link_down(true);
                    }
                    Err(error) => return Err(error),
                }
            }
        };
        let interrupt = async {
            tokio::select! {
                () = self.state.restart.notified() => {}
                () = gone => {}
            }
        };
        let asks = &mut viewer.asks;
        let ended = tokio::select! {
            ended = until(session, interrupt, stop) => ended.unwrap_or(Ok(())),
            () = pictures => Err(anyhow!("unreachable")),
            () = side::run(target, asks, &self.state.kept, |vitals| self.state.set_vitals(vitals)) => Err(anyhow!("unreachable")),
        };
        // A link that drops too soon ends the viewer with its queue: that is lost too.
        if ended.is_err() {
            let stats = self.state.kept.stats();
            session::discarding(&mut viewer.commands, stats, held, async {}).await;
        }
        viewer.close();
        self.state.set_typist(None);
        self.state.set_asker(None);
        self.state.set_screen(None);
        self.state.set_video(false);
        disconnected();
        // The viewer was open: a failure from here on is only a dropped link.
        if let Err(error) = ended {
            self.state.log(&format!("{error:#}"));
        }
        self.reconnecting().await;
        Ok(())
    }

    async fn reconnecting(&self) {
        self.state.publish(Snapshot {
            detail: Some("el visor se detuvo".into()),
            ..Snapshot::stage("reconnecting")
        });
        sleep(Duration::from_secs(2)).await;
    }
}
