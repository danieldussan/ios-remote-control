//! Hardware probes of the spike. `stream` and `tap` cut the app's viewer.

use std::{
    cell::Cell,
    collections::BTreeSet,
    io::Write,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
    time::Instant,
};

use anyhow::{Context, anyhow, bail};
use idevice::{
    ReadWrite, RsdService,
    core_device::{
        CallInfoBlob, DisplayServiceClient, ImageFormat, ReportBlock, RtpPacket,
        ScreenCaptureServiceClient, TOUCHSCREEN_STATE_CONTACT, TOUCHSCREEN_STATE_RELEASE,
        UniversalHidServiceClient, build_liveness, build_screen_audio_offer,
        build_start_audio_parameters, is_rtcp,
    },
    dvt::{notifications::NotificationsClient, remote_server::RemoteServerClient},
    os_trace_relay::OsTraceRelayClient,
};
use ios_viewer::{
    device::{Device, Input, Rctl, Stream, Target, ddi, pairing, prompt::is_system, tunnel},
    secret::Secret,
    vault::{SystemStore, Vault, valid_name},
};
use serde::Deserialize;
use tokio::runtime::Handle;
use uuid::Uuid;
use zeroize::Zeroizing;

const USAGE: &str = "usage: probe <command> --usb|--network|--udid X
  --usb      the iPhone of agent.json, by cable
  --network  the iPhone of agent.json, by its network settings
  --udid X   an iPhone by cable; repeatable, and mixes with --network in `many`
  tunnel                                   services and ms per step
  screenshot --out FILE [--repeat N]       PNG, ms and size
  stream --secs N --out FILE [--rctl alt]  CUTS THE APP VIEWER
  tap --x N --y N --out FILE               CUTS THE APP VIEWER, sends a tap (0..65535)
  input-idle --x N --y N --out FILE        tap with no stream, then screenshot
  input-audio --x N --y N --out FILE       CUTS THE APP VIEWER, tap with only audio open
  many --secs N [--video I] [--ping S]     one thread per iPhone; I = the one that streams
  on-demand --x N --y N --repeat N [--out FILE]  CUTS THE APP VIEWER, stream per tap
  wake --out PREFIX [--secs N]             home and swipe up, timed captures; types nothing
  vitals --secs N [--every N]              lock state, battery, iOS; Enter prints a mark
  captures --secs N --out PREFIX [--every N] [--baseline N] [--no-stream]
                                           CUTS THE APP VIEWER unless --no-stream
  prompts --secs N --out FILE              passcode prompt sources; Enter marks, types nothing
  unlock --secret NAME --locked-if KEY=VALUE --wait-home MS --wait-swipe MS
                                           CUTS THE APP VIEWER, TYPES THE PIN, run it once";

/// The fields of the agent's `agent.json` used here.
#[derive(Deserialize)]
struct Config {
    host: Option<String>,
    port: Option<u16>,
    udid: Option<String>,
}

fn config() -> anyhow::Result<Config> {
    let path = std::env::var_os("IOSRC_CONFIG")
        .map(PathBuf::from)
        .or_else(|| {
            let base = std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))?;
            Some(base.join("ares-connect/agent.json"))
        })
        .context("cannot locate agent.json")?;
    let text = std::fs::read_to_string(path).context("cannot read agent.json")?;
    serde_json::from_str(&text).context("invalid agent.json")
}

struct Args(Vec<String>);

impl Args {
    fn has(&self, flag: &str) -> bool {
        self.0.iter().any(|a| a == flag)
    }

    fn value(&self, flag: &str) -> Option<&str> {
        let at = self.0.iter().position(|a| a == flag)?;
        self.0.get(at + 1).map(String::as_str)
    }

    fn required<T: std::str::FromStr>(&self, flag: &str) -> anyhow::Result<T> {
        self.value(flag)
            .and_then(|v| v.parse().ok())
            .with_context(|| format!("{flag} is missing or invalid\n{USAGE}"))
    }

    /// The iPhones named on the command line, in that order. `--network` is always the one
    /// of `agent.json`, the only one whose address is known; `--udid` goes by cable.
    fn targets(&self, config: &Config) -> anyhow::Result<Vec<Target>> {
        let (usb, network) = (self.has("--usb"), self.has("--network"));
        if usb && network {
            bail!("--usb and --network are one or the other\n{USAGE}");
        }
        let mut targets = Vec::new();
        for (at, arg) in self.0.iter().enumerate() {
            match arg.as_str() {
                "--udid" => {
                    let udid = self.0.get(at + 1).filter(|v| !v.starts_with("--"));
                    let udid = udid.context("--udid needs a value")?.clone();
                    targets.push(Target::Usb { udid: Some(udid) });
                }
                "--network" => targets.push(Target::Network {
                    host: config.host.clone().context("agent.json has no host")?,
                    port: config.port.unwrap_or(49152),
                    udid: config.udid.clone().context("agent.json has no udid")?,
                }),
                _ => {}
            }
        }
        if targets.is_empty() {
            if !usb {
                bail!("pick --usb, --network or --udid\n{USAGE}");
            }
            targets.push(Target::Usb {
                udid: config.udid.clone(),
            });
        }
        Ok(targets)
    }
}

/// Screenshots are private screens: owner-only files.
fn create(path: &str) -> anyhow::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    // Windows has no mode bits: the file keeps the folder's permissions.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .open(path)
        .with_context(|| format!("cannot create {path}"))
}

