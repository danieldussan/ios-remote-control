//! A thread per iPhone, following the registry. Its futures are not `Send`, so
//! each one blocks on the shared runtime from a thread of its own.

use std::{
    collections::HashMap,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

use tokio::{
    runtime::Handle,
    sync::{oneshot, watch},
    time::timeout,
};

use super::{
    SHUTDOWN_TIMEOUT,
    devmode::Usb,
    state::{DeviceState, Shared, Snapshot},
    supervisor::Supervisor,
};
use crate::{config::Entry, device::AccessUnit, registry::Registry, viewer::Front};

/// Windows gives a thread 1 MiB, which the connection flow overflows.
const STACK: usize = 8 << 20;

pub struct Fleet {
    pub shared: Arc<Shared>,
    pub registry: Arc<Registry>,
    pub front: Arc<Front>,
    /// Loop this recording instead of using iPhones.
    pub replay: Option<Arc<[AccessUnit]>>,
}

struct Running {
    entry: Entry,
    state: Arc<DeviceState>,
    stop: watch::Sender<bool>,
    /// Resolves when the thread is over.
    done: oneshot::Receiver<()>,
}

/// What a change of makes the iPhone connect again.
fn connection(entry: &Entry) -> impl PartialEq {
    (entry.mode.clone(), entry.host.clone(), entry.port)
}

impl Fleet {
    /// Keeps one session per entry until `shutdown`, then stops them all at once.
    pub async fn run(self, mut shutdown: watch::Receiver<bool>) {
        let mut changed = self.registry.subscribe();
        let mut running = HashMap::new();
        while !*shutdown.borrow_and_update() {
            changed.borrow_and_update();
            self.sync(&mut running).await;
            tokio::select! {
                _ = changed.changed() => {}
                _ = shutdown.changed() => {}
            }
        }
        for session in running.values() {
            session.stop.send_replace(true);
        }
        for session in running.into_values() {
            let _ = session.done.await;
        }
    }

    async fn sync(&self, running: &mut HashMap<String, Running>) {
        let entries = self.registry.list();
        let removed: Vec<String> = running
            .keys()
            .filter(|id| entries.iter().all(|entry| entry.id != **id))
            .cloned()
            .collect();
        for id in removed {
            if let Some(session) = running.remove(&id) {
                session.stop.send_replace(true);
                let _ = timeout(SHUTDOWN_TIMEOUT, session.done).await;
                self.shared.remove(&id);
            }
        }
        for entry in entries {
            match running.get_mut(&entry.id) {
                Some(session) => {
                    session.state.set_name(entry.name.clone());
                    session.state.set_auto_unlock(entry.auto_unlock);
                    session.state.set_complete_prompts(entry.complete_prompts);
                    session.state.set_data_saver(entry.data_saver);
                    if connection(&session.entry) != connection(&entry) {
                        session.state.reconfigure.notify_one();
                    }
                    session.entry = entry;
                }
                None => {
                    let id = entry.id.clone();
                    running.insert(id, self.start(entry));
                }
            }
        }
    }

    fn start(&self, entry: Entry) -> Running {
        let state = self.shared.add(&entry.id, entry.name.clone());
        state.set_auto_unlock(entry.auto_unlock);
        state.set_complete_prompts(entry.complete_prompts);
        state.set_data_saver(entry.data_saver);
        let (stop, stopped) = watch::channel(false);
        let (finished, done) = oneshot::channel();
        let (registry, front) = (self.registry.clone(), self.front.clone());
        let (replay, device) = (self.replay.clone(), state.clone());
        let runtime = Handle::current();
        let id = entry.id.clone();
        let session = move || {
            let backend = Usb::new(registry.clone(), id);
            let supervisor = Supervisor::new(backend, device.clone(), registry, front);
            runtime.block_on(async {
                match &replay {
                    Some(units) => supervisor.replay(units, stopped).await,
                    None => supervisor.run(stopped).await,
                }
            });
        };
        spawn(state.clone(), finished, session);
        Running {
            entry,
            state,
            stop,
            done,
        }
    }
}

/// Runs `session` on its own thread; a panic in it only takes down its iPhone.
fn spawn(
    state: Arc<DeviceState>,
    finished: oneshot::Sender<()>,
    session: impl FnOnce() + Send + 'static,
) {
    let failed = state.clone();
    let spawned = std::thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || {
            if catch_unwind(AssertUnwindSafe(session)).is_err() {
                broken(&state, "la sesión se detuvo por un error interno");
            }
            let _ = finished.send(());
        });
    if let Err(error) = spawned {
        broken(&failed, &format!("no se pudo iniciar la sesión: {error}"));
    }
}

fn broken(state: &DeviceState, why: &str) {
    state.set_typist(None);
    state.set_asker(None);
    state.set_screen(None);
    state.forget_vitals();
    state.set_video(false);
    state.log(why);
    state.publish(Snapshot {
        detail: Some(why.into()),
        ..Snapshot::stage("error")
    });
}

