//! Owns the iPhone: pictures fan out to subscribers, input comes in through a channel.

use std::{
    cell::Cell,
    future::{Future, pending},
    io,
    path::PathBuf,
    pin::{Pin, pin},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use anyhow::{Context, bail};
use axum::body::Bytes;

use tokio::{
    sync::{Mutex as Gate, MutexGuard as Open, Notify, mpsc, oneshot, watch},
    time::{Instant, MissedTickBehavior, interval, sleep, timeout},
};

use crate::{
    activity::Activity,
    agent::state::Vitals,
    config,
    device::{AccessUnit, Device, Input, Next, Probe, Stream, broken},
    secret::Secret,
    stats::Stats,
    turn::{Person, now_ms},
    viewer::{
        codec,
        decoder::Decoders,
        key_picture::{KeyPicture, Requests},
        level::{Chooser, Level},
        private::Private,
    },
};

/// Pictures waiting for a slow page before its deltas are dropped.
pub const QUEUE: usize = 64;
const KEY: u8 = 0;
const DELTA: u8 = 1;
/// Key picture, and the decoder must be rebuilt first.
const REBUILD: u8 = 2;

const KEY_RETRY: Duration = Duration::from_secs(1);
const KEY_DEADLINE: Duration = Duration::from_secs(10);
/// However slow the link says it is.
const KEY_CEILING: Duration = Duration::from_secs(40);
/// A healthy stream keeps sending, so this much silence is worth a key frame request.
const SILENCE: Duration = Duration::from_secs(3);
const START_TIMEOUT: Duration = Duration::from_secs(30);
const INPUT_TIMEOUT: Duration = Duration::from_secs(10);
const STOP_TIMEOUT: Duration = Duration::from_secs(1);
/// With `STOP_TIMEOUT` it still fits in the time the agent has to stop.
const CLEAR_ON_EXIT: Duration = Duration::from_millis(500);
/// How long the video outlives its last viewer: a reload must not reopen it.
const LINGER: Duration = Duration::from_secs(3);
/// Keeps an unwatched tunnel honest.
const PING_EVERY: Duration = Duration::from_secs(15);
/// A question takes at least three round trips, and a slow link has seconds of each.
const PING_TIMEOUT: Duration = Duration::from_secs(20);
/// A round trip that takes longer gives up on the pictures that wait for it.
const TRIP_LIMIT: Duration = Duration::from_secs(8);
/// Late answers in a row that mean the tunnel is gone.
const PING_MISSES: u32 = 2;
/// A session that failed sooner than this would only fail again in a loop.
const SETTLED: Duration = Duration::from_secs(10);
/// Taps land with no media stream (spike S1), so commands neither open the video
/// nor wait for it. Turning this on also needs `inputs` to wait for a picture.
const INPUT_NEEDS_STREAM: bool = false;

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
    /// When any viewer was last seen.
    seen: Arc<Mutex<Option<Instant>>>,
    subscribed: Arc<Notify>,
    /// Who waits for one key picture without watching.
    captures: Arc<Mutex<Requests>>,
    /// Pictures are flowing.
    video: Arc<watch::Sender<bool>>,
    kept: Kept,
}

/// What the iPhone and the agent last said about it, for both servers.
#[derive(Debug, Default, Clone, serde::Serialize)]
pub struct Reported {
    #[serde(flatten)]
    pub vitals: Vitals,
    pub auto_unlock: bool,
    pub unlock_failed: bool,
}

/// What one iPhone keeps across viewers. Outside the `Hub`, which is rebuilt after
/// every dropped link, exactly when this matters.
#[derive(Clone, Default)]
pub struct Kept {
    /// How much the video may send.
    chooser: Arc<Mutex<Chooser>>,
    /// Outside `Held`: the clipboard route has to see it.
    pasteboard: Arc<PasteboardGuard>,
    /// A person's hold on the iPhone does not end with a viewer.
    person: Arc<Person>,
    reported: Arc<Mutex<Reported>>,
    activity: Arc<Activity>,
    stats: Arc<Stats>,
    private: Private,
    /// The agent's, the same for every iPhone.
    decoders: Decoders,
    /// Where the chosen level is written. The page cannot keep it: inside the app it
    /// is a frame of another origin, and its storage is gone when the app closes.
    level_file: Option<Arc<PathBuf>>,
}

impl Kept {
    /// With the locks and the chosen level of `dir`; the default has none.
    pub fn locked(dir: PathBuf, id: &str) -> Kept {
        let level_file = dir.join(format!("level-{id}"));
        let mut chooser = Chooser::default();
        // `null` is automatic; a missing or broken file is too.
        if let Some(level) = std::fs::read(&level_file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Option<Level>>(&bytes).ok())
        {
            chooser.choose(level);
        }
        Kept {
            chooser: Arc::new(Mutex::new(chooser)),
            person: Arc::new(Person::new(dir, id)),
            level_file: Some(Arc::new(level_file)),
            ..Kept::default()
        }
    }

    fn choose(&self, level: Option<Level>) {
        // Written under the lock: the file follows the order of the choices.
        let mut chooser = self.chooser();
        chooser.choose(level);
        if let Some(file) = &self.level_file
            && let Err(error) = serde_json::to_vec(&level)
                .map_err(anyhow::Error::from)
                .and_then(|bytes| config::write_private(file, &bytes))
        {
            eprintln!("level: {error:#}");
        }
    }

    pub fn decoding(self, decoders: Decoders) -> Kept {
        Kept { decoders, ..self }
    }

    pub fn decoders(&self) -> &Decoders {
        &self.decoders
    }

    pub fn person(&self) -> &Arc<Person> {
        &self.person
    }

    pub fn activity(&self) -> &Activity {
        &self.activity
    }

    pub fn level(&self) -> Level {
        self.chooser().level()
    }

    /// Whether the agent chooses the level.
    pub fn auto(&self) -> bool {
        self.chooser().auto()
    }

