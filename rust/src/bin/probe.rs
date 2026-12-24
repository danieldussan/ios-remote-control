//! Hardware probes of the spike. `stream` and `tap` cut the app's viewer.

use std::{io::Write, path::PathBuf, time::Duration, time::Instant};

use anyhow::{Context, bail};
use ios_viewer::device::{Device, Rctl, Stream, Target};
use serde::Deserialize;

const USAGE: &str = "usage: probe <command> --usb|--network
  tunnel                                   services and ms per step
  screenshot --out FILE [--repeat N]       PNG, ms and size
  stream --secs N --out FILE [--rctl alt]  CUTS THE APP VIEWER
  tap --x N --y N --out FILE               CUTS THE APP VIEWER, sends a tap (0..65535)";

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
            Some(base.join("ios-remote-control/agent.json"))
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

    fn target(&self) -> anyhow::Result<Target> {
        let config = config()?;
        match (self.has("--usb"), self.has("--network")) {
            (true, false) => Ok(Target::Usb { udid: config.udid }),
            (false, true) => Ok(Target::Network {
                host: config.host.context("agent.json has no host")?,
                port: config.port.unwrap_or(49152),
                udid: config.udid.context("agent.json has no udid")?,
            }),
            _ => bail!("pick --usb or --network\n{USAGE}"),
        }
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

/// Opens the stream, taps once, screenshots and stops.
async fn tap(device: &mut Device, x: u16, y: u16, out: &str) -> anyhow::Result<()> {
    let mut stream = start_stream(device).await?;
    let result = {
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
        let pump = async {
            loop {
                stream.next().await?;
            }
        };
        tokio::select! {
            done = actions => done,
            failed = pump => {
                let failed: anyhow::Result<()> = failed;
                failed
            }
            () = tokio::time::sleep(Duration::from_secs(60)) => Err(anyhow::anyhow!("tap probe timed out")),
        }
    };
    stream.stop().await;
    result
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.is_empty() {
        bail!("{USAGE}");
    }
    let command = raw.remove(0);
    let args = Args(raw);
    if !["tunnel", "screenshot", "stream", "tap"].contains(&command.as_str()) {
        bail!("{USAGE}");
    }

    // Validate every argument before touching the iPhone.
    let out = if command == "tunnel" {
        String::new()
    } else {
        args.required::<String>("--out")?
    };
    let secs = if command == "stream" {
        args.required("--secs")?
    } else {
        0
    };
    let (x, y) = if command == "tap" {
        (args.required("--x")?, args.required("--y")?)
    } else {
        (0, 0)
    };
    let target = args.target()?;

    let start = Instant::now();
    let mut device = Device::connect(&target).await?;
    println!(
        "connected: {} ms, {} services",
        start.elapsed().as_millis(),
        device.services()
    );
    for (name, ms) in device.connect_steps() {
        println!("  {name}: {ms} ms");
    }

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
        _ => {}
    }
    Ok(())
}