#[cfg(test)]
mod tests {
    use tokio::time::{Duration, Instant, sleep};

    use super::*;
    use crate::{
        account::{State, Status},
        agent::fake,
    };

    const PICTURE: fn() -> AccessUnit = || AccessUnit {
        key: true,
        annexb: vec![0, 0, 0, 1],
    };

    async fn until(what: &str, mut done: impl FnMut() -> bool) {
        let limit = Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(Instant::now() < limit, "never: {what}");
            sleep(Duration::from_millis(20)).await;
        }
    }

    #[test]
    fn data_saving_does_not_reconnect() {
        let off = Entry::default();
        let on = Entry {
            data_saver: true,
            ..off.clone()
        };
        assert!(connection(&off) == connection(&on));
    }

    #[tokio::test]
    async fn ten_start_one_is_removed_and_the_rest_stop_together() {
        let shared = Arc::new(Shared::new());
        shared.set_account(Status {
            state: State::Active { grace_until: None },
            contact_url: None,
        });
        let registry = Arc::new(fake(0, 10));
        let front = Arc::new(Front::bind(0).await.unwrap());
        let fleet = Fleet {
            shared: shared.clone(),
            registry: registry.clone(),
            front,
            replay: Some(Arc::from([PICTURE()])),
        };
        let (stop, stopped) = watch::channel(false);
        let script = async {
            let streaming = |count| {
                let devices = shared.snapshot().devices;
                devices.len() == count && devices.iter().all(|d| d.snapshot.stage == "streaming")
            };
            until("ten", || streaming(10)).await;
            assert_eq!(shared.snapshot().stage, "multiple");
            assert!(shared.snapshot().devices.iter().all(|d| !d.video));

            // The third recording stands for an iPad with a home button.
            let third = shared.device(&registry.list()[2].id).unwrap();
            registry.set_data_saver(&third.id(), true).unwrap();
            until("data saving", || third.kept.reported().data_saver).await;
            let pad = third.kept.reported().vitals;
            assert_eq!(pad.model.as_deref(), Some("iPad12,1"));
            assert_eq!(pad.unlock_supported, Some(true));

            let first = registry.list()[0].id.clone();
            let second = shared.device(&registry.list()[1].id).unwrap();
            registry.remove(&first).unwrap();
            until("nine", || streaming(9)).await;
            assert!(shared.device(&first).is_none());
            // The others were not touched, and still take input.
            let typist = second.typist().unwrap();
            let (done, answer) = oneshot::channel();
            let command = crate::viewer::session::Command::Button("home");
            let request = crate::viewer::session::Request { command, done };
            assert!(typist.try_send(request).is_ok());
            assert!(answer.await.is_ok());
            // A recording reports vitals, gives pictures and can be locked.
            let vitals = second.kept.reported().vitals;
            assert_eq!((vitals.battery, vitals.locked), (Some(64), Some(false)));
            let (reply, picture) = oneshot::channel();
            let asker = second.asker().unwrap();
            assert!(
                asker
                    .try_send(crate::viewer::side::Ask::Thumb(reply))
                    .is_ok()
            );
            assert!(!picture.await.unwrap().is_empty());
            let (done, answer) = oneshot::channel();
            let command = crate::viewer::session::Command::Button("lock");
            let request = crate::viewer::session::Request { command, done };
            assert!(typist.try_send(request).is_ok());
            assert!(answer.await.is_ok());
            assert_eq!(second.kept.reported().vitals.locked, Some(true));
            // Its fake lock screen opens with 123456.
            let (done, answer) = oneshot::channel();
            let pin = crate::secret::Secret::new("123456".into());
            let command = crate::viewer::session::Command::Secret(pin);
            let request = crate::viewer::session::Request { command, done };
            assert!(typist.try_send(request).is_ok());
            assert!(answer.await.is_ok());
            assert_eq!(second.kept.reported().vitals.locked, Some(false));
            assert!(second.watch_screen().is_some());

            let asked = Instant::now();
            stop.send_replace(true);
            asked
        };
        let (asked, ()) = tokio::join!(script, fleet.run(stopped));
        assert!(asked.elapsed() < SHUTDOWN_TIMEOUT, "{:?}", asked.elapsed());
    }

    #[tokio::test]
    async fn a_panic_only_takes_down_its_iphone() {
        let shared = Arc::new(Shared::new());
        let state = shared.add("a1b2c3d4", None);
        shared.add("e5f60718", None);
        let (finished, done) = oneshot::channel();
        spawn(state.clone(), finished, || panic!("boom"));
        done.await.unwrap();
        assert_eq!(state.snapshot().stage, "error");
        let other = shared.device("e5f60718").unwrap();
        assert_eq!(other.snapshot().stage, "starting");
    }
}