    /// The last round trip behind the video, while it is recent.
    pub fn lag(&self) -> Option<Duration> {
        self.chooser().lag(Instant::now())
    }

    fn chooser(&self) -> MutexGuard<'_, Chooser> {
        self.chooser.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn stats(&self) -> &Arc<Stats> {
        &self.stats
    }

    /// Held while something private is typed.
    pub fn private(&self) -> &Private {
        &self.private
    }

    pub fn reported(&self) -> Reported {
        let reported = self.reported.lock();
        reported.unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub(crate) fn report(&self, edit: impl FnOnce(&mut Reported)) {
        let reported = self.reported.lock();
        edit(&mut reported.unwrap_or_else(PoisonError::into_inner));
    }
}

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
        Hub::with(Kept::default())
    }

    pub fn with(kept: Kept) -> Hub {
        Hub {
            subscribers: Arc::default(),
            codec: Arc::new(watch::channel(None).0),
            h264_seen: Arc::default(),
            seen: Arc::default(),
            subscribed: Arc::default(),
            captures: Arc::default(),
            video: Arc::new(watch::Sender::new(false)),
            kept,
        }
    }

    pub fn kept(&self) -> &Kept {
        &self.kept
    }

    pub fn person(&self) -> &Arc<Person> {
        self.kept.person()
    }

    pub fn activity(&self) -> &Activity {
        self.kept.activity()
    }

    pub fn reported(&self) -> Reported {
        self.kept.reported()
    }

    pub fn stats(&self) -> &Stats {
        self.kept.stats()
    }

    pub fn pasteboard(&self) -> &PasteboardGuard {
        &self.kept.pasteboard
    }

    /// Whether any page has the video open.
    pub fn watched(&self) -> bool {
        self.lock().iter().any(|sub| !sub.queue.is_closed())
    }

    /// One key picture the iPhone sends from now on; `hevc` says whether whoever asks
    /// can decode it. A dropped sender means there is none; dropping the receiver
    /// withdraws the request.
    pub fn key_picture(&self, hevc: bool) -> oneshot::Receiver<KeyPicture> {
        let picture = self.captures().add(hevc);
        self.subscribed.notify_one();
        picture
    }

    pub(crate) fn captures(&self) -> MutexGuard<'_, Requests> {
        self.captures.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How long the video has been wanted by nobody: zero while a page watches or a
    /// capture waits, `None` if no page ever did and none does.
    pub fn unwatched(&self, now: Instant) -> Option<Duration> {
        let mut subscribers = self.lock();
        subscribers.retain(|sub| !sub.queue.is_closed());
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        if !subscribers.is_empty() {
            *seen = Some(now);
        }
        // Without touching `seen`: once served, the video does not linger.
        if self.captures().waiting() {
            return Some(Duration::ZERO);
        }
        seen.map(|at| now - at)
    }

    /// Resolves at the next subscriber, or at once after one nobody waited for.
    pub async fn subscribed(&self) {
        self.subscribed.notified().await;
    }

    /// Whether pictures are flowing.
    pub fn video(&self) -> watch::Receiver<bool> {
        self.video.subscribe()
    }

    fn set_video(&self, on: bool) {
        self.video
            .send_if_modified(|video| std::mem::replace(video, on) != on);
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Subscriber>> {
        self.subscribers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub fn level(&self) -> Level {
        self.kept.level()
    }

    /// The open stream is replaced by one of this level as soon as nothing is held.
    /// Turns automatic off.
    pub fn set_level(&self, level: Level) {
        self.kept.choose(Some(level));
    }

    /// Leaves the level to the lag of the video.
    pub fn set_auto(&self) {
        self.kept.choose(None);
    }

    /// The round trip of a connection that carries no video.
    pub(crate) fn idle_trip(&self, taken: Duration) {
        self.kept.stats.latency(taken, now_ms());
        self.kept.chooser().seen(taken);
    }

    fn sampled(&self, taken: Option<Duration>) {
        let changed = self.kept.chooser().sample(Instant::now(), taken);
        if let Some((from, to, queue)) = changed {
            eprintln!("level: {from:?} → {to:?}, queue {} ms", queue.as_millis());
        }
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
        // A capture decides only when no page is there to have its codec changed.
        seen.is_some_and(|at| now - at < H264_GRACE)
            || (subscribers.is_empty() && self.captures().needs_h264())
    }

    pub fn codec(&self) -> Option<String> {
        self.codec.borrow().clone()
    }

    pub fn subscribe(&self, h264: bool) -> mpsc::Receiver<Bytes> {
        let (queue, pictures) = mpsc::channel(QUEUE);
        self.lock().push(Subscriber {
            queue,
            need_key: true,
            h264,
        });
        self.subscribed.notify_one();
        pictures
    }

    pub fn publish(&self, unit: &AccessUnit) {
        self.kept.stats.picture();
        if unit.key
            && let Some(codec) = codec::codec_string(&unit.annexb)
        {
            self.captures().deliver(&codec, &unit.annexb);
            self.codec.send_if_modified(|current| {
                let changed = current.as_ref() != Some(&codec);
                if changed {
                    *current = Some(codec);
                }
                changed
            });
        }
        if unit.key {
            self.set_video(true);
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
        self.captures().clear();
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
    /// `latency` is the last known one of the link: a slow one is given longer.
    fn poll(&mut self, wanted: bool, now: Instant, latency: Option<Duration>) -> Step {
        if !wanted {
            *self = KeyWait::default();
            return Step::Idle;
        }
        let since = *self.since.get_or_insert(now);
        let latency = latency.unwrap_or_default();
        let deadline = (latency * 8).clamp(KEY_DEADLINE, KEY_CEILING);
        if now - since >= deadline {
            *self = KeyWait::default();
            return Step::Rebuild;
        }
        let retry = (latency * 2).clamp(KEY_RETRY, KEY_CEILING);
        if self.requested.is_some_and(|at| now - at < retry) {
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
    /// `contact` comes from a tap: no finger is down, so the next touch is another press.
    tapped: bool,
    keys: bool,
    /// A secret may still be on the pasteboard.
    pasteboard: bool,
}

impl Held {
    fn any(&self) -> bool {
        self.contact.is_some() || self.keys || self.pasteboard
    }

    /// Before sending: assume the press lands.
    fn begin(&mut self, command: &Command) {
        match command {
            Command::Touch {
                contact: true,
                x,
                y,
            } => (self.contact, self.tapped) = (Some((*x, *y)), false),
            Command::Tap { x, y } => (self.contact, self.tapped) = (Some((*x, *y)), true),
            Command::Keys(usages) => self.keys |= !usages.is_empty(),
            Command::Paste(_) => self.keys = true,
            Command::Secret(secret) => {
                self.keys = true;
                self.pasteboard |= secret.keys().is_none();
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
                if secret.keys().is_none() {
                    self.pasteboard = false;
                }
            }
            _ => {}
        }
    }
}

/// A press being sent. Cut off by the end of the session or failed, it is lost all the same.
struct InFlight<'a> {
    stats: &'a Stats,
    landed: bool,
}

impl<'a> InFlight<'a> {
    fn new(stats: &'a Stats) -> Self {
        Self {
            stats,
            landed: false,
        }
    }
}

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        if !self.landed {
            self.stats.input_lost(now_ms());
        }
    }
}

/// Runs `work` while discarding input, so nothing queued during an outage is replayed.
/// Each press thrown away counts as lost: not the other points of a drag, nor letting go.
/// `held` was counted when it was lost in flight.
pub async fn discarding<T>(
    commands: &mut mpsc::Receiver<Request>,
    stats: &Stats,
    held: &Held,
    work: impl Future<Output = T>,
) -> T {
    let mut contact = held.contact.is_some() && !held.tapped;
    let mut keys = usize::from(held.keys);
    let discard = async {
        while let Some(Request { command, .. }) = commands.recv().await {
            let pressed = match &command {
                Command::Touch { contact: down, .. } => {
                    !std::mem::replace(&mut contact, *down) && *down
                }
                Command::Keys(usages) => {
                    std::mem::replace(&mut keys, usages.len()) == 0 && keys > 0
                }
                Command::Restart => false,
                Command::Tap { .. }
                | Command::Button(_)
                | Command::Paste(_)
                | Command::Secret(_) => true,
            };
            if pressed {
                stats.input_lost(now_ms());
            }
        }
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

/// Bounded: shutting down must not wait on a dead link.
async fn stop_stream(stream: Stream) {
    let _ = timeout(STOP_TIMEOUT, stream.stop()).await;
}

enum Event {
    Stream(anyhow::Result<Next>),
    Act(Step),
}

/// Whether there should be video now. `held` is what may still be pressed.
fn should_be_open(open: bool, unwatched: Option<Duration>, held: bool) -> bool {
    match unwatched {
        Some(away) if away.is_zero() => true,
        Some(away) if away < LINGER => open,
        _ => held && (open || INPUT_NEEDS_STREAM),
    }
}

/// Whether the open stream has to give way to one of the wanted level. Never with
/// something pressed: letting go only lands while a stream is open.
fn change_level(open: Level, wanted: Level, held: bool) -> bool {
    open != wanted && !held
}

enum Over<'a> {
    /// The viewers need the other codec, which takes a new connection.
    Codec,
    Unwatched,
    /// Another level was chosen. No input is sent while the guard lives.
    Level(Open<'a, ()>),
}

/// How often automatic measures the lag.
const SAMPLE_EVERY: Duration = Duration::from_secs(2);

/// One round trip at a time behind the video, however many pictures arrive meanwhile.
#[derive(Default)]
struct Sampler {
    flying: Option<Pin<Box<dyn Future<Output = Option<Duration>> + Send>>>,
    asked: Option<Instant>,
}

impl Sampler {
    fn due(&self, now: Instant) -> bool {
        self.flying.is_none() && self.asked.is_none_or(|at| now - at >= SAMPLE_EVERY)
    }

    fn start(
        &mut self,
        now: Instant,
        ask: impl Future<Output = io::Result<Duration>> + Send + 'static,
    ) {
        self.asked = Some(now);
        self.flying = Some(Box::pin(async {
            timeout(TRIP_LIMIT, ask).await.ok()?.ok()
        }));
    }

    /// Dropping this future keeps the round trip in the air.
    async fn taken(&mut self) -> Option<Duration> {
        let Some(flying) = &mut self.flying else {
            return pending().await;
        };
        let taken = flying.await;
        self.flying = None;
        taken
    }
}

/// A failure to stream that is only the failure of captures: nobody else wanted the video.
fn only_captures(hub: &Hub, held: &Cell<bool>) -> bool {
    !hub.watched() && !held.get()
}

/// What the open stream was asked to be.
struct Opened {
    level: Level,
    h264: bool,
}

/// Pumps the open stream until it has to end, or fails.
async fn video<'a>(
    slot: &mut Option<Stream>,
    mut restart: impl AsyncFnMut() -> anyhow::Result<Stream>,
    opened: Opened,
    probe: Option<&Probe>,
    hub: &Hub,
    held: &Cell<bool>,
    gate: &'a Gate<()>,
) -> anyhow::Result<Over<'a>> {
    let mut wait = KeyWait::default();
    // For the captures: the round trip that makes one fresh, whether it was answered in
    // time, and the last key request.
    let (mut answer, mut answers) = mpsc::unbounded_channel();
    let mut round = false;
    let mut asked: Option<Instant> = None;
    let mut have_key = false;
    let mut sampler = Sampler::default();
    let mut last = Instant::now();
    let mut tick = interval(Duration::from_millis(100));
    loop {
        let stream = slot.as_mut().context("no stream")?;
        let event = {
            // Kept across ticks: dropping it could lose the picture being acknowledged.
            let mut next = pin!(stream.next_or(&mut answers));
            loop {
                tokio::select! {
                    next = &mut next => break Event::Stream(next),
                    taken = sampler.taken() => hub.sampled(taken),
                    _ = tick.tick() => {
                        let now = Instant::now();
                        if !should_be_open(true, hub.unwatched(now), held.get()) {
                            return Ok(Over::Unwatched);
                        }
                        if hub.needs_h264(now) != opened.h264 {
                            return Ok(Over::Codec);
                        }
                        // Asked even when a person chose the level, which ignores it: the
                        // iPhone may close a connection left idle.
                        if sampler.due(now)
                            && let Some(probe) = probe.filter(|probe| probe.alive())
                        {
                            sampler.start(now, probe.ask());
                        }
                        // The gate is taken only between two sends.
                        if change_level(opened.level, hub.level(), held.get())
                            && let Ok(shut) = gate.try_lock()
                        {
                            return Ok(Over::Level(shut));
                        }
                        let wanted = !have_key || last.elapsed() >= SILENCE || hub.wants_key();
                        let latency = hub.kept.stats.latency_ms(now_ms());
                        let latency = latency.map(Duration::from_millis);
                        let mut step = wait.poll(wanted, now, latency);
                        let mut captures = hub.captures();
                        if !round && captures.wants_round() {
                            captures.round_started();
                            match probe {
                                Some(probe) => {
                                    round = true;
                                    let (ask, answer) = (probe.ask(), answer.clone());
                                    tokio::spawn(async move {
                                        let in_time = timeout(TRIP_LIMIT, ask).await;
                                        let _ = answer.send(matches!(in_time, Ok(Ok(_))));
                                    });
                                }
                                None => captures.round_failed(),
                            }
                            asked = None;
                        }
                        // Their requests stay out of `wait`: they never restart the stream.
                        let retry = (latency.unwrap_or_default() * 2).max(KEY_RETRY);
                        if step == Step::Idle
                            && captures.waiting()
                            && asked.is_none_or(|at| now - at >= retry)
                        {
                            step = Step::Request;
                        }
                        drop(captures);
                        if step == Step::Request {
                            asked = Some(now);
                        }
                        if step != Step::Idle {
                            break Event::Act(step);
                        }
                    }
                }
            }
        };
        match event {
            Event::Stream(next) => match next? {
                Next::Picture(unit) => {
                    last = Instant::now();
                    if unit.key {
                        have_key = true;
                        wait = KeyWait::default();
                    }
                    hub.publish(&unit);
                }
                Next::Answer(in_time) => {
                    round = false;
                    if in_time {
                        hub.captures().round_answered();
                    } else {
                        hub.captures().round_failed();
                    }
                }
            },
            Event::Act(Step::Request) => stream.request_keyframe(),
            Event::Act(Step::Restart) => {
                if let Some(old) = slot.take() {
                    stop_stream(old).await;
                }
                hub.reset();
                have_key = false;
                hub.captures().freshen();
                // An answer of the old stream's round would vouch for the next one.
                (answer, answers) = mpsc::unbounded_channel();
                round = false;
                match restart().await {
                    Ok(stream) => *slot = Some(stream),
                    Err(error) if !broken(&error) && only_captures(hub, held) => {
                        eprintln!("capture: {error:#}");
                        hub.captures().clear();
                        return Ok(Over::Unwatched);
                    }
                    Err(error) => return Err(error),
                }
                last = Instant::now();
            }
            Event::Act(Step::Rebuild) if only_captures(hub, held) => {
                hub.captures().clear();
                return Ok(Over::Unwatched);
            }
            Event::Act(Step::Rebuild) => bail!("no key picture arrived"),
            Event::Act(Step::Idle) => {}
        }
    }
}

/// Fails when the tunnel is broken, or late [`PING_MISSES`] times in a row.
async fn ping(
    misses: &mut u32,
    ask: impl Future<Output = anyhow::Result<()>>,
) -> anyhow::Result<()> {
    let failed = match timeout(PING_TIMEOUT, ask).await {
        Ok(Ok(())) => {
            *misses = 0;
            return Ok(());
        }
        Ok(Err(error)) if broken(&error) => return Err(error.context("ping")),
        Ok(Err(error)) => error,
        Err(late) => late.into(),
    };
    *misses += 1;
    if *misses >= PING_MISSES {
        return Err(failed.context("ping"));
    }
    Ok(())
}

/// One ping of the iPhone, whose round trip goes to the statistics.
async fn alive(device: &mut Device, hub: &Hub, misses: &mut u32) -> anyhow::Result<()> {
    let ask = async {
        Box::pin(device.language()).await?;
        if let Some(latency) = device.latency() {
            hub.idle_trip(latency);
        }
        Ok(())
    };
    ping(misses, ask).await
}

/// Opens the video while somebody watches, and only then. Returns when it takes
/// a new connection, or on failure.
async fn viewing(
    device: &mut Device,
    slot: &mut Option<Stream>,
    hub: &Hub,
    held: &Cell<bool>,
    gate: &Gate<()>,
) -> anyhow::Result<()> {
    // Kept while one stream is replaced by another.
    let mut shut = None;
    let mut probe: Option<Probe> = None;
    loop {
        let mut beat = pin!(sleep(PING_EVERY));
        let mut misses = 0;
        while !should_be_open(false, hub.unwatched(Instant::now()), held.get()) {
            shut = None;
            probe = None;
            tokio::select! {
                () = hub.subscribed() => {}
                () = &mut beat => {
                    // Somebody who starts watching does not wait for a slow answer.
                    tokio::select! {
                        () = hub.subscribed() => {}
                        pinged = alive(device, hub, &mut misses) => pinged?,
                    }
                    beat.as_mut().reset(Instant::now() + PING_EVERY);
                }
            }
        }
        hub.reset();
        let level = hub.level();
        device.bitrate_cap = level.ceiling();
        device.h264 = hub.needs_h264(Instant::now());
        hub.captures().freshen();
        // Before the stream: opening it holds the tunnel for a round trip.
        if !probe.as_ref().is_some_and(Probe::alive) {
            probe = match timeout(START_TIMEOUT, device.probe()).await {
                Ok(Ok(probe)) => Some(probe),
                Ok(Err(error)) if broken(&error) => return Err(error),
                Ok(Err(error)) => {
                    eprintln!("lag: {error:#}");
                    None
                }
                Err(_) => None,
            };
        }
        match start_stream(device).await {
            Ok(stream) => *slot = Some(stream),
            Err(error) if !broken(&error) && only_captures(hub, held) => {
                eprintln!("capture: {error:#}");
                hub.captures().clear();
                shut = None;
                hub.set_video(false);
                continue;
            }
            Err(error) => return Err(error),
        }
        drop(shut.take());
        let opened = Opened {
            level,
            h264: device.h264,
        };
        let restart = async || start_stream(device).await;
        match video(slot, restart, opened, probe.as_ref(), hub, held, gate).await? {
            Over::Codec => return Ok(()),
            Over::Level(guard) => shut = Some(guard),
            Over::Unwatched => {}
        }
        if let Some(stream) = slot.take() {
            stop_stream(stream).await;
        }
        // Not for a change of level: the unlock would read it as the video being closed.
        if shut.is_none() {
            hub.set_video(false);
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
        Command::Secret(secret) => match secret.keys() {
            Some(keys) => input.type_keys(&keys).await,
            None => input.paste_secret(secret.expose()).await,
        },
        // Handled by `inputs`: it ends the connection.
        Command::Restart => Ok(()),
    }
}

async fn send(
    input: &mut Input,
    guard: &PasteboardGuard,
    held: &mut Held,
    command: &Command,
) -> anyhow::Result<()> {
    held.begin(command);
    let pasteboard = held.pasteboard;
    if pasteboard {
        guard.enter();
    }
    timeout(INPUT_TIMEOUT, apply(input, command))
        .await
        .context("input: timed out")??;
    held.done(command);
    if pasteboard && !held.pasteboard {
        guard.leave();
    }
    Ok(())
}

/// Takes a secret left behind off the pasteboard; a failure keeps it on record.
async fn clear_secret(
    input: &mut Input,
    guard: &PasteboardGuard,
    held: &mut Held,
    limit: Duration,
) -> anyhow::Result<()> {
    if held.pasteboard {
        timeout(limit, input.clear_pasteboard())
            .await
            .context("clear pasteboard: timed out")??;
        held.pasteboard = false;
        guard.leave();
    }
    Ok(())
}

/// Returns when the page asks for a restart, or on failure.
async fn inputs(
    input: &mut Input,
    guard: &PasteboardGuard,
    commands: &mut mpsc::Receiver<Request>,
    held: &mut Held,
    pressed: &Cell<bool>,
    kept: &Kept,
    gate: &Gate<()>,
) -> anyhow::Result<()> {
    clear_secret(input, guard, held, INPUT_TIMEOUT).await?;
    if let Some((x, y)) = held.contact {
        let release = Command::Touch {
            contact: false,
            x,
            y,
        };
        send(input, guard, held, &release).await?;
    }
    if held.keys {
        send(input, guard, held, &Command::Keys(Vec::new())).await?;
    }
    pressed.set(held.any());
    while let Some(Request { command, done }) = commands.recv().await {
        if matches!(command, Command::Restart) {
            let _ = done.send(());
            return Ok(());
        }
        // Here too: whoever asked may hang up while it is being typed.
        let _private = matches!(command, Command::Secret(_)).then(|| kept.private.hold());
        let mut flight = InFlight::new(&kept.stats);
        // Waits out a change of level: without a stream the press would vanish.
        let open = gate.lock().await;
        send(input, guard, held, &command).await?;
        flight.landed = true;
        pressed.set(held.any());
        drop(open);
        let _ = done.send(());
    }
    pending().await
}

/// Whether a failed session is worth connecting again under the same viewer.
pub fn reconnect_here(lasted: Duration) -> bool {
    lasted >= SETTLED
}

/// Why a session ended without failing.
#[derive(Debug, PartialEq, Eq)]
pub enum Ended {
    /// The page asked to reconnect.
    Restart,
    Stopped,
}

/// Takes input over one connection, and streams while watched. Reconnecting is the
/// caller's job.
pub async fn live(
    device: &mut Device,
    hub: &Hub,
    commands: &mut mpsc::Receiver<Request>,
    held: &mut Held,
    stop: &mut watch::Receiver<bool>,
) -> anyhow::Result<Ended> {
    // What was queued meanwhile is applied: the caller discards during a reconnection.
    let input = async {
        timeout(START_TIMEOUT, device.input())
            .await
            .context("input services: timed out")?
    };
    let mut input = tokio::select! {
        input = input => input?,
        _ = stop.wait_for(|stop| *stop) => return Ok(Ended::Stopped),
    };
    hub.kept.chooser().reconnected();
    let guard = hub.pasteboard();
    let pressed = Cell::new(held.any());
    let mut stream = None;
    let gate = Gate::new(());
    let ended = tokio::select! {
        ended = viewing(device, &mut stream, hub, &pressed, &gate) => ended.map(|()| Ended::Restart),
        ended = inputs(&mut input, guard, commands, held, &pressed, &hub.kept, &gate) => ended.map(|()| Ended::Restart),
        _ = stop.wait_for(|stop| *stop) => Ok(Ended::Stopped),
    };
    // `inputs` may have been dropped halfway through a secret.
    let _ = clear_secret(&mut input, guard, held, CLEAR_ON_EXIT).await;
    if let Some(stream) = stream {
        stop_stream(stream).await;
    }
    hub.set_video(false);
    ended
}

/// Loops a recorded stream at 60 fps in place of the iPhone; input is accepted and ignored.
pub async fn replay(
    units: &[AccessUnit],
    hub: Hub,
    commands: &mut mpsc::Receiver<Request>,
    stop: &mut watch::Receiver<bool>,
    mut pressed: impl FnMut(&Command),
) {
    let mut tick = interval(Duration::from_secs(1) / 60);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut at = 0;
    loop {
        tokio::select! {
            _ = tick.tick() => {
                let open = *hub.video.borrow();
                if !should_be_open(open, hub.unwatched(Instant::now()), false) {
                    hub.set_video(false);
                    continue;
                }
                // Like a key frame request: the file starts on one.
                let capture = hub.captures().freshen();
                if capture || hub.wants_key() {
                    at = 0;
                }
                hub.publish(&units[at]);
                hub.kept.stats.replayed(units[at].annexb.len());
                at = (at + 1) % units.len();
            }
            Some(request) = commands.recv() => {
                if matches!(request.command, Command::Restart) {
                    hub.reset();
                    at = 0;
                }
                pressed(&request.command);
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
    fn video_opens_for_a_viewer_and_outlives_them_by_the_grace() {
        let ms = Duration::from_millis;
        // Nobody ever watched.
        assert!(!should_be_open(false, None, false));
        assert!(should_be_open(false, Some(Duration::ZERO), false));
        // They left: what is open stays for the grace, nothing opens.
        assert!(should_be_open(true, Some(LINGER - ms(1)), false));
        assert!(!should_be_open(true, Some(LINGER), false));
        assert!(!should_be_open(false, Some(ms(1)), false));
        // Something still pressed keeps it open, but does not open it.
        assert!(should_be_open(true, Some(LINGER * 2), true));
        assert!(!should_be_open(false, Some(LINGER * 2), true));
    }

    #[tokio::test(start_paused = true)]
    async fn a_hub_knows_how_long_nobody_has_watched() {
        let hub = Hub::new();
        assert_eq!(hub.unwatched(Instant::now()), None);
        let queue = hub.subscribe(false);
        hub.subscribed().await;
        assert_eq!(hub.unwatched(Instant::now()), Some(Duration::ZERO));
        drop(queue);
        tokio::time::advance(LINGER).await;
        assert_eq!(hub.unwatched(Instant::now()), Some(LINGER));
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
        assert_eq!(wait.poll(true, at(0), None), Step::Request);
        assert_eq!(wait.poll(true, at(500), None), Step::Idle);
        assert_eq!(wait.poll(true, at(1000), None), Step::Request);
        assert_eq!(wait.poll(true, at(2000), None), Step::Restart);
        assert_eq!(wait.poll(true, at(2100), None), Step::Request);
        assert_eq!(wait.poll(true, at(3100), None), Step::Request);
        assert_eq!(wait.poll(true, at(4100), None), Step::Request);
        assert_eq!(wait.poll(true, at(10_000), None), Step::Rebuild);
    }

    #[test]
    fn a_slow_link_gets_more_time_for_the_key_picture() {
        let start = Instant::now();
        let mut wait = KeyWait::default();
        let at = |s| start + Duration::from_secs(s);
        let slow = Some(Duration::from_secs(3));
        assert_eq!(wait.poll(true, at(0), slow), Step::Request);
        assert_eq!(wait.poll(true, at(5), slow), Step::Idle);
        assert_eq!(wait.poll(true, at(6), slow), Step::Request);
        assert_eq!(wait.poll(true, at(11), slow), Step::Idle);
        assert_eq!(wait.poll(true, at(12), slow), Step::Restart);
        assert_eq!(wait.poll(true, at(13), slow), Step::Request);
        assert_eq!(wait.poll(true, at(23), slow), Step::Request);
        assert_eq!(wait.poll(true, at(24), slow), Step::Rebuild);
    }

    #[test]
    fn the_wait_for_a_key_picture_has_a_ceiling() {
        let start = Instant::now();
        let mut wait = KeyWait::default();
        let awful = Some(Duration::from_secs(60));
        assert_eq!(wait.poll(true, start, awful), Step::Request);
        assert_eq!(wait.poll(true, start + KEY_CEILING, awful), Step::Rebuild);
    }

    async fn answers_after(seconds: u64) -> anyhow::Result<()> {
        sleep(Duration::from_secs(seconds)).await;
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn one_late_ping_keeps_the_session_and_two_in_a_row_end_it() {
        let mut misses = 0;
        // Slow, but within the limit.
        assert!(ping(&mut misses, answers_after(19)).await.is_ok());
        assert!(ping(&mut misses, answers_after(21)).await.is_ok());
        assert!(ping(&mut misses, answers_after(0)).await.is_ok());
        assert!(ping(&mut misses, answers_after(21)).await.is_ok());
        assert!(ping(&mut misses, answers_after(21)).await.is_err());
    }

    #[tokio::test]
    async fn a_broken_socket_ends_the_session_at_once() {
        let broken = async { Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe).into()) };
        assert!(ping(&mut 0, broken).await.is_err());
        // The tunnel only gave up on this one try.
        let late = async { Err(std::io::Error::from(std::io::ErrorKind::TimedOut).into()) };
        assert!(ping(&mut 0, late).await.is_ok());
    }

    #[test]
    fn a_session_that_fails_at_once_starts_the_whole_flow_over() {
        assert!(!reconnect_here(Duration::from_secs(9)));
        assert!(reconnect_here(Duration::from_secs(10)));
    }

    #[test]
    fn key_wait_starts_over_once_nothing_is_wanted() {
        let start = Instant::now();
        let mut wait = KeyWait::default();
        assert_eq!(wait.poll(true, start, None), Step::Request);
        assert_eq!(wait.poll(false, start, None), Step::Idle);
        let later = start + Duration::from_secs(60);
        assert_eq!(wait.poll(true, later, None), Step::Request);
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
        let pasted = Command::Secret(Secret::new("cla@ve".into()));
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
    fn a_typed_secret_never_uses_the_pasteboard() {
        let mut held = Held::default();
        let typed = Command::Secret(Secret::new("Clave 1234".into()));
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
        let source = replay(&units, hub.clone(), &mut requests, &mut stopped, |_| {});
        let done = timeout(Duration::from_secs(5), async { tokio::join!(source, page) });
        assert!(done.await.is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn a_recording_plays_only_while_somebody_watches() {
        let hub = Hub::new();
        let video = hub.video();
        let (_commands, mut requests) = mpsc::channel(1);
        let (stop, mut stopped) = watch::channel(false);
        let page = async {
            sleep(LINGER).await;
            assert!(!*video.borrow(), "nobody is watching");
            let mut queue = hub.subscribe(false);
            assert!(queue.recv().await.is_some());
            assert!(*video.borrow());
            drop(queue);
            sleep(LINGER / 2).await;
            assert!(*video.borrow(), "still in the grace");
            sleep(LINGER).await;
            assert!(!*video.borrow());
            let _ = stop.send(true);
        };
        let units = [unit(true)];
        let source = replay(&units, hub.clone(), &mut requests, &mut stopped, |_| {});
        tokio::join!(source, page);
    }

    #[tokio::test]
    async fn input_queued_during_an_outage_is_discarded() {
        let (commands, mut queue) = mpsc::channel(4);
        let (done, answer) = oneshot::channel();
        let command = Command::Tap { x: 0, y: 0 };
        assert!(commands.send(Request { command, done }).await.is_ok());
        let (stats, held) = (Stats::default(), Held::default());
        let wait = tokio::time::sleep(Duration::from_millis(10));
        discarding(&mut queue, &stats, &held, wait).await;
        assert!(answer.await.is_err());
        assert!(queue.try_recv().is_err());
    }

    #[tokio::test]
    async fn every_press_thrown_away_is_counted_once() {
        let touch = |contact, x| Command::Touch { contact, x, y: 0 };
        let lost = async |held: Held, sent: Vec<Command>| {
            let (commands, mut queue) = mpsc::channel(32);
            for command in sent {
                let done = oneshot::channel().0;
                assert!(commands.send(Request { command, done }).await.is_ok());
            }
            let stats = Stats::default();
            discarding(&mut queue, &stats, &held, async {}).await;
            stats.report(5, 0).inputs.lost
        };
        let presses = vec![
            Command::Tap { x: 0, y: 0 },
            // A drag is one press, however many points it has.
            touch(true, 1),
            touch(true, 2),
            touch(true, 3),
            touch(false, 3),
            // And so is a key with its modifier, let go one at a time.
            Command::Keys(vec![0xe3]),
            Command::Keys(vec![0xe3, 0x19]),
            Command::Keys(vec![0xe3]),
            Command::Keys(Vec::new()),
            Command::Button("home"),
            Command::Paste("a".into()),
            Command::Restart,
        ];
        assert_eq!(lost(Held::default(), presses).await, 5);
        // What was down when the link dropped is already counted.
        let down = Held {
            contact: Some((1, 0)),
            ..Held::default()
        };
        assert_eq!(lost(down, vec![touch(true, 2), touch(false, 2)]).await, 0);
    }

    #[tokio::test]
    async fn a_send_cut_off_or_failed_is_one_lost_press() {
        let after = async |work: anyhow::Result<()>, cut: bool| {
            let stats = Stats::default();
            let send = async {
                let mut flight = InFlight::new(&stats);
                if cut {
                    pending::<()>().await;
                }
                work?;
                flight.landed = true;
                anyhow::Ok(())
            };
            tokio::select! {
                biased;
                _ = send => {}
                () = async {} => {}
            }
            stats.report(5, 0).inputs.lost
        };
        assert_eq!(after(Ok(()), true).await, 1);
        assert_eq!(after(Ok(()), false).await, 0);
        assert_eq!(after(Err(anyhow::anyhow!("gone")), false).await, 1);
    }

    #[tokio::test]
    async fn the_press_after_a_lost_tap_is_counted_too() {
        for next in [
            Command::Tap { x: 5, y: 5 },
            Command::Touch {
                contact: true,
                x: 5,
                y: 5,
            },
        ] {
            let stats = Stats::default();
            let mut held = Held::default();
            let flight = InFlight::new(&stats);
            held.begin(&Command::Tap { x: 1, y: 2 });
            drop(flight);
            let (commands, mut queue) = mpsc::channel(1);
            let done = oneshot::channel().0;
            assert!(
                commands
                    .send(Request {
                        command: next,
                        done
                    })
                    .await
                    .is_ok()
            );
            discarding(&mut queue, &stats, &held, async {}).await;
            assert_eq!(stats.report(5, 0).inputs.lost, 2);
        }
    }

    #[test]
    fn the_stream_is_reopened_only_for_another_level_with_nothing_held() {
        assert!(change_level(Level::Normal, Level::Light, false));
        assert!(!change_level(Level::Light, Level::Light, false));
        assert!(!change_level(Level::Normal, Level::Light, true));
    }

    #[tokio::test(start_paused = true)]
    async fn a_round_trip_in_the_air_survives_many_pictures() {
        let mut sampler = Sampler::default();
        let now = Instant::now();
        sampler.start(now, async {
            sleep(Duration::from_millis(500)).await;
            Ok(Duration::from_millis(500))
        });
        let mut pictures = 0;
        let taken = loop {
            tokio::select! {
                biased;
                () = sleep(Duration::from_millis(16)) => pictures += 1,
                taken = sampler.taken() => break taken,
            }
        };
        assert!(pictures > 20, "{pictures}");
        assert_eq!(taken, Some(Duration::from_millis(500)));
        assert!(!sampler.due(now + Duration::from_secs(1)));
        assert!(sampler.due(now + SAMPLE_EVERY));
    }

    #[tokio::test(start_paused = true)]
    async fn a_round_trip_that_never_comes_is_given_up() {
        let mut sampler = Sampler::default();
        sampler.start(Instant::now(), pending());
        assert!(!sampler.due(Instant::now() + SAMPLE_EVERY));
        assert_eq!(sampler.taken().await, None);
    }

    #[test]
    fn the_level_outlives_the_hub() {
        let kept = Kept::default();
        Hub::with(kept.clone()).set_level(Level::Light);
        assert_eq!(Hub::with(kept).level(), Level::Light);
    }

    #[test]
    fn a_chosen_level_is_still_there_after_the_app_restarts() {
        let dir = std::env::temp_dir().join(format!("iosrc-level-{}", uuid::Uuid::new_v4()));
        let open = || Hub::with(Kept::locked(dir.clone(), "a1b2c3d4"));
        open().set_level(Level::Light);
        let again = open();
        assert_eq!((again.level(), again.kept().auto()), (Level::Light, false));
        again.set_auto();
        assert!(open().kept().auto());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// The loop that pumps a stream, over a fake tunnel to a slow peer.
#[cfg(test)]
mod tunnel_tests {
    use idevice::{RsdService, lockdown::LockdownClient};

    use super::*;
    use crate::device::fake::{self, Fake};

    const TRIP: Duration = Duration::from_millis(600);

    struct Rig {
        peer: Fake,
        port: u16,
        hub: Hub,
        probe: Probe,
        stream: Option<Stream>,
    }

    async fn rig() -> Rig {
        let (mut adapter, peer) = fake::tunnel(TRIP);
        let video = adapter.bind_udp(0).await.unwrap();
        let port = video.local_port();
        let lockdown = adapter.connect(fake::PORT).await.unwrap();
        let client = <LockdownClient as RsdService>::from_stream(Box::new(lockdown));
        Rig {
            peer,
            port,
            hub: Hub::new(),
            probe: Probe::new(client.await.unwrap()),
            stream: Some(Stream::fake(video)),
        }
    }

    /// Runs the loop beside `test`.
    async fn pumping<T>(rig: &mut Rig, test: impl AsyncFnOnce(&Hub, &mut Fake, u16) -> T) -> T {
        let Rig {
            peer,
            port,
            hub,
            probe,
            stream,
        } = rig;
        let held = Cell::new(false);
        let gate = Gate::new(());
        let restart = async || bail!("no restart");
        let opened = Opened {
            level: hub.level(),
            h264: true,
        };
        let pump = video(stream, restart, opened, Some(probe), hub, &held, &gate);
        tokio::select! {
            ended = pump => panic!("the loop ended: {:?}", ended.map(|_| ()).map_err(|e| format!("{e:#}"))),
            done = test(hub, peer, *port) => done,
        }
    }

    #[tokio::test]
    async fn measuring_the_lag_does_not_stop_the_video() {
        let mut rig = rig().await;
        let mut page = rig.hub.subscribe(true);
        let longest = pumping(&mut rig, async |hub, peer, port| {
            let mut sequence = 0;
            let mut longest = Duration::ZERO;
            let mut last = Instant::now();
            // Long enough for the question of every two seconds to be asked and answered.
            for n in 0..160 {
                for packet in fake::picture(&mut sequence, n == 0, 0) {
                    peer.datagram(port, packet);
                }
                page.recv().await.unwrap();
                longest = longest.max(last.elapsed());
                last = Instant::now();
                sleep(Duration::from_millis(20)).await;
            }
            let lag = hub.kept.chooser().lag(Instant::now()).expect("a lag");
            assert!(lag >= TRIP, "{lag:?}");
            longest
        })
        .await;
        // A stall costs a whole `TRIP` or more; under it there is room for a slow machine.
        assert!(longest < TRIP / 2, "the video waited {longest:?}");
    }

    #[tokio::test]
    async fn a_picture_sent_before_the_answer_is_never_the_fresh_one() {
        let mut rig = rig().await;
        let mut page = rig.hub.subscribe(true);
        let taken = pumping(&mut rig, async |hub, peer, port| {
            let mut sequence = 0;
            let mut send = |tag| fake::picture(&mut sequence, true, tag);
            for packet in send(0) {
                peer.datagram(port, packet);
            }
            page.recv().await.unwrap();
            // Past the first question of the lag, and before the next one.
            sleep(TRIP * 2).await;

            // On their way since before the capture was asked for: many whole ones, and
            // half of one more.
            for _ in 0..20 {
                for packet in send(1) {
                    peer.ahead_of_value(port, packet);
                }
            }
            let mut half = send(1);
            let rest = half.pop().unwrap();
            peer.ahead_of_value(port, half.pop().unwrap());
            let asked = hub.key_picture(true);
            sleep(TRIP + Duration::from_millis(400)).await;
            peer.datagram(port, rest);
            sleep(Duration::from_millis(100)).await;
            for packet in send(2) {
                peer.datagram(port, packet);
            }
            timeout(TRIP, asked)
                .await
                .expect("in time")
                .expect("a picture")
        })
        .await;
        assert_eq!(taken.annexb.last(), Some(&2), "a picture from before");
    }

    #[tokio::test]
    async fn automatic_lowers_a_link_that_was_full_when_it_was_chosen() {
        let mut rig = rig().await;
        let _page = rig.hub.subscribe(true);
        rig.hub.set_level(Level::Normal);
        // What the connection without video took.
        rig.hub.idle_trip(Duration::from_millis(80));
        rig.hub.set_auto();
        let Rig {
            peer,
            port,
            hub,
            probe,
            stream,
        } = &mut rig;
        let held = Cell::new(false);
        let gate = Gate::new(());
        let opened = Opened {
            level: Level::Normal,
            h264: true,
        };
        let restart = async || bail!("no restart");
        let pump = video(stream, restart, opened, Some(probe), hub, &held, &gate);
        // Silence would restart the stream, so pictures keep coming.
        let pictures = async {
            let mut sequence = 0;
            for n in 0..=u32::MAX {
                for packet in fake::picture(&mut sequence, n == 0, 0) {
                    peer.datagram(*port, packet);
                }
                sleep(Duration::from_millis(100)).await;
            }
        };
        let ended = tokio::select! {
            ended = pump => ended,
            () = pictures => unreachable!("pictures never end"),
            () = sleep(Duration::from_secs(20)) => panic!("still {:?}", hub.level()),
        };
        assert!(matches!(ended, Ok(Over::Level(_))));
        assert_eq!(hub.level(), Level::Light);
    }
}
