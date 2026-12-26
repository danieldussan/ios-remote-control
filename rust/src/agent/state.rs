//! What the panel sees, and what it can ask each iPhone's session for: `Shared` is the
//! app, `DeviceState` one iPhone. Every change recomposes the message of both.

use std::{
    collections::{HashMap, VecDeque},
    ops::Deref,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError, atomic::AtomicBool},
};

use serde::Serialize;
use tokio::{
    sync::{Notify, mpsc, oneshot, watch},
    time::{Duration, Instant, sleep, timeout},
};

use super::{gate, history, remote};
use crate::{
    account::{self, Status},
    device::{lockdown::DeviceInfo, model},
    stats::{SAMPLE_SECS, report::Path},
    turn::now_ms,
    viewer::{
        decoder::Decoders,
        session::{self, Hub},
        side::Ask,
    },
};

const LOG_LINES: usize = 200;
const READ_WITHIN: Duration = Duration::from_secs(10);
const BUSY_EVERY: Duration = Duration::from_secs(2);
/// How long the Tailscale path of an iPhone is believed.
const PATH_FOR: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Serialize)]
pub struct Device {
    pub name: String,
    pub model: String,
    pub ios: String,
    pub udid: String,
}

impl From<&DeviceInfo> for Device {
    fn from(info: &DeviceInfo) -> Device {
        Device {
            name: info.name.clone(),
            model: info.model.clone(),
            ios: info.ios.clone(),
            udid: info.udid.clone(),
        }
    }
}

/// A secret somebody asked to type, waiting for the owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Pending {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_name: Option<String>,
    /// A passcode confirmation inside an app, not a secret.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub prompt: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Secrets {
    pub owner: bool,
    pub bypass: bool,
    /// Times that turning the bypass off could not be kept; 0 once it is.
    #[serde(skip_serializing_if = "is_zero")]
    pub unsaved: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending: Option<Pending>,
}