async fn screenshot(device: &mut Device, out: &str) -> anyhow::Result<()> {
    let start = Instant::now();
    let png = device.screenshot().await?;
    println!(
        "screenshot: {} ms, {} bytes",
        start.elapsed().as_millis(),
        png.len()
    );
    create(out)?.write_all(&png)?;
    Ok(())
}

async fn stream(device: &mut Device, secs: u64, out: &str, rctl: Rctl) -> anyhow::Result<()> {
    let mut file = std::io::BufWriter::new(create(out)?);
    let start = Instant::now();
    let mut stream = start_stream(device).await?;
    stream.rctl = rctl;

    let (mut frames, mut keys, mut bytes) = (0u64, 0u64, 0usize);
    let mut gap = Duration::ZERO;
    let mut first = None;
    let mut last = Instant::now();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(secs);
    let result = loop {
        let unit = tokio::select! {
            unit = stream.next() => unit,
            () = tokio::time::sleep_until(deadline) => break Ok(()),
            _ = tokio::signal::ctrl_c() => break Ok(()),
        };
        let unit = match unit {
            Ok(unit) => unit,
            Err(error) => break Err(error),
        };
        // A decodable file has to start on a key picture.
        if first.is_none() {
            if !unit.key {
                stream.request_keyframe();
                continue;
            }
            first = Some(start.elapsed());
        } else {
            gap = gap.max(last.elapsed());
        }
        last = Instant::now();
        frames += 1;
        keys += u64::from(unit.key);
        bytes += unit.annexb.len();
        if let Err(error) = file.write_all(&unit.annexb) {
            break Err(error.into());
        }
    };
    let trailing = last.elapsed();
    stream.stop().await;
    result?;
    file.flush()?;

    let Some(first) = first else {
        bail!("no key picture in {secs} s");
    };
    let span = (last - start).saturating_sub(first).as_secs_f64();
    println!("first key picture: {} ms", first.as_millis());
    println!("frames: {frames}, key: {keys}, bytes: {bytes}");
    println!(
        "fps: {:.1}",
        frames.saturating_sub(1) as f64 / span.max(0.001)
    );
    println!(
        "largest gap: {} ms, silent at the end: {} ms",
        gap.as_millis(),
        trailing.as_millis()
    );
    Ok(())
}

async fn start_stream(device: &mut Device) -> anyhow::Result<Stream> {
    tokio::time::timeout(Duration::from_secs(30), device.start_stream())
        .await
        .context("start stream: no answer in 30 s")?
}

/// Runs `work` while the stream is polled: RTCP only goes out that way.
async fn pumping<T>(
    stream: &mut Stream,
    work: impl Future<Output = anyhow::Result<T>>,
) -> anyhow::Result<T> {
    let pump = async {
        loop {
            stream.next().await?;
        }
    };
    tokio::select! {
        done = work => done,
        failed = pump => {
            let failed: anyhow::Result<T> = failed;
            failed
        }
        () = tokio::time::sleep(Duration::from_secs(60)) => Err(anyhow!("timed out with the stream open")),
    }
}

/// Opens the stream, taps once, screenshots and stops.
async fn tap(device: &mut Device, x: u16, y: u16, out: &str) -> anyhow::Result<()> {
    let mut stream = start_stream(device).await?;
    let actions = async {
        // The HID gate opens once the stream is running.
        tokio::time::sleep(Duration::from_secs(2)).await;
        let mut input = device.input().await?;
        let start = Instant::now();
        input.tap(x, y).await?;
        println!("tap sent: {} ms", start.elapsed().as_millis());
        tokio::time::sleep(Duration::from_secs(1)).await;
        screenshot(device, out).await
    };
    let result = pumping(&mut stream, actions).await;
    stream.stop().await;
    result
}

/// S1: a tap with no media stream at all.
/// Wakes a locked iPhone and swipes up, with no stream. Types nothing.
async fn wake(target: &Target, out: &str, secs: u64) -> anyhow::Result<()> {
    let mut device = connect(target).await?;
    let mut input = device.input().await?;
    let span = Duration::from_secs(secs);
    save_capture(&mut device, &format!("{out}-before"), Instant::now()).await?;
    let start = Instant::now();
    input.button("home").await?;
    captures_for(&mut device, &format!("{out}-home"), start, span).await?;
    let start = Instant::now();
    swipe_up(&mut input).await?;
    captures_for(&mut device, &format!("{out}-swipe"), start, span).await
}

async fn swipe_up(input: &mut Input) -> anyhow::Result<()> {
    for step in 0..=20u16 {
        input.touch(true, 32768, 64500 - step * 2200).await?;
        tokio::time::sleep(Duration::from_millis(12)).await;
    }
    input.touch(false, 32768, 20500).await
}

/// Back to back captures: the first file that shows a screen gives its time.
async fn captures_for(
    device: &mut Device,
    out: &str,
    since: Instant,
    span: Duration,
) -> anyhow::Result<()> {
    while since.elapsed() < span {
        save_capture(device, out, since).await?;
    }
    Ok(())
}

/// The file name carries when the capture was asked for and when it arrived, after `since`.
async fn save_capture(device: &mut Device, out: &str, since: Instant) -> anyhow::Result<()> {
    let asked = since.elapsed().as_millis();
    let image = device.capture().await?;
    let done = since.elapsed().as_millis();
    let kind = if image.starts_with(b"\x89PNG") {
        "png"
    } else {
        "jpg"
    };
    let path = format!("{out}-{asked:05}-{done:05}ms.{kind}");
    create(&path)?.write_all(&image)?;
    println!("{path}: {} ms, {} bytes, {kind}", done - asked, image.len());
    Ok(())
}

