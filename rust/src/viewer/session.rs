//! Owns the iPhone: pictures fan out to subscribers, input comes in through a channel.

use std::{
    future::{Future, pending},
    pin::pin,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use anyhow::{Context, bail};
use axum::body::Bytes;

use tokio::{
    sync::{mpsc, oneshot, watch},
    time::{Instant, MissedTickBehavior, interval, timeout},
};
use zeroize::Zeroizing;

use crate::{
    device::{AccessUnit, Device, Input, Stream},
    secret::Secret,
    viewer::codec,
};

/// Pictures waiting for a slow page before its deltas are dropped.
pub const QUEUE: usize = 64;
const KEY: u8 = 0;
const DELTA: u8 = 1;
/// Key picture, and the decoder must be rebuilt first.
const REBUILD: u8 = 2;

const KEY_RETRY: Duration = Duration::from_secs(1);
const KEY_DEADLINE: Duration = Duration::from_secs(10);
/// A healthy stream keeps sending, so this much silence is worth a key frame request.
const SILENCE: Duration = Duration::from_secs(3);
const START_TIMEOUT: Duration = Duration::from_secs(30);
const INPUT_TIMEOUT: Duration = Duration::from_secs(10);
const STOP_TIMEOUT: Duration = Duration::from_secs(1);
/// With `STOP_TIMEOUT` it still fits in the time the agent has to stop.
const CLEAR_ON_EXIT: Duration = Duration::from_millis(500);

struct Subscriber {
    queue: mpsc::Sender<Bytes>,
    need_key: bool,
    /// This page cannot decode HEVC.
    h264: bool,
}

#[derive(Clone)]
pub struct Hub {
    subscribers: Arc<Mutex<Vec<Subscriber>>>,
    codec: Arc<watch::Sender<Option<String>>>,
    /// When a viewer that needs H.264 was last seen.
    h264_seen: Arc<Mutex<Option<Instant>>>,
}

/// Lower ceilings did not make pictures any smaller over mobile data.
const LIGHT_BITRATE: u64 = 600_000;

/// Smaller pictures for a slow link. Outside the `Hub`, which is rebuilt after every dropped
/// link, exactly when this matters.
static LIGHT: AtomicBool = AtomicBool::new(false);

/// Odd while a secret may be on the pasteboard; every paste and clear moves it on.
pub struct PasteboardGuard(AtomicU64);

impl PasteboardGuard {
    pub const fn new() -> PasteboardGuard {
        PasteboardGuard(AtomicU64::new(0))
    }

    pub fn enter(&self) {
        self.0.fetch_or(1, Ordering::SeqCst);
    }

    /// Only after a clear that succeeded.
    pub fn leave(&self) {
        let _ = self
            .0
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| Some(n + (n & 1)));
    }

    pub fn stamp(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }

    /// No secret was on the pasteboard at `before`, nor has been since.
    pub fn untouched_since(&self, before: u64) -> bool {
        before & 1 == 0 && self.stamp() == before
    }
}

impl Default for PasteboardGuard {
    fn default() -> PasteboardGuard {
        PasteboardGuard::new()
    }
}

/// Outside `Held`: the clipboard route has to see it.
pub static PASTEBOARD: PasteboardGuard = PasteboardGuard::new();

/// How long H.264 outlives the last viewer that needs it: every change of codec cuts the
/// picture for everyone, and a page reload or a short network drop must not cause two.
const H264_GRACE: Duration = Duration::from_secs(10);

fn frame(kind: u8, payload: &[u8]) -> Bytes {
    let mut out = Vec::with_capacity(payload.len() + 5);
    out.extend((payload.len() as u32 + 1).to_be_bytes());
    out.push(kind);
    out.extend(payload);
    out.into()
}

impl Default for Hub {
    fn default() -> Hub {
        Hub::new()
    }
}