fn is_zero(count: &u32) -> bool {
    *count == 0
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Snapshot {
    pub stage: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<Device>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub viewer_port: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub viewer_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub viewer_url: Option<String>,
}

impl Snapshot {
    pub fn stage(stage: &'static str) -> Snapshot {
        Snapshot {
            stage,
            ..Snapshot::default()
        }
    }
}

/// What an iPhone reports about itself.
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct Vitals {
    /// `ProductType`, such as `iPad12,1`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Whether automatic unlock is offered for that model.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unlock_supported: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ios: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub battery: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub charging: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
}

/// One iPhone in the message.
#[derive(Debug, Clone, Serialize)]
pub struct Card {
    pub id: String,
    pub name: Option<String>,
    #[serde(flatten)]
    pub snapshot: Snapshot,
    /// Pictures are flowing.
    pub video: bool,
    /// Streaming, but the link dropped and is being opened again under the same viewer.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub link_down: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub busy: Option<&'static str>,
    #[serde(flatten)]
    pub vitals: Vitals,
    pub auto_unlock: bool,
    pub complete_prompts: bool,
    pub unlock_failed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_activity: Option<u64>,
}

/// `/api/status` and every `/ws` message: `rust/tests/golden/status.json`.
#[derive(Debug, Clone, Serialize)]
pub struct Message {
    /// The only iPhone's own fields; with several just the stage, so that a 1.x
    /// MCP does not pick a wrong one.
    #[serde(flatten)]
    pub top: Snapshot,
    pub devices: Vec<Card>,
    pub account: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secrets: Option<Secrets>,
}

impl Deref for Message {
    type Target = Snapshot;

    fn deref(&self) -> &Snapshot {
        &self.top
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What one iPhone's session publishes and is asked.
pub struct DeviceState {
    pub shared: Arc<Shared>,
    card: Mutex<Card>,
    /// Takes commands for the iPhone while a viewer is up.
    typist: Mutex<Option<mpsc::Sender<session::Request>>>,
    /// Takes requests while a viewer is up.
    asker: Mutex<Option<mpsc::Sender<Ask>>>,
    /// The video of the viewer that is up.
    screen: Mutex<Option<Hub>>,
    /// The last answer of Tailscale, and when.
    path: Mutex<Option<(Instant, Option<Path>)>>,
    /// One unlock at a time.
    pub unlocking: tokio::sync::Mutex<()>,
    /// When `last_activity` last changed in the status.
    pub(super) published: Mutex<Option<Instant>>,
    /// Kept until the wizard is ready for it.
    pub activate: Notify,
    /// Only heard while there is a stream to restart.
    pub restart: Notify,
    pub reconfigure: Notify,
    /// The light mode and the pasteboard guard outlive every viewer.
    pub kept: session::Kept,
}

impl DeviceState {
    pub fn id(&self) -> String {
        locked(&self.card).id.clone()
    }

    pub fn name(&self) -> Option<String> {
        locked(&self.card).name.clone()
    }

    pub fn snapshot(&self) -> Snapshot {
        locked(&self.card).snapshot.clone()
    }

    fn change(&self, edit: impl FnOnce(&mut Card) -> bool) {
        // The card is let go before composing, which takes every card.
        let changed = edit(&mut locked(&self.card));
        if changed {
            self.shared.compose();
        }
    }

    pub fn publish(&self, snapshot: Snapshot) {
        self.change(|card| {
            card.snapshot = snapshot;
            card.link_down = false;
            true
        });
    }

    pub fn set_name(&self, name: Option<String>) {
        self.change(|card| std::mem::replace(&mut card.name, name) != card.name);
    }

    pub fn set_video(&self, video: bool) {
        self.change(|card| std::mem::replace(&mut card.video, video) != video);
    }

    pub fn set_link_down(&self, down: bool) {
        self.change(|card| std::mem::replace(&mut card.link_down, down) != down);
    }

    pub fn set_busy(&self, busy: Option<&'static str>) {
        self.change(|card| std::mem::replace(&mut card.busy, busy) != busy);
    }

    /// Exists while the PIN was typed and the iPhone has not been seen unlocked since.
    pub fn marker(&self) -> Option<PathBuf> {
        self.shared.marker(&self.id())
    }

    /// The status follows the marker.
    pub fn sync_marker(&self) {
        let tried = self.marker().is_some_and(|marker| marker.exists());
        self.set_unlock_failed(tried);
    }

    /// A fresh reading; `None` when the iPhone cannot say.
    pub async fn read_locked(&self) -> Option<bool> {
        let asker = self.asker()?;
        let (reply, answer) = oneshot::channel();
        asker.try_send(Ask::Locked(reply)).ok()?;
        let locked = timeout(READ_WITHIN, answer).await.ok()?.ok()?;
        self.set_locked(locked);
        Some(locked)
    }

    /// A reading taken for an unlock: the status must not wait for the next one.
    pub fn set_locked(&self, locked: bool) {
        let mut vitals = self.kept.reported().vitals;
        vitals.locked = Some(locked);
        self.set_vitals(vitals);
    }

    pub fn set_screen(&self, screen: Option<Hub>) {
        *locked(&self.screen) = screen;
    }

    /// Keeps the video open while held: typing on a lock screen was only tried that way.
    pub fn watch_screen(&self) -> Option<mpsc::Receiver<axum::body::Bytes>> {
        locked(&self.screen)
            .as_ref()
            .map(|hub| hub.subscribe(false))
    }

    /// Pictures are flowing.
    pub fn video(&self) -> bool {
        locked(&self.card).video
    }

    /// Codec string of the open video.
    pub fn codec(&self) -> Option<String> {
        locked(&self.screen).as_ref()?.codec()
    }

    /// How the tailnet reaches `host`.
    pub async fn path(&self, host: &str) -> Option<Path> {
        if let Some((at, path)) = locked(&self.path).clone()
            && at.elapsed() < PATH_FOR
        {
            return path;
        }
        let path = remote::path_to(host).await;
        *locked(&self.path) = Some((Instant::now(), path.clone()));
        path
    }

    pub fn model(&self) -> Option<String> {
        self.kept.reported().vitals.model
    }

    pub fn set_vitals(&self, mut vitals: Vitals) {
        vitals.unlock_supported = vitals.model.as_deref().map(|m| model::way(m).is_some());
        if vitals.locked == Some(false) {
            if let Some(marker) = self.marker() {
                super::unlock::seen_unlocked(&marker);
            }
            self.sync_marker();
        }
        self.kept
            .report(|reported| reported.vitals = vitals.clone());
        self.change(|card| {
            let changed = card.vitals != vitals;
            card.vitals = vitals;
            changed
        });
    }

    /// Without a connection only the model and the iOS version are still known.
    pub fn forget_vitals(&self) {
        let Vitals { model, ios, .. } = self.kept.reported().vitals;
        self.set_vitals(Vitals {
            model,
            ios,
            ..Vitals::default()
        });
    }

    pub fn set_auto_unlock(&self, on: bool) {
        self.kept.report(|reported| reported.auto_unlock = on);
        self.change(|card| {
            let cleared = !on && std::mem::take(&mut card.complete_prompts);
            std::mem::replace(&mut card.auto_unlock, on) != on || cleared
        });
    }

    pub fn set_complete_prompts(&self, on: bool) {
        self.change(|card| std::mem::replace(&mut card.complete_prompts, on) != on);
    }

    pub fn set_unlock_failed(&self, failed: bool) {
        self.kept.report(|reported| reported.unlock_failed = failed);
        self.change(|card| std::mem::replace(&mut card.unlock_failed, failed) != failed);
    }

    /// True if it changed.
    pub fn set_last_activity(&self, at: Option<u64>) -> bool {
        let mut changed = false;
        self.change(|card| {
            changed = std::mem::replace(&mut card.last_activity, at) != at;
            changed
        });
        changed
    }

    pub fn set_typist(&self, typist: Option<mpsc::Sender<session::Request>>) {
        *locked(&self.typist) = typist;
    }

    /// `None` once the viewer is gone.
    pub fn typist(&self) -> Option<mpsc::Sender<session::Request>> {
        locked(&self.typist)
            .clone()
            .filter(|sender| !sender.is_closed())
    }

    pub fn set_asker(&self, asker: Option<mpsc::Sender<Ask>>) {
        *locked(&self.asker) = asker;
    }

    /// `None` once the viewer is gone.
    pub fn asker(&self) -> Option<mpsc::Sender<Ask>> {
        locked(&self.asker)
            .clone()
            .filter(|sender| !sender.is_closed())
    }

    /// Never give this a key, a UDID or typed text.
    pub fn log(&self, line: &str) {
        let kind = model::kind(self.model().as_deref());
        let name = self.name().unwrap_or_else(|| kind.into());
        self.shared.log(&format!("{name}: {line}"));
    }
}

pub struct Shared {
    message: watch::Sender<Message>,
    account: watch::Sender<Status>,
    secrets: Mutex<Option<Secrets>>,
    devices: Mutex<Vec<Arc<DeviceState>>>,
    /// Where the lock files are; `None`: nothing is locked.
    locks: Option<PathBuf>,
    logs: Mutex<VecDeque<String>>,
    /// The open apps that can decode a picture.
    pub decoders: Decoders,
    /// Where the activity files are; `None`: never written.
    pub(super) history: Option<PathBuf>,
    pub(super) keep: AtomicBool,
    /// When each file was written; held while writing or deleting.
    pub(super) saved: Mutex<HashMap<String, Instant>>,
}

impl Default for Shared {
    fn default() -> Shared {
        Shared::new()
    }
}

impl Shared {
    pub fn new() -> Shared {
        let account = Status {
            state: account::State::Checking,
            contact_url: None,
        };
        let starting = Message {
            top: Snapshot::stage("starting"),
            devices: Vec::new(),
            account: account.clone(),
            secrets: None,
        };
        Shared {
            message: watch::channel(starting).0,
            account: watch::Sender::new(account),
            secrets: Mutex::default(),
            devices: Mutex::default(),
            locks: None,
            logs: Mutex::default(),
            decoders: Decoders::default(),
            history: None,
            keep: AtomicBool::new(false),
            saved: Mutex::default(),
        }
    }

    /// With the lock files in `dir`, shared with the MCP processes.
    pub fn locked_in(dir: PathBuf) -> Shared {
        Shared {
            history: Some(dir.with_file_name("activity")),
            locks: Some(dir),
            ..Shared::new()
        }
    }

    /// Keeps `busy` of every connected iPhone up to date. Never returns.
    pub async fn watch_busy(&self) {
        loop {
            sleep(BUSY_EVERY).await;
            let devices = locked(&self.devices).clone();
            for device in devices {
                let connected = device.snapshot().stage == "streaming";
                let busy = connected.then(|| device.kept.person().busy());
                device.set_busy(busy.flatten());
                device.publish_activity();
            }
            self.save_activity(false);
        }
    }

    /// Takes a sample of every iPhone's traffic. Never returns.
    pub async fn watch_stats(&self) {
        loop {
            sleep(Duration::from_secs(SAMPLE_SECS)).await;
            let now = now_ms();
            for device in self.each() {
                device.kept.stats().sample(now);
            }
        }
    }

    pub(super) fn each(&self) -> Vec<Arc<DeviceState>> {
        locked(&self.devices).clone()
    }

    pub fn marker(&self, id: &str) -> Option<PathBuf> {
        let folder = self.locks.as_ref()?.with_file_name("unlock");
        Some(folder.join(format!("{id}.tried")))
    }

    pub fn add(self: &Arc<Self>, id: &str, name: Option<String>) -> Arc<DeviceState> {
        let device = Arc::new(DeviceState {
            shared: self.clone(),
            card: Mutex::new(Card {
                id: id.into(),
                name,
                snapshot: Snapshot::stage("starting"),
                video: false,
                link_down: false,
                busy: None,
                vitals: Vitals::default(),
                auto_unlock: false,
                complete_prompts: false,
                unlock_failed: false,
                last_activity: None,
            }),
            typist: Mutex::default(),
            asker: Mutex::default(),
            screen: Mutex::default(),
            path: Mutex::default(),
            unlocking: tokio::sync::Mutex::default(),
            published: Mutex::default(),
            activate: Notify::new(),
            restart: Notify::new(),
            reconfigure: Notify::new(),
            kept: match &self.locks {
                Some(dir) => session::Kept::locked(dir.clone(), id),
                None => session::Kept::default(),
            }
            .decoding(self.decoders.clone()),
        });
        // Nothing is recorded while the account is closed: it was just erased.
        let account = self.watch_account();
        let open = move || gate::is_open(&account.borrow());
        device.kept.activity().record_only_while(open);
        if let Some(dir) = self.history.as_deref().filter(|_| self.keeps_activity()) {
            device.kept.activity().restore(history::read(dir, id));
        }
        locked(&self.devices).push(device.clone());
        device.sync_marker();
        self.compose();
        device
    }

    pub fn remove(&self, id: &str) {
        locked(&self.devices).retain(|device| device.id() != id);
        self.forget_activity_of(id);
        self.compose();
    }

    pub fn device(&self, id: &str) -> Option<Arc<DeviceState>> {
        locked(&self.devices).iter().find(|d| d.id() == id).cloned()
    }

    /// `None` without any, and with several: a secret never goes to a guess.
    pub fn only(&self) -> Option<Arc<DeviceState>> {
        match &locked(&self.devices)[..] {
            [device] => Some(device.clone()),
            _ => None,
        }
    }

    pub fn several(&self) -> bool {
        locked(&self.devices).len() > 1
    }

    pub fn set_account(&self, status: Status) {
        let status = gate::public(status);
        let changed = self.account.send_if_modified(|current| {
            let changed = *current != status;
            *current = status;
            changed
        });
        if changed {
            self.compose();
        }
    }

    pub fn set_secrets(&self, secrets: Secrets) {
        let mut current = locked(&self.secrets);
        if current.as_ref() == Some(&secrets) {
            return;
        }
        *current = Some(secrets);
        drop(current);
        self.compose();
    }

    /// The only place where the message is put together.
    fn compose(&self) {
        self.message.send_modify(|message| {
            let account = self.account.borrow().clone();
            message.devices = locked(&self.devices)
                .iter()
                .map(|device| locked(&device.card).clone())
                .collect();
            message.top = match &message.devices[..] {
                [only] => only.snapshot.clone(),
                _ if !gate::is_open(&account) => Snapshot::stage("account"),
                [] => Snapshot::stage("starting"),
                _ => Snapshot::stage("multiple"),
            };
            message.account = account;
            message.secrets = locked(&self.secrets).clone();
        });
    }

    pub fn account(&self) -> Status {
        self.account.borrow().clone()
    }

    pub fn watch_account(&self) -> watch::Receiver<Status> {
        self.account.subscribe()
    }

    pub fn snapshot(&self) -> Message {
        self.message.borrow().clone()
    }

    pub fn subscribe(&self) -> watch::Receiver<Message> {
        self.message.subscribe()
    }

    /// Never give this a key, a UDID or typed text.
    pub fn log(&self, line: &str) {
        eprintln!("{line}");
        let mut logs = locked(&self.logs);
        if logs.len() == LOG_LINES {
            logs.pop_front();
        }
        logs.push_back(line.to_string());
    }

    pub fn logs(&self) -> Vec<String> {
        locked(&self.logs).iter().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_lines_are_kept_and_absent_fields_are_omitted() {
        let shared = Shared::new();
        for line in 0..LOG_LINES + 5 {
            shared.log(&line.to_string());
        }
        assert_eq!(shared.logs().len(), LOG_LINES);
        assert_eq!(shared.logs()[0], "5");
        assert_eq!(
            serde_json::to_string(&shared.snapshot()).unwrap(),
            r#"{"stage":"starting","devices":[],"account":{"state":"checking"}}"#
        );
    }

    #[test]
    fn every_snapshot_carries_the_account_and_a_change_of_it_alone_is_sent() {
        let shared = Arc::new(Shared::new());
        let device = shared.add("a1b2c3d4", None);
        let mut snapshots = shared.subscribe();
        let inactive = |url: &str| Status {
            state: account::State::Inactive,
            contact_url: Some(url.into()),
        };
        shared.set_account(inactive("http://example.test"));
        assert!(snapshots.has_changed().unwrap());
        assert_eq!(snapshots.borrow_and_update().stage, "starting");

        device.publish(Snapshot::stage("account"));
        let account = shared.snapshot().account;
        assert_eq!(account.state, account::State::Inactive);
        assert_eq!(account.contact_url, None, "not https");

        shared.set_account(inactive("https://example.test"));
        let account = shared.snapshot().account;
        assert_eq!(account.contact_url.as_deref(), Some("https://example.test"));
        snapshots.borrow_and_update();
        shared.set_account(inactive("https://example.test"));
        assert!(!snapshots.has_changed().unwrap(), "same status, no message");
    }
}

#[cfg(test)]
mod link {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn a_dropped_link_shows_until_it_is_back_or_the_stage_changes() {
        let shared = Arc::new(Shared::new());
        let device = shared.add("a1b2c3d4", None);
        let down =
            || serde_json::to_value(shared.snapshot()).unwrap()["devices"][0]["link_down"].clone();
        device.publish(Snapshot::stage("streaming"));
        assert!(down().is_null());
        device.set_link_down(true);
        assert_eq!(down(), true);
        assert_eq!(shared.snapshot().devices[0].snapshot.stage, "streaming");
        device.set_link_down(false);
        assert!(down().is_null());
        device.set_link_down(true);
        device.publish(Snapshot::stage("reconnecting"));
        assert!(down().is_null());
    }
}

#[cfg(test)]
mod busy {
    use std::sync::Arc;

    use super::*;
    use crate::turn::Turn;

    #[tokio::test(start_paused = true)]
    async fn an_ai_holding_a_connected_iphone_shows_within_2_seconds() {
        let dir = std::env::temp_dir().join(format!("iosrc-busy-{}", uuid::Uuid::new_v4()));
        let shared = Arc::new(Shared::locked_in(dir.clone()));
        let device = shared.add("a1b2c3d4", None);
        device.publish(Snapshot::stage("streaming"));
        let watched = shared.clone();
        tokio::spawn(async move { watched.watch_busy().await });
        let ai = Turn::try_take(&dir, "a1b2c3d4").unwrap().unwrap();
        sleep(Duration::from_secs(3)).await;
        assert_eq!(shared.snapshot().devices[0].busy, Some("ai"));
        drop(ai);
        sleep(Duration::from_secs(2)).await;
        assert_eq!(shared.snapshot().devices[0].busy, None);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
mod golden {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn the_status_of_two_and_of_one_iphone_match_the_contract() {
        let golden: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/golden/status.json")).unwrap();
        let shared = Arc::new(Shared::new());
        let first = shared.add("a1b2c3d4", Some("iPhone de Ana".into()));
        let second = shared.add("e5f60718", None);
        shared.set_account(Status {
            state: account::State::Active { grace_until: None },
            contact_url: None,
        });
        shared.set_secrets(Secrets {
            owner: true,
            bypass: false,
            unsaved: 0,
            pending: Some(Pending {
                id: "p1".into(),
                name: "PIN_CODE".into(),
                device: Some("a1b2c3d4".into()),
                device_name: Some("iPhone de Ana".into()),
                prompt: false,
            }),
        });
        first.publish(Snapshot {
            mode: Some("usb"),
            device: Some(Device {
                name: "iPhone de Ana".into(),
                model: "iPhone17,1".into(),
                ios: "27.2".into(),
                udid: "0000-A".into(),
            }),
            viewer_port: Some(8766),
            viewer_token: Some("t1".into()),
            viewer_url: Some("http://127.0.0.1:8766/d/a1b2c3d4/?t=t1".into()),
            ..Snapshot::stage("streaming")
        });
        first.set_video(true);
        first.set_busy(Some("ai"));
        first.set_vitals(Vitals {
            model: Some("iPhone17,1".into()),
            ios: Some("27.2.1".into()),
            battery: Some(80),
            charging: Some(true),
            locked: Some(false),
            ..Vitals::default()
        });
        first.set_auto_unlock(true);
        first.set_complete_prompts(true);
        first.set_unlock_failed(false);
        first.set_last_activity(Some(1_766_600_000_000));
        second.publish(Snapshot {
            state: Some("no_device"),
            detail: Some(String::new()),
            ..Snapshot::stage("devmode")
        });
        let message = || serde_json::to_value(shared.snapshot()).unwrap();
        assert_eq!(message(), golden);

        shared.remove("e5f60718");
        let one = message();
        for field in [
            "stage",
            "mode",
            "device",
            "viewer_port",
            "viewer_token",
            "viewer_url",
        ] {
            assert_eq!(one[field], golden["devices"][0][field], "{field}");
        }
        assert_eq!(one["devices"], serde_json::json!([golden["devices"][0]]));
    }
}
