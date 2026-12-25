use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
};

use super::*;
use crate::{
    account::{self, Status},
    agent::{
        devmode::tests::{Answer, Script},
        state::Shared,
    },
    device::lockdown::DeviceError,
};

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A supervisor of the one iPhone of a new settings file, with its own viewer server.
struct Rig<B> {
    supervisor: Supervisor<B>,
    shared: Arc<Shared>,
    state: Arc<DeviceState>,
    front: Arc<Front>,
    _dir: Dir,
}

async fn rig<B: Backend>(backend: B) -> Rig<B> {
    let dir = Dir(std::env::temp_dir().join(format!("iosrc-sup-{}", uuid::Uuid::new_v4())));
    let registry = Arc::new(Registry::open(dir.0.join("agent.json")).unwrap());
    let shared = Arc::new(Shared::new());
    let state = shared.add(&registry.config().devices[0].id, None);
    let front = Arc::new(Front::bind(0).await.unwrap());
    Rig {
        supervisor: Supervisor::new(backend, state.clone(), registry, front.clone()),
        shared,
        state,
        front,
        _dir: dir,
    }
}

/// Windows gives a thread 1 MiB, and a future is built on the stack before it is boxed.
/// This one reached 519 KB and overflowed there: box the large operation where it is called.
#[tokio::test]
async fn the_connection_flow_stays_small() {
    let rig = rig(super::super::devmode::Usb::default()).await;
    let (stop, _) = watch::channel(false);
    let (target, info) = (Target::Usb { udid: None }, DeviceInfo::default());
    let mut held = Held::default();
    let flow = rig
        .supervisor
        .stream(&target, &info, "usb", pending(), &stop, &mut held);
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
    let rig = rig(on("27.2")).await;
    let (_keep, shutdown) = watch::channel(false);
    let run = rig.supervisor.run(shutdown);
    assert!(timeout(Duration::from_secs(60), run).await.is_err());
    assert!(rig.supervisor.wizard.backend.calls.borrow().is_empty());
    assert_eq!(rig.shared.snapshot().stage, "account");
}

#[tokio::test(start_paused = true)]
async fn opening_starts_the_flow() {
    let rig = rig(on("18.1")).await;
    let (_keep, shutdown) = watch::channel(false);
    let open = async {
        sleep(Duration::from_secs(10)).await;
        rig.shared.set_account(active(None));
        sleep(Duration::from_secs(1)).await;
    };
    tokio::select! {
        () = rig.supervisor.run(shutdown) => unreachable!("nothing shut it down"),
        () = open => {}
    }
    assert_eq!(rig.shared.snapshot().stage, "unsupported");
}

#[tokio::test]
async fn only_leaving_active_ends_the_stream_and_closes_the_viewer() {
    let rig = rig(Script::default()).await;
    rig.shared.set_account(active(None));
    let (_keep, shutdown) = watch::channel(false);
    let token = RefCell::new(String::new());
    let started = Cell::new(0);
    let flow = async |_: &Entry, stop: &watch::Sender<bool>| {
        let id = rig.state.id();
        let viewer = rig.front.open(&id, "replay", rig.state.kept.clone());
        token.replace(viewer.token.clone());
        started.set(started.get() + 1);
        let _ = stop.subscribe().wait_for(|stop| *stop).await;
        viewer.close();
    };
    let answer = async || {
        let url = format!("http://127.0.0.1:{}/info", rig.front.port);
        let cookie = format!("iosrc={}", token.borrow());
        tokio::task::spawn_blocking(move || {
            let http: ureq::Agent = ureq::Agent::config_builder()
                .proxy(None)
                .http_status_as_error(false)
                .build()
                .into();
            let reply = http.get(url).header("Cookie", cookie).call().unwrap();
            reply.status().as_u16()
        })
        .await
        .unwrap()
    };
    let script = async {
        sleep(Duration::from_millis(100)).await;
        rig.shared.set_account(active(Some(5)));
        sleep(Duration::from_millis(100)).await;
        assert_eq!(answer().await, 200);
        assert_eq!(started.get(), 1);
        rig.shared.set_account(status(account::State::SignedOut));
        sleep(Duration::from_millis(100)).await;
        assert_eq!(answer().await, 401);
        assert_eq!(started.get(), 1);
        assert_eq!(rig.shared.snapshot().stage, "account");
    };
    tokio::select! {
        () = rig.supervisor.gated(shutdown, flow) => unreachable!("nothing shut it down"),
        () = script => {}
    }
}

fn on(ios: &'static str) -> Script {
    Script::default()
        .with("status", &[Answer::Yes])
        .with("detect", &[Answer::Ios(ios)])
}

#[tokio::test(start_paused = true)]
async fn ready_when_developer_mode_is_on() {
    let rig = rig(on("27.2")).await;
    assert_eq!(rig.supervisor.ensure_ready().await.ios, "27.2");
    assert_eq!(rig.shared.snapshot().state, Some("success"));
}

#[tokio::test(start_paused = true)]
async fn waits_for_the_panel_before_activating() {
    let script = Script::default()
        .with("detect", &[Answer::Ios("27.2")])
        .with("status", &[Answer::No, Answer::No, Answer::Yes]);
    let rig = rig(script).await;
    let waited = timeout(Duration::from_secs(1), rig.supervisor.ensure_ready()).await;
    assert!(waited.is_err());
    assert!(
        !rig.supervisor
            .wizard
            .backend
            .calls
            .borrow()
            .contains(&"reveal")
    );
    rig.state.activate.notify_one();
    assert_eq!(rig.supervisor.ensure_ready().await.ios, "27.2");
    assert!(
        rig.supervisor
            .wizard
            .backend
            .calls
            .borrow()
            .contains(&"enable")
    );
}

#[tokio::test(start_paused = true)]
async fn old_ios_is_unsupported() {
    let rig = rig(on("18.1")).await;
    let waited = timeout(Duration::from_secs(1), rig.supervisor.ensure_ready()).await;
    assert!(waited.is_err());
    assert_eq!(rig.shared.snapshot().stage, "unsupported");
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
    let rig = rig(Script::default()).await;
    let config = Entry {
        host: Some("127.0.0.1".into()),
        port: 1,
        udid: Some("U".into()),
        ..Entry::default()
    };
    let (stop, _) = watch::channel(false);
    let mut held = Held::default();
    let route = rig.supervisor.network(&config, &stop, &mut held);
    // Windows retries a refused connection for about 2 s before failing.
    assert!(timeout(Duration::from_secs(4), route).await.is_err());
    let snapshot = rig.shared.snapshot();
    assert_eq!(snapshot.stage, "unreachable");
    assert!(snapshot.detail.clone().unwrap().contains("127.0.0.1:1"));
}