impl Hub {
    pub fn new() -> Hub {
        Hub {
            subscribers: Arc::default(),
            codec: Arc::new(watch::channel(None).0),
            h264_seen: Arc::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Subscriber>> {
        self.subscribers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub fn light(&self) -> bool {
        LIGHT.load(Ordering::Relaxed)
    }

    /// True if this changed the mode, so the stream has to be opened again.
    pub fn set_light(&self, light: bool) -> bool {
        LIGHT.swap(light, Ordering::Relaxed) != light
    }

    /// The iPhone sends one stream to every viewer, so one that cannot decode HEVC
    /// decides for all of them.
    pub fn needs_h264(&self, now: Instant) -> bool {
        let mut subscribers = self.lock();
        subscribers.retain(|sub| !sub.queue.is_closed());
        let mut seen = self
            .h264_seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if subscribers.iter().any(|sub| sub.h264) {
            *seen = Some(now);
            return true;
        }
        seen.is_some_and(|at| now - at < H264_GRACE)
    }

    pub fn codec(&self) -> Option<String> {
        self.codec.borrow().clone()
    }

    /// Resolves once the first key picture has been seen.
    pub async fn ready(&self) {
        let _ = self.codec.subscribe().wait_for(Option::is_some).await;
    }

    pub fn subscribe(&self, h264: bool) -> mpsc::Receiver<Bytes> {
        let (queue, pictures) = mpsc::channel(QUEUE);
        self.lock().push(Subscriber {
            queue,
            need_key: true,
            h264,
        });
        pictures
    }

    pub fn publish(&self, unit: &AccessUnit) {
        if unit.key
            && let Some(codec) = codec::codec_string(&unit.annexb)
        {
            self.codec.send_if_modified(|current| {
                let changed = current.as_ref() != Some(&codec);
                if changed {
                    *current = Some(codec);
                }
                changed
            });
        }
        self.lock().retain_mut(|sub| {
            if sub.need_key && !unit.key {
                return !sub.queue.is_closed();
            }
            let kind = match (sub.need_key, unit.key) {
                (true, _) => REBUILD,
                (false, true) => KEY,
                (false, false) => DELTA,
            };
            match sub.queue.try_send(frame(kind, &unit.annexb)) {
                Ok(()) => sub.need_key = false,
                Err(mpsc::error::TrySendError::Full(_)) => sub.need_key = true,
                Err(mpsc::error::TrySendError::Closed(_)) => return false,
            }
            true
        });
    }

    /// True while a page that can take pictures is waiting for a key one.
    pub fn wants_key(&self) -> bool {
        let mut subscribers = self.lock();
        subscribers.retain(|sub| !sub.queue.is_closed());
        subscribers
            .iter()
            .any(|sub| sub.need_key && sub.queue.capacity() > 0)
    }

    /// Ends every video response.
    pub fn close(&self) {
        self.lock().clear();
    }

    /// The stream is being replaced: everyone restarts from the next key picture.
    pub fn reset(&self) {
        for sub in self.lock().iter_mut() {
            sub.need_key = true;
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Idle,
    Request,
    Restart,
    Rebuild,
}

/// What to do while a key picture is wanted and has not arrived.
#[derive(Default)]
struct KeyWait {
    since: Option<Instant>,
    requested: Option<Instant>,
    requests: u32,
    restarted: bool,
}

impl KeyWait {
    fn poll(&mut self, wanted: bool, now: Instant) -> Step {
        if !wanted {
            *self = KeyWait::default();
            return Step::Idle;
        }
        let since = *self.since.get_or_insert(now);
        if now - since >= KEY_DEADLINE {
            *self = KeyWait::default();
            return Step::Rebuild;
        }
        if self.requested.is_some_and(|at| now - at < KEY_RETRY) {
            return Step::Idle;
        }
        if self.requests == 2 && !self.restarted {
            self.restarted = true;
            self.requested = None;
            return Step::Restart;
        }
        self.requests += 1;
        self.requested = Some(now);
        Step::Request
    }
}

pub enum Command {
    Touch {
        contact: bool,
        x: u16,
        y: u16,
    },
    Tap {
        x: u16,
        y: u16,
    },
    Keys(Vec<u8>),
    Button(&'static str),
    Paste(String),
    /// Typed or pasted so that it does not stay on the iPhone's pasteboard.
    Secret(Secret),
    /// Drop the connection and open it again.
    Restart,
}

/// `done` is dropped, not answered, when the command is discarded or fails.
pub struct Request {
    pub command: Command,
    pub done: oneshot::Sender<()>,
}

/// What may still be pressed on the iPhone if the link drops now.
#[derive(Default)]
pub struct Held {
    contact: Option<(u16, u16)>,
    keys: bool,
    /// A secret may still be on the pasteboard.
    pasteboard: bool,
}

impl Held {
    /// Before sending: assume the press lands.
    fn begin(&mut self, command: &Command) {
        match command {
            Command::Touch {
                contact: true,
                x,
                y,
            }
            | Command::Tap { x, y } => self.contact = Some((*x, *y)),
            Command::Keys(usages) => self.keys |= !usages.is_empty(),
            Command::Paste(_) => self.keys = true,
            Command::Secret(secret) => {
                self.keys = true;
                self.pasteboard |= secret.digits().is_none();
            }
            Command::Touch { .. } | Command::Button(_) | Command::Restart => {}
        }
    }

    /// After a successful send: forget what it released.
    fn done(&mut self, command: &Command) {
        match command {
            Command::Touch { contact: false, .. } | Command::Tap { .. } => self.contact = None,
            Command::Keys(usages) if usages.is_empty() => self.keys = false,
            Command::Paste(_) => self.keys = false,
            Command::Secret(secret) => {
                self.keys = false;
                if secret.digits().is_none() {
                    self.pasteboard = false;
                }
            }
            _ => {}
        }
    }
}

/// Runs `work` while discarding input, so nothing queued during an outage is replayed.
pub async fn discarding<T>(
    commands: &mut mpsc::Receiver<Request>,
    work: impl Future<Output = T>,
) -> T {
    let discard = async {
        while commands.recv().await.is_some() {}
        pending::<()>().await
    };
    tokio::select! {
        biased;
        () = discard => unreachable!("discard never ends"),
        done = work => done,
    }
}

async fn start_stream(device: &mut Device) -> anyhow::Result<Stream> {
    timeout(START_TIMEOUT, device.start_stream())
        .await
        .context("start stream: timed out")?
}

async fn open(device: &mut Device) -> anyhow::Result<(Stream, Input)> {
    let stream = start_stream(device).await?;
    let input = timeout(START_TIMEOUT, device.input())
        .await
        .context("input services: timed out")
        .and_then(|input| input);
    match input {
        Ok(input) => Ok((stream, input)),
        Err(error) => {
            stop_stream(stream).await;
            Err(error)
        }
    }
}

/// Bounded: shutting down must not wait on a dead link.
async fn stop_stream(stream: Stream) {
    let _ = timeout(STOP_TIMEOUT, stream.stop()).await;
}

enum Event {
    Picture(anyhow::Result<AccessUnit>),
    Act(Step),
}

/// Returns when the viewers need the other codec, which takes a new connection, or on failure.
async fn video(device: &mut Device, slot: &mut Option<Stream>, hub: &Hub) -> anyhow::Result<()> {
    let mut wait = KeyWait::default();
    let mut have_key = false;
    let mut last = Instant::now();
    let mut tick = interval(Duration::from_millis(100));
    loop {
        let stream = slot.as_mut().context("no stream")?;
        let event = {
            // Kept across ticks: dropping it could lose the picture being acknowledged.
            let mut next = pin!(stream.next());
            loop {
                tokio::select! {
                    unit = &mut next => break Event::Picture(unit),
                    _ = tick.tick() => {
                        if hub.needs_h264(Instant::now()) != device.h264 {
                            return Ok(());
                        }
                        let wanted = !have_key || last.elapsed() >= SILENCE || hub.wants_key();
                        let step = wait.poll(wanted, Instant::now());
                        if step != Step::Idle {
                            break Event::Act(step);
                        }
                    }
                }
            }
        };
        match event {
            Event::Picture(unit) => {
                let unit = unit?;
                last = Instant::now();
                if unit.key {
                    have_key = true;
                    wait = KeyWait::default();
                }
                hub.publish(&unit);
            }
            Event::Act(Step::Request) => stream.request_keyframe(),
            Event::Act(Step::Restart) => {
                if let Some(old) = slot.take() {
                    stop_stream(old).await;
                }
                hub.reset();
                have_key = false;
                *slot = Some(start_stream(device).await?);
                last = Instant::now();
            }
            Event::Act(Step::Rebuild) => bail!("no key picture in {KEY_DEADLINE:?}"),
            Event::Act(Step::Idle) => {}
        }
    }
}

async fn apply(input: &mut Input, command: &Command) -> anyhow::Result<()> {
    match command {
        Command::Touch { contact, x, y } => input.touch(*contact, *x, *y).await,
        Command::Tap { x, y } => input.tap(*x, *y).await,
        Command::Keys(usages) => input.keys(usages).await,
        Command::Button(name) => input.button(name).await,
        Command::Paste(text) => input.paste(text).await,
        Command::Secret(secret) => match secret.digits().map(Zeroizing::new) {
            Some(usages) => input.type_keys(&usages).await,
            None => input.paste_secret(secret.expose()).await,
        },
        // Handled by `inputs`: it ends the connection.
        Command::Restart => Ok(()),
    }
}

async fn send(input: &mut Input, held: &mut Held, command: &Command) -> anyhow::Result<()> {
    held.begin(command);
    let pasteboard = held.pasteboard;
    if pasteboard {
        PASTEBOARD.enter();
    }
    timeout(INPUT_TIMEOUT, apply(input, command))
        .await
        .context("input: timed out")??;
    held.done(command);
    if pasteboard && !held.pasteboard {
        PASTEBOARD.leave();
    }
    Ok(())
}

/// Takes a secret left behind off the pasteboard; a failure keeps it on record.
async fn clear_secret(input: &mut Input, held: &mut Held, limit: Duration) -> anyhow::Result<()> {
    if held.pasteboard {
        timeout(limit, input.clear_pasteboard())
            .await
            .context("clear pasteboard: timed out")??;
        held.pasteboard = false;
        PASTEBOARD.leave();
    }
    Ok(())
}

/// Returns when the page asks for a restart, or on failure.
async fn inputs(
    input: &mut Input,
    commands: &mut mpsc::Receiver<Request>,
    held: &mut Held,
) -> anyhow::Result<()> {
    clear_secret(input, held, INPUT_TIMEOUT).await?;
    if let Some((x, y)) = held.contact {
        let release = Command::Touch {
            contact: false,
            x,
            y,
        };
        send(input, held, &release).await?;
    }
    if held.keys {
        send(input, held, &Command::Keys(Vec::new())).await?;
    }
    while let Some(Request { command, done }) = commands.recv().await {
        if matches!(command, Command::Restart) {
            let _ = done.send(());
            return Ok(());
        }
        send(input, held, &command).await?;
        let _ = done.send(());
    }
    pending().await
}

/// Why a session ended without failing.
#[derive(Debug, PartialEq, Eq)]
pub enum Ended {
    /// The page asked to reconnect.
    Restart,
    Stopped,
}

/// Streams and takes input over one connection. Reconnecting is the caller's job.
pub async fn live(
    device: &mut Device,
    hub: &Hub,
    commands: &mut mpsc::Receiver<Request>,
    held: &mut Held,
    stop: &mut watch::Receiver<bool>,
) -> anyhow::Result<Ended> {
    hub.reset();
    device.bitrate_cap = hub.light().then_some(LIGHT_BITRATE);
    device.h264 = hub.needs_h264(Instant::now());
    let (stream, mut input) = tokio::select! {
        opened = discarding(commands, open(device)) => opened?,
        _ = stop.wait_for(|stop| *stop) => return Ok(Ended::Stopped),
    };
    let mut stream = Some(stream);
    let ended = tokio::select! {
        ended = video(device, &mut stream, hub) => ended.map(|()| Ended::Restart),
        ended = inputs(&mut input, commands, held) => ended.map(|()| Ended::Restart),
        _ = stop.wait_for(|stop| *stop) => Ok(Ended::Stopped),
    };
    // `inputs` may have been dropped halfway through a secret.
    let _ = clear_secret(&mut input, held, CLEAR_ON_EXIT).await;
    if let Some(stream) = stream {
        stop_stream(stream).await;
    }
    ended
}

/// Loops a recorded stream at 60 fps in place of the iPhone; input is accepted and ignored.
pub async fn replay(
    units: &[AccessUnit],
    hub: Hub,
    commands: &mut mpsc::Receiver<Request>,
    stop: &mut watch::Receiver<bool>,
) {
    let mut tick = interval(Duration::from_secs(1) / 60);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut at = 0;
    loop {
        tokio::select! {
            _ = tick.tick() => {
                // Like a key frame request: the file starts on one.
                if hub.wants_key() {
                    at = 0;
                }
                hub.publish(&units[at]);
                at = (at + 1) % units.len();
            }
            Some(request) = commands.recv() => {
                if matches!(request.command, Command::Restart) {
                    hub.reset();
                    at = 0;
                }
                let _ = request.done.send(());
            }
            _ = stop.wait_for(|stop| *stop) => return,
        }
    }
}

#[cfg(test)]
mod codec_choice_tests {
    use super::*;

    #[tokio::test]
    async fn one_viewer_without_hevc_decides_and_leaves_a_grace_period() {
        let hub = Hub::new();
        let start = Instant::now();
        let _modern = hub.subscribe(false);
        assert!(!hub.needs_h264(start));
        let old = hub.subscribe(true);
        assert!(hub.needs_h264(start));
        drop(old);
        assert!(hub.needs_h264(start + H264_GRACE / 2));
        assert!(!hub.needs_h264(start + H264_GRACE));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(key: bool) -> AccessUnit {
        AccessUnit {
            key,
            annexb: vec![u8::from(key)],
        }
    }

    fn kinds(queue: &mut mpsc::Receiver<Bytes>) -> Vec<u8> {
        std::iter::from_fn(|| queue.try_recv().ok().map(|f| f[4])).collect()
    }

    #[test]
    fn frames_are_length_prefixed() {
        assert_eq!(&frame(1, b"ab")[..], [0, 0, 0, 3, 1, b'a', b'b']);
    }

    #[test]
    fn a_new_subscriber_gets_nothing_until_a_key_picture() {
        let hub = Hub::new();
        let mut queue = hub.subscribe(false);
        assert!(hub.wants_key());
        hub.publish(&unit(false));
        hub.publish(&unit(true));
        hub.publish(&unit(false));
        hub.publish(&unit(true));
        assert_eq!(kinds(&mut queue), [REBUILD, DELTA, KEY]);
        assert!(!hub.wants_key());
    }

    #[test]
    fn overflow_drops_deltas_until_a_key_picture() {
        let hub = Hub::new();
        let mut queue = hub.subscribe(false);
        hub.publish(&unit(true));
        for _ in 0..QUEUE {
            hub.publish(&unit(false));
        }
        // Full: asking the iPhone for a key picture would be useless.
        assert!(!hub.wants_key());
        assert_eq!(kinds(&mut queue).len(), QUEUE);
        assert!(hub.wants_key());
        hub.publish(&unit(false));
        hub.publish(&unit(true));
        assert_eq!(kinds(&mut queue), [REBUILD]);
    }

    #[test]
    fn closed_subscribers_are_forgotten() {
        let hub = Hub::new();
        drop(hub.subscribe(false));
        assert!(!hub.wants_key());
        assert!(hub.lock().is_empty());
    }

    #[test]
    fn reset_makes_everyone_rebuild() {
        let hub = Hub::new();
        let mut queue = hub.subscribe(false);
        hub.publish(&unit(true));
        hub.reset();
        hub.publish(&unit(false));
        hub.publish(&unit(true));
        assert_eq!(kinds(&mut queue), [REBUILD, REBUILD]);
    }

    #[test]
    fn key_wait_requests_twice_then_restarts_then_rebuilds() {
        let start = Instant::now();
        let mut wait = KeyWait::default();
        let at = |ms| start + Duration::from_millis(ms);
        assert_eq!(wait.poll(true, at(0)), Step::Request);
        assert_eq!(wait.poll(true, at(500)), Step::Idle);
        assert_eq!(wait.poll(true, at(1000)), Step::Request);
        assert_eq!(wait.poll(true, at(2000)), Step::Restart);
        assert_eq!(wait.poll(true, at(2100)), Step::Request);
        assert_eq!(wait.poll(true, at(3100)), Step::Request);
        assert_eq!(wait.poll(true, at(4100)), Step::Request);
        assert_eq!(wait.poll(true, at(10_000)), Step::Rebuild);
    }

    #[test]
    fn key_wait_starts_over_once_nothing_is_wanted() {
        let start = Instant::now();
        let mut wait = KeyWait::default();
        assert_eq!(wait.poll(true, start), Step::Request);
        assert_eq!(wait.poll(false, start), Step::Idle);
        let later = start + Duration::from_secs(60);
        assert_eq!(wait.poll(true, later), Step::Request);
    }

    #[test]
    fn held_presses_survive_a_failed_send_only() {
        let mut held = Held::default();
        let tap = Command::Tap { x: 1, y: 2 };
        held.begin(&tap);
        assert_eq!(held.contact, Some((1, 2)));
        held.done(&tap);
        assert_eq!(held.contact, None);

        let down = Command::Touch {
            contact: true,
            x: 3,
            y: 4,
        };
        held.begin(&down);
        held.done(&down);
        assert_eq!(held.contact, Some((3, 4)));

        let keys = Command::Keys(vec![0x28]);
        held.begin(&keys);
        held.done(&keys);
        assert!(held.keys);
        let none = Command::Keys(Vec::new());
        held.begin(&none);
        held.done(&none);
        assert!(!held.keys);
    }

    #[test]
    fn a_pasted_secret_stays_on_record_until_it_is_typed() {
        let mut held = Held::default();
        let pasted = Command::Secret(Secret::new("clave".into()));
        held.begin(&pasted);
        assert!(held.pasteboard && held.keys);
        // It failed: releasing the keys says nothing about the pasteboard.
        let none = Command::Keys(Vec::new());
        held.begin(&none);
        held.done(&none);
        assert!(held.pasteboard);
        held.done(&pasted);
        assert!(!held.pasteboard && !held.keys);
    }

    #[test]
    fn a_numeric_secret_never_uses_the_pasteboard() {
        let mut held = Held::default();
        let typed = Command::Secret(Secret::new("1234".into()));
        held.begin(&typed);
        assert!(held.keys && !held.pasteboard);
        held.done(&typed);
        assert!(!held.keys);
    }

    #[test]
    fn the_guard_is_dirty_until_a_clear_and_notices_one_in_between() {
        let guard = PasteboardGuard::new();
        let before = guard.stamp();
        assert!(guard.untouched_since(before));
        guard.leave();
        assert!(guard.untouched_since(before));
        guard.enter();
        guard.enter();
        assert!(!guard.untouched_since(before));
        assert!(!guard.untouched_since(guard.stamp()));
        guard.leave();
        assert!(!guard.untouched_since(before));
        assert!(guard.untouched_since(guard.stamp()));
        guard.enter();
        assert!(!guard.untouched_since(guard.stamp()));
    }

    #[tokio::test]
    async fn restart_in_replay_makes_every_page_rebuild() {
        let hub = Hub::new();
        let mut queue = hub.subscribe(false);
        let (commands, mut requests) = mpsc::channel(4);
        let (stop, mut stopped) = watch::channel(false);
        let page = async {
            assert_eq!(queue.recv().await.map(|f| f[4]), Some(REBUILD));
            let (done, answer) = oneshot::channel();
            let command = Command::Restart;
            assert!(commands.send(Request { command, done }).await.is_ok());
            assert!(answer.await.is_ok());
            while queue.recv().await.map(|f| f[4]) != Some(REBUILD) {}
            let _ = stop.send(true);
        };
        let units = [unit(true), unit(false)];
        let source = replay(&units, hub.clone(), &mut requests, &mut stopped);
        let done = timeout(Duration::from_secs(5), async { tokio::join!(source, page) });
        assert!(done.await.is_ok());
    }

    #[tokio::test]
    async fn input_queued_during_an_outage_is_discarded() {
        let (commands, mut queue) = mpsc::channel(4);
        let (done, answer) = oneshot::channel();
        let command = Command::Tap { x: 0, y: 0 };
        assert!(commands.send(Request { command, done }).await.is_ok());
        discarding(&mut queue, tokio::time::sleep(Duration::from_millis(10))).await;
        assert!(answer.await.is_err());
        assert!(queue.try_recv().is_err());
    }
}