/// Name and value of everything a source answered, minus whatever identifies the iPhone.
fn fields(source: &str, value: &plist::Value) -> Vec<(String, String)> {
    let shown = |value: &plist::Value| match value {
        plist::Value::Boolean(v) => v.to_string(),
        plist::Value::Integer(v) => v.to_string(),
        plist::Value::String(v) => v.clone(),
        other => format!("{other:?}"),
    };
    let Some(entries) = value.as_dictionary() else {
        return vec![(source.to_string(), shown(value))];
    };
    entries
        .iter()
        .filter(|(key, _)| {
            let key = key.to_ascii_lowercase();
            !key.contains("udid") && !key.contains("identifier")
        })
        .map(|(key, value)| match value {
            // Nested values are flattened, so their identifiers are dropped too.
            plist::Value::Dictionary(_) => {
                let inner = fields(key, value);
                let inner: Vec<String> = inner.iter().map(|(k, v)| format!("{k}={v}")).collect();
                (key.clone(), format!("{{{}}}", inner.join(", ")))
            }
            _ => (key.clone(), shown(value)),
        })
        .collect()
}

/// `None` when the reading does not have the key: never taken as locked or unlocked.
fn says_locked(reading: &[(String, String)], locked: &(String, String)) -> Option<bool> {
    let (_, value) = reading.iter().find(|(key, _)| *key == locked.0)?;
    Some(*value == locked.1)
}

/// Both sources, each with how long it took. Errors are printed, not fatal.
async fn read_lock(device: &mut Device, start: Instant) -> Vec<(String, String)> {
    let mut all = Vec::new();
    for source in ["getlockstate", "PasswordProtected"] {
        let asked = Instant::now();
        let answer = tokio::time::timeout(Duration::from_secs(10), async {
            match source {
                "getlockstate" => device.lock_state().await,
                _ => device.password_protected().await.map(plist::Value::from),
            }
        })
        .await;
        let shown = match answer {
            Ok(Ok(value)) => {
                let read = fields(source, &value);
                let line: Vec<String> = read.iter().map(|(k, v)| format!("{k}={v}")).collect();
                all.extend(read);
                line.join(", ")
            }
            Ok(Err(error)) => format!("FAILED: {error:#}"),
            Err(_) => "FAILED: no answer in 10 s".into(),
        };
        println!(
            "t={:.1}s {source} ({} ms): {shown}",
            start.elapsed().as_secs_f64(),
            asked.elapsed().as_millis()
        );
    }
    all
}

/// Enter marks the moment of a physical action, to time how long a reading takes to change.
fn on_enter(mark: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        let mut line = String::new();
        while std::io::stdin().read_line(&mut line).is_ok_and(|n| n > 0) {
            mark();
        }
    });
}

/// Stdout and the owner-only file get the same lines.
struct Log {
    start: Instant,
    file: Mutex<std::fs::File>,
}

impl Log {
    fn line(&self, text: &str) {
        let line = format!("t={:.3}s {text}", self.start.elapsed().as_secs_f64());
        println!("{line}");
        if let Ok(mut file) = self.file.lock()
            && let Err(error) = writeln!(file, "{line}")
        {
            eprintln!("cannot write the log file: {error}");
        }
    }
}

/// The system log holds private data: only these lines are kept, the rest is never printed.
fn about_prompts(sender: &str, message: &str) -> bool {
    const NAMES: [&str; 3] = ["coreauthd", "LocalAuthentication", "CoreAuth"];
    if sender.ends_with("SpringBoard") {
        return NAMES.iter().any(|name| message.contains(name))
            || message.to_ascii_lowercase().contains("passcode");
    }
    // `coreauthd` ends in the name; the other two may be anywhere in the path.
    sender.ends_with(NAMES[0]) || NAMES[1..].iter().any(|name| sender.contains(name))
}

/// A source that answers nothing must not hang the others.
async fn answered<T>(work: impl Future<Output = anyhow::Result<T>>) -> anyhow::Result<T> {
    tokio::time::timeout(Duration::from_secs(10), work)
        .await
        .context("no answer in 10 s")?
}

/// P every 500 ms and S every 2 s, on the same `Device`.
async fn poll_prompts(device: &mut Device, log: &Log) {
    let mut seen = BTreeSet::new();
    let (mut processes, mut protected) = (true, true);
    let mut tick = tokio::time::interval(Duration::from_millis(500));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    for round in (0u64..=3).cycle() {
        tick.tick().await;
        if processes {
            let asked = Instant::now();
            match answered(device.processes()).await {
                Ok(now) => {
                    let ms = asked.elapsed().as_millis();
                    let now: BTreeSet<(u32, String)> = now.into_iter().collect();
                    let changes = now
                        .difference(&seen)
                        .map(|p| ('+', p))
                        .chain(seen.difference(&now).map(|p| ('-', p)));
                    for (sign, (pid, path)) in changes {
                        let owner = if is_system(path) { "system" } else { "other" };
                        log.line(&format!("P {sign} pid={pid} {owner} {path} ({ms} ms)"));
                    }
                    seen = now;
                }
                Err(error) => {
                    log.line(&format!("P FAILED: {error:#}"));
                    processes = false;
                }
            }
        }
        if protected && round == 0 {
            let asked = Instant::now();
            match answered(device.password_protected()).await {
                Ok(value) => log.line(&format!(
                    "S PasswordProtected={value} ({} ms)",
                    asked.elapsed().as_millis()
                )),
                Err(error) => {
                    log.line(&format!("S FAILED: {error:#}"));
                    protected = false;
                }
            }
        }
    }
}

/// L, until the connection fails.
async fn follow_log(relay: anyhow::Result<OsTraceRelayClient>, log: &Log) {
    let done: anyhow::Result<()> = async {
        let relay = relay?;
        let mut receiver = answered(async { Ok(relay.start_trace(None).await?) }).await?;
        loop {
            let entry = receiver.next().await?;
            if about_prompts(&entry.filename, &entry.message) {
                log.line(&format!(
                    "L pid={} {}: {:?}",
                    entry.pid, entry.filename, entry.message
                ));
            }
        }
    }
    .await;
    if let Err(error) = done {
        log.line(&format!("L FAILED: {error:#}"));
    }
}

/// N, until the connection fails.
async fn follow_notifications(
    hub: anyhow::Result<RemoteServerClient<Box<dyn ReadWrite>>>,
    log: &Log,
) {
    let done: anyhow::Result<()> = async {
        let mut hub = hub?;
        let mut client = answered(async {
            let mut client = NotificationsClient::new(&mut hub).await?;
            client.start_notifications().await?;
            Ok(client)
        })
        .await?;
        loop {
            let n = client.get_notification().await?;
            log.line(&format!(
                "N {} name={:?} exec={:?} pid={} state={:?}",
                n.notification_type, n.app_name, n.exec_name, n.pid, n.state_description
            ));
        }
    }
    .await;
    if let Err(error) = done {
        log.line(&format!("N FAILED: {error:#}"));
    }
}

/// Spike: prints every source that might show the system passcode prompt. Sends no input.
async fn prompts(device: &mut Device, secs: u64, out: &str) -> anyhow::Result<()> {
    let file = create(out)?;
    // `create` sets the mode only on a new file.
    #[cfg(unix)]
    file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    let log = Arc::new(Log {
        start: Instant::now(),
        file: Mutex::new(file),
    });
    let marks = log.clone();
    on_enter(move || marks.line("MARK"));
    let relay = answered(device.os_trace()).await;
    let hub = answered(device.instruments()).await;
    let sources = async {
        tokio::join!(
            poll_prompts(device, &log),
            follow_log(relay, &log),
            follow_notifications(hub, &log),
        )
    };
    tokio::select! {
        _ = sources => {}
        () = tokio::time::sleep(Duration::from_secs(secs)) => {}
    }
    Ok(())
}

async fn vitals(device: &mut Device, secs: u64, every: u64) -> anyhow::Result<()> {
    let start = Instant::now();
    on_enter(move || println!("t={:.1}s MARK", start.elapsed().as_secs_f64()));
    let deadline = tokio::time::Instant::now() + Duration::from_secs(secs);
    let mut tick = tokio::time::interval(Duration::from_secs(every));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            _ = tick.tick() => {}
            () = tokio::time::sleep_until(deadline) => return Ok(()),
        }
        read_lock(device, start).await;
        let asked = Instant::now();
        let battery = device.battery().await;
        let ios = device.ios().await;
        println!(
            "t={:.1}s battery and iOS ({} ms): {}, {}",
            start.elapsed().as_secs_f64(),
            asked.elapsed().as_millis(),
            match battery {
                Ok((percent, charging)) => format!("percent={percent:?}, charging={charging:?}"),
                Err(error) => format!("battery FAILED: {error:#}"),
            },
            match ios {
                Ok(ios) => format!("iOS={ios}"),
                Err(error) => format!("iOS FAILED: {error:#}"),
            }
        );
    }
}

/// Step 6: one capture every `every` seconds, beside a stream whose frames are counted.
async fn captures(
    device: &mut Device,
    out: &str,
    (baseline, secs, every): (u64, u64, u64),
    streaming: bool,
) -> anyhow::Result<()> {
    let frames = Cell::new(0u64);
    // Started first: the captures borrow the device for as long as they run.
    let stream = if streaming {
        Some(start_stream(device).await?)
    } else {
        None
    };
    let work = async {
        tokio::time::sleep(Duration::from_secs(if streaming { baseline } else { 0 })).await;
        let before = frames.get();
        let start = Instant::now();
        let mut next = tokio::time::Instant::now();
        loop {
            if let Err(error) = save_capture(device, out, start).await {
                println!("capture FAILED: {error:#}");
            }
            next += Duration::from_secs(every);
            if start.elapsed() + Duration::from_secs(every) > Duration::from_secs(secs) {
                break;
            }
            tokio::time::sleep_until(next).await;
        }
        tokio::time::sleep(Duration::from_secs(secs).saturating_sub(start.elapsed())).await;
        anyhow::Ok((before, frames.get() - before, start.elapsed()))
    };
    let Some(mut stream) = stream else {
        work.await?;
        return Ok(());
    };
    let pump = async {
        loop {
            stream.next().await?;
            frames.set(frames.get() + 1);
        }
    };
    let result: anyhow::Result<_> = tokio::select! {
        done = work => done,
        failed = pump => {
            let failed: anyhow::Result<(u64, u64, Duration)> = failed;
            failed
        }
    };
    stream.stop().await;
    let (before, during, span) = result?;
    println!(
        "fps before: {:.1}, during: {:.1}",
        before as f64 / baseline.max(1) as f64,
        during as f64 / span.as_secs_f64().max(0.001)
    );
    Ok(())
}

/// The keypad takes 4 or 6 digits; anything else is some other secret and would be a wrong try.
fn pin_keys(secret: &Secret) -> anyhow::Result<Zeroizing<Vec<(bool, u8)>>> {
    let value = secret.expose();
    if !matches!(value.len(), 4 | 6) || !value.bytes().all(|b| b.is_ascii_digit()) {
        bail!("that secret is not a PIN of 4 or 6 digits: nothing typed");
    }
    secret.keys().context("the PIN cannot be typed")
}

/// Step 5: wake, swipe up, and type the saved PIN, only on a fresh "locked" reading.
async fn unlock(
    target: &Target,
    name: String,
    locked: (String, String),
    (wait_home, wait_swipe): (u64, u64),
) -> anyhow::Result<()> {
    // The key store blocks and may show a system prompt.
    let secret = tokio::task::spawn_blocking(move || {
        Vault::new(Box::new(SystemStore::default()), PathBuf::new()).get(&name)
    })
    .await?
    .map_err(|_| anyhow!("the key store cannot be read"))?
    .context("no secret with that name")?;
    let keys = pin_keys(&secret)?;

    let mut device = connect(target).await?;
    let start = Instant::now();
    if says_locked(&read_lock(&mut device, start).await, &locked) != Some(true) {
        bail!("the reading does not say locked: nothing typed");
    }
    let mut input = device.input().await?;
    input.button("home").await?;
    tokio::time::sleep(Duration::from_millis(wait_home)).await;
    swipe_up(&mut input).await?;
    tokio::time::sleep(Duration::from_millis(wait_swipe)).await;
    drop(input);

    let mut stream = start_stream(&mut device).await?;
    let work = async {
        // The HID gate opens once the stream is running.
        tokio::time::sleep(Duration::from_secs(2)).await;
        let mut input = device.input().await?;
        if says_locked(&read_lock(&mut device, start).await, &locked) != Some(true) {
            bail!("the reading no longer says locked: nothing typed");
        }
        let typing = Instant::now();
        input
            .type_keys(&keys)
            .await
            .map_err(|_| anyhow!("typing failed: look at the iPhone, do not run this again"))?;
        println!("PIN typed: {} ms", typing.elapsed().as_millis());
        let typed = Instant::now();
        while typed.elapsed() < Duration::from_secs(10) {
            if says_locked(&read_lock(&mut device, start).await, &locked) == Some(false) {
                println!("unlocked after {} ms", typed.elapsed().as_millis());
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        bail!("still not unlocked after 10 s: do not run this again, look at the iPhone")
    };
    let result = pumping(&mut stream, work).await;
    stream.stop().await;
    result
}

async fn input_idle(target: &Target, x: u16, y: u16, out: &str) -> anyhow::Result<()> {
    let mut device = connect(target).await?;
    let mut input = device.input().await?;
    input.tap(x, y).await?;
    println!("tap sent without a stream");
    tokio::time::sleep(Duration::from_secs(1)).await;
    screenshot(&mut device, out).await
}

/// S2: a tap with only the audio stream open. `Device` always adds video, so this opens its
/// own tunnel and repeats the audio half of `Stream::start`.
async fn input_audio(target: &Target, x: u16, y: u16, out: &str) -> anyhow::Result<()> {
    let mut tunnel = match target {
        Target::Usb { udid } => Box::pin(tunnel::usb(udid.as_deref())).await?,
        Target::Network { host, port, udid } => {
            let hostname = pairing::hostname()?;
            let pairing = pairing::load(udid, &hostname)?;
            Box::pin(tunnel::network(host, *port, pairing, &hostname)).await?
        }
    };
    let mut display = DisplayServiceClient::connect_rsd(&mut tunnel.adapter, &mut tunnel.handshake)
        .await
        .map_err(|e| anyhow!("display service: {e}"))?;
    let socket = tunnel
        .adapter
        .bind_udp(0)
        .await
        .context("bind audio socket")?;
    let info = CallInfoBlob {
        call_id: 0,
        client_version: 1,
        device_type: "Mac17,7".into(),
        framework_version: "2205.3.1".into(),
        os_version: "25F71".into(),
        device_name: None,
        audio_device_uid: None,
    };
    let offer = build_screen_audio_offer(&Uuid::new_v4().to_string().to_uppercase(), &info)
        .map_err(|e| anyhow!("audio offer: {e}"))?;
    let params = build_start_audio_parameters(
        &tunnel.adapter.host_ip().to_string(),
        socket.local_port(),
        &tunnel.adapter.peer_ip().to_string(),
        50000,
        offer,
        140,
        Uuid::new_v4(),
    );
    let answer = display
        .start_media_stream(params)
        .await
        .map_err(|e| anyhow!("start audio stream: {e}"))?;

    // From here on the device holds a session: stop it on any failure.
    let result = async {
        let config = answer
            .as_dictionary()
            .and_then(|a| a.get("connection")?.as_dictionary())
            .and_then(|c| c.get("streamConfig")?.as_dictionary())
            .context("media answer has no connection.streamConfig")?;
        let number = |name: &str| {
            config
                .get(name)
                .and_then(|v| v.as_unsigned_integer())
                .with_context(|| format!("streamConfig has no {name}"))
        };
        let port = u16::try_from(number("SourcePort")?)?;
        let (ours, theirs) = (number("RemoteSSRC")? as u32, number("LocalSSRC")? as u32);

        // The device reaps a silent receiver: report every second while the tap runs.
        let reports = async {
            let mut tick = tokio::time::interval(Duration::from_secs(1));
            let (mut highest, mut packets) = (0u32, 0u64);
            loop {
                tokio::select! {
                    datagram = socket.recv() => {
                        let data = datagram.context("audio socket")?.data;
                        if !is_rtcp(&data) && let Some(p) = RtpPacket::parse(&data) {
                            highest = u32::from(p.sequence_number);
                            packets += 1;
                        }
                    }
                    _ = tick.tick() => {
                        let block = ReportBlock {
                            source_ssrc: theirs,
                            fraction_lost: 0,
                            cumulative_lost: 0,
                            highest_seq: highest,
                            jitter: 0,
                            lsr: 0,
                            dlsr: 0,
                        };
                        let report = build_liveness(ours, "ios-viewer", &[block]);
                        socket.send_to(port, report).await.context("send RTCP")?;
                        println!("audio report sent, {packets} audio packets so far");
                    }
                }
            }
        };
        let actions = async {
            let mut hid = UniversalHidServiceClient::connect_rsd(
                &mut tunnel.adapter,
                &mut tunnel.handshake,
            )
            .await
            .map_err(|e| anyhow!("touch service: {e}"))?;
            tokio::time::sleep(Duration::from_secs(2)).await;
            hid.send_touchscreen(TOUCHSCREEN_STATE_CONTACT, x, y, None)
                .await?;
            tokio::time::sleep(Duration::from_millis(50)).await;
            hid.send_touchscreen(TOUCHSCREEN_STATE_RELEASE, x, y, None)
                .await?;
            println!("tap sent with audio only");
            tokio::time::sleep(Duration::from_secs(1)).await;
            let mut capture = ScreenCaptureServiceClient::connect_rsd(
                &mut tunnel.adapter,
                &mut tunnel.handshake,
            )
            .await
            .map_err(|e| anyhow!("screen capture service: {e}"))?;
            let png = capture
                .take_screenshot(None, ImageFormat::Png)
                .await
                .map_err(|e| anyhow!("screenshot: {e}"))?;
            create(out)?.write_all(&png)?;
            anyhow::Ok(())
        };
        tokio::select! {
            done = actions => done,
            failed = reports => {
                let failed: anyhow::Result<()> = failed;
                failed
            }
            () = tokio::time::sleep(Duration::from_secs(60)) => Err(anyhow!("audio probe timed out")),
        }
    }
    .await;
    let _ = tokio::time::timeout(Duration::from_secs(5), display.stop_media_stream()).await;
    result
}

/// S4: connected and idle; each round opens the stream, taps and stops.
async fn on_demand(
    target: &Target,
    x: u16,
    y: u16,
    rounds: u32,
    out: Option<&str>,
) -> anyhow::Result<()> {
    let mut device = connect(target).await?;
    for round in 1..=rounds {
        tokio::time::sleep(Duration::from_secs(3)).await;
        let start = Instant::now();
        let mut stream = start_stream(&mut device).await?;
        let started = start.elapsed();
        let result = tokio::time::timeout(Duration::from_secs(30), async {
            while !stream.next().await?.key {
                stream.request_keyframe();
            }
            let key = start.elapsed();
            let tap = async {
                let mut input = device.input().await?;
                input.tap(x, y).await
            };
            pumping(&mut stream, tap).await?;
            anyhow::Ok((key, start.elapsed()))
        })
        .await;
        let stopping = Instant::now();
        stream.stop().await;
        let (key, tapped) = result.context("no key picture in 30 s")??;
        println!(
            "round {round}: start {} ms, key picture +{} ms, tap +{} ms, total {} ms, stop {} ms",
            started.as_millis(),
            (key - started).as_millis(),
            (tapped - key).as_millis(),
            tapped.as_millis(),
            stopping.elapsed().as_millis()
        );
    }
    match out {
        Some(out) => screenshot(&mut device, out).await,
        None => Ok(()),
    }
}

/// The video half of `many`: frames and the longest silence, printed as they happen.
async fn watch(device: &mut Device, name: &str, secs: u64) -> anyhow::Result<()> {
    let mut stream = start_stream(device).await?;
    let start = Instant::now();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(secs);
    let (mut frames, mut gap, mut last, mut keyed) = (0u64, Duration::ZERO, start, false);
    let result = loop {
        let unit = tokio::select! {
            unit = stream.next() => unit,
            () = tokio::time::sleep_until(deadline) => break Ok(()),
        };
        match unit {
            Ok(unit) => {
                keyed |= unit.key;
                if !keyed {
                    stream.request_keyframe();
                }
                let waited = last.elapsed();
                if waited > Duration::from_secs(2) {
                    println!(
                        "{name} t={} s: video back after {} ms",
                        start.elapsed().as_secs(),
                        waited.as_millis()
                    );
                }
                gap = gap.max(waited);
                last = Instant::now();
                frames += 1;
            }
            Err(error) => break Err(error),
        }
    };
    let (span, silent) = (start.elapsed(), last.elapsed());
    stream.stop().await;
    println!(
        "{name} video: {frames} frames, {:.1} fps, largest gap {} ms, silent at the end {} ms, ran {} s",
        frames as f64 / span.as_secs_f64().max(0.001),
        gap.as_millis(),
        silent.as_millis(),
        span.as_secs()
    );
    result
}

/// The idle half of `many`: is the tunnel still there?
async fn ping(device: &mut Device, name: &str, secs: u64, every: u64) -> anyhow::Result<()> {
    let start = Instant::now();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(secs);
    let mut tick = tokio::time::interval(Duration::from_secs(every));
    let (mut pings, mut failures) = (0u32, 0u32);
    loop {
        tokio::select! {
            _ = tick.tick() => {}
            () = tokio::time::sleep_until(deadline) => break,
        }
        pings += 1;
        let sent = Instant::now();
        let failed = match tokio::time::timeout(Duration::from_secs(10), device.language()).await {
            Ok(Ok(_)) => None,
            Ok(Err(error)) => Some(format!("{error:#}")),
            Err(_) => Some("no answer in 10 s".into()),
        };
        let at = start.elapsed().as_secs();
        match failed {
            None => println!(
                "{name} t={at} s: ping ok, {} ms",
                sent.elapsed().as_millis()
            ),
            Some(error) => {
                failures += 1;
                println!("{name} t={at} s: ping FAILED: {error}");
            }
        }
    }
    println!("{name} idle: {pings} pings, {failures} failed");
    Ok(())
}

/// Peak and current RSS, and CPU time, of this process.
fn usage_of_process() -> Option<String> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let memory: Vec<&str> = status
        .lines()
        .filter(|l| l.starts_with("VmHWM") || l.starts_with("VmRSS"))
        .collect();
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    let fields: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
    let ticks: u64 = fields.get(11)?.parse::<u64>().ok()? + fields.get(12)?.parse::<u64>().ok()?;
    // ponytail: Linux only, with its usual 100 ticks a second.
    Some(format!(
        "{}, CPU {:.2} s",
        memory.join(", "),
        ticks as f64 / 100.0
    ))
}

/// S3, S5, S6: every iPhone on its own thread of one process.
fn many(targets: Vec<Target>, secs: u64, video: Option<usize>, every: u64) -> anyhow::Result<()> {
    let threads = targets
        .into_iter()
        .enumerate()
        .map(|(index, target)| {
            let runtime = Handle::current();
            let link = match target {
                Target::Usb { .. } => "usb",
                Target::Network { .. } => "network",
            };
            let name = format!("#{index} {link}");
            std::thread::Builder::new()
                .stack_size(8 << 20)
                .spawn(move || {
                    let done = runtime.block_on(async {
                        let start = Instant::now();
                        let mut device = Device::connect(&target).await?;
                        ddi::ensure(&mut device, &target, &|line| println!("{name} {line}"))
                            .await?;
                        println!("{name} connected: {} ms", start.elapsed().as_millis());
                        if video == Some(index) {
                            watch(&mut device, &name, secs).await
                        } else {
                            ping(&mut device, &name, secs, every).await
                        }
                    });
                    // Printed now: the other iPhones may still have minutes to run.
                    if let Err(error) = &done {
                        println!("{name} FAILED: {error:#}");
                    }
                    done.is_ok()
                })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut ok = true;
    for thread in threads {
        ok &= thread.join().unwrap_or(false);
    }
    println!(
        "process: {}",
        usage_of_process().unwrap_or_else(|| "usage not available".into())
    );
    if !ok {
        bail!("at least one iPhone failed");
    }
    Ok(())
}

async fn connect(target: &Target) -> anyhow::Result<Device> {
    let start = Instant::now();
    let mut device = Device::connect(target).await?;
    // Like the app: mounts the developer image if the iPhone lacks it (needs developer mode).
    ddi::ensure(&mut device, target, &|line| println!("{line}")).await?;
    println!(
        "connected: {} ms, {} services",
        start.elapsed().as_millis(),
        device.services()
    );
    for (name, ms) in device.connect_steps() {
        println!("  {name}: {ms} ms");
    }
    Ok(device)
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.is_empty() {
        bail!("{USAGE}");
    }
    let command = raw.remove(0);
    let args = Args(raw);
    let commands = [
        "tunnel",
        "screenshot",
        "stream",
        "tap",
        "input-idle",
        "input-audio",
        "wake",
        "many",
        "on-demand",
        "vitals",
        "captures",
        "prompts",
        "unlock",
    ];
    if !commands.contains(&command.as_str()) {
        bail!("{USAGE}");
    }

    // Validate every argument before touching the iPhone.
    let out = if ["tunnel", "many", "on-demand", "vitals", "unlock"].contains(&command.as_str()) {
        String::new()
    } else {
        args.required::<String>("--out")?
    };
    let secs = if ["stream", "many", "vitals", "captures", "prompts"].contains(&command.as_str()) {
        args.required("--secs")?
    } else {
        0
    };
    let tapping = ["tap", "input-idle", "input-audio", "on-demand"];
    let (x, y) = if tapping.contains(&command.as_str()) {
        (args.required("--x")?, args.required("--y")?)
    } else {
        (0, 0)
    };
    let mut targets = args.targets(&config()?)?;

    if command == "many" {
        let video = match args.value("--video") {
            Some(_) => Some(args.required::<usize>("--video")?),
            None => None,
        };
        if video.is_some_and(|i| i >= targets.len()) {
            bail!("--video counts from 0, in the order of the iPhones");
        }
        let every = match args.value("--ping") {
            Some(_) => args.required::<u64>("--ping")?.max(1),
            None => 15,
        };
        return many(targets, secs, video, every);
    }
    let (Some(target), true) = (targets.pop(), targets.is_empty()) else {
        bail!("{command} takes one iPhone\n{USAGE}");
    };
    let number = |flag: &str, default: u64| match args.value(flag) {
        Some(_) => args.required::<u64>(flag),
        None => Ok(default),
    };
    match command.as_str() {
        "wake" => return wake(&target, &out, number("--secs", 4)?).await,
        "unlock" => {
            let name: String = args.required("--secret")?;
            if !valid_name(&name) {
                bail!("--secret is the name of a saved secret, never its value");
            }
            let locked = args
                .value("--locked-if")
                .and_then(|v| v.split_once('='))
                .with_context(|| format!("--locked-if KEY=VALUE is missing\n{USAGE}"))?;
            let locked = (locked.0.to_string(), locked.1.to_string());
            let waits = (
                args.required("--wait-home")?,
                args.required("--wait-swipe")?,
            );
            return unlock(&target, name, locked, waits).await;
        }
        "input-idle" => return input_idle(&target, x, y, &out).await,
        "input-audio" => return input_audio(&target, x, y, &out).await,
        "on-demand" => {
            let rounds = args.required("--repeat")?;
            return on_demand(&target, x, y, rounds, args.value("--out")).await;
        }
        _ => {}
    }

    let mut device = connect(&target).await?;

    match command.as_str() {
        "screenshot" => {
            let repeat = args
                .value("--repeat")
                .and_then(|v| v.parse().ok())
                .unwrap_or(1);
            for _ in 0..repeat {
                screenshot(&mut device, &out).await?;
            }
        }
        "stream" => {
            let rctl = match args.value("--rctl") {
                Some("alt") => Rctl::Alternative,
                _ => Rctl::Idevice,
            };
            stream(&mut device, secs, &out, rctl).await?;
        }
        "tap" => tap(&mut device, x, y, &out).await?,
        "prompts" => prompts(&mut device, secs, &out).await?,
        "vitals" => vitals(&mut device, secs, number("--every", 1)?.max(1)).await?,
        "captures" => {
            let times = (
                number("--baseline", 60)?,
                secs,
                number("--every", 20)?.max(1),
            );
            captures(&mut device, &out, times, !args.has("--no-stream")).await?;
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets(line: &str) -> Vec<Target> {
        let args = Args(line.split(' ').map(String::from).collect());
        let config = Config {
            host: Some("a.example".into()),
            port: None,
            udid: Some("A".into()),
        };
        args.targets(&config).unwrap()
    }

    fn usb(udid: &str) -> Target {
        Target::Usb {
            udid: Some(udid.into()),
        }
    }

    fn network(udid: &str) -> Target {
        Target::Network {
            host: "a.example".into(),
            port: 49152,
            udid: udid.into(),
        }
    }

    #[test]
    fn network_and_usb_iphones_mix_in_command_line_order() {
        assert_eq!(targets("--network --udid B"), [network("A"), usb("B")]);
        assert_eq!(targets("--udid B --network"), [usb("B"), network("A")]);
    }

    #[test]
    fn udid_wins_over_agent_json() {
        assert_eq!(targets("--usb --udid B"), [usb("B")]);
        assert_eq!(targets("--udid B"), [usb("B")]);
        assert_eq!(targets("--usb"), [usb("A")]);
        assert_eq!(targets("--network"), [network("A")]);
        assert_eq!(targets("--usb --udid B --udid C"), [usb("B"), usb("C")]);
    }

    #[test]
    fn a_reading_never_shows_an_identifier() {
        let value = plist::Value::Dictionary(plist::Dictionary::from_iter([
            ("passcodeRequired", plist::Value::from(true)),
            ("deviceIdentifier", plist::Value::from("secret-udid")),
            ("UDID", plist::Value::from("secret-udid")),
        ]));
        assert_eq!(
            fields("getlockstate", &value),
            [("passcodeRequired".to_string(), "true".to_string())]
        );
        assert_eq!(
            fields("PasswordProtected", &plist::Value::from(false)),
            [("PasswordProtected".to_string(), "false".to_string())]
        );
    }

    #[test]
    fn only_the_exact_locked_reading_counts_as_locked() {
        let locked = ("passcodeRequired".to_string(), "true".to_string());
        let reading = |key: &str, value: &str| vec![(key.to_string(), value.to_string())];
        assert_eq!(
            says_locked(&reading("passcodeRequired", "true"), &locked),
            Some(true)
        );
        assert_eq!(
            says_locked(&reading("passcodeRequired", "false"), &locked),
            Some(false)
        );
        assert_eq!(says_locked(&reading("other", "true"), &locked), None);
        assert_eq!(says_locked(&[], &locked), None);
    }

    #[test]
    fn only_log_lines_about_authentication_are_kept() {
        let springboard = "/System/Library/CoreServices/SpringBoard.app/SpringBoard";
        for (sender, message) in [
            ("/usr/libexec/coreauthd", "anything"),
            (
                "/System/Library/Frameworks/LocalAuthentication.framework/x",
                "",
            ),
            ("/Applications/CoreAuthUI.app/CoreAuthUI", ""),
            (springboard, "Passcode sheet"),
            (springboard, "request from coreauthd"),
        ] {
            assert!(about_prompts(sender, message), "{sender} {message}");
        }
        for (sender, message) in [
            (springboard, "notification from a chat"),
            ("/usr/sbin/mediaserverd", "passcode coreauthd"),
        ] {
            assert!(!about_prompts(sender, message), "{sender} {message}");
        }
    }

    #[test]
    fn only_a_pin_of_four_or_six_digits_is_typed() {
        for good in ["0129", "012345"] {
            assert_eq!(
                pin_keys(&Secret::new(good.into())).unwrap().len(),
                good.len()
            );
        }
        for bad in ["", "123", "12345", "1234567", "12a4", "hola"] {
            assert!(pin_keys(&Secret::new(bad.into())).is_err(), "{bad}");
        }
    }
}
