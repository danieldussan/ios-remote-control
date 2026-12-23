//! `ios-viewer`: the live screen and input of one iPhone, served to a browser on this machine.

mod codec;
mod http;
mod session;
mod side;

use std::{io::Read, path::PathBuf, pin::pin, sync::Arc, time::Duration};

use anyhow::{Context, bail, ensure};
use ios_viewer::device::Target;
use serde::Deserialize;
use tokio::{
    net::TcpListener,
    signal::unix::{SignalKind, signal},
    sync::{mpsc, watch},
};

const USAGE: &str = "usage: ios-viewer (--usb | --network | --replay FILE.h265) [--http-port N]";

enum Source {
    Usb,
    Network,
    Replay(PathBuf),
}

struct Options {
    source: Source,
    http_port: u16,
}

fn options(mut args: impl Iterator<Item = String>) -> anyhow::Result<Options> {
    let mut source = None;
    let mut http_port = 0;
    while let Some(arg) = args.next() {
        let chosen = match arg.as_str() {
            "--usb" => Source::Usb,
            "--network" => Source::Network,
            "--replay" => Source::Replay(args.next().context(USAGE)?.into()),
            "--http-port" => {
                http_port = args.next().and_then(|v| v.parse().ok()).context(USAGE)?;
                continue;
            }
            _ => bail!("{USAGE}"),
        };
        ensure!(source.replace(chosen).is_none(), "{USAGE}");
    }
    Ok(Options {
        source: source.context(USAGE)?,
        http_port,
    })
}

/// The fields of the agent's `agent.json` used here.
#[derive(Deserialize, Default)]
struct Config {
    host: Option<String>,
    port: Option<u16>,
    udid: Option<String>,
}

// Errors carry neither the path nor the content: the file identifies the iPhone.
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
    let text = std::fs::read_to_string(path)
        .ok()
        .context("cannot read agent.json")?;
    serde_json::from_str(&text)
        .ok()
        .context("invalid agent.json")
}

/// From `IOSRC_TOKEN`, or random. The flag says it was generated here.
fn token() -> anyhow::Result<(String, bool)> {
    if let Ok(token) = std::env::var("IOSRC_TOKEN") {
        ensure!(
            token.len() >= 16
                && token
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
            "IOSRC_TOKEN needs 16 or more of A-Z a-z 0-9 - _"
        );
        return Ok((token, false));
    }
    let mut random = [0u8; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
    Ok((random.iter().map(|b| format!("{b:02x}")).collect(), true))
}

async fn interrupted() -> anyhow::Result<()> {
    let mut term = signal(SignalKind::terminate())?;
    tokio::select! {
        done = tokio::signal::ctrl_c() => done?,
        _ = term.recv() => {}
    }
    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let options = options(std::env::args().skip(1))?;
    let (token, generated) = token()?;
    let hub = session::Hub::new();
    let (commands, queue) = mpsc::channel(session::QUEUE);
    let (stop, stopped) = watch::channel(false);

    let listener = TcpListener::bind(("127.0.0.1", options.http_port))
        .await
        .context("cannot listen on 127.0.0.1")?;
    let port = listener.local_addr()?.port();

    let target = match &options.source {
        Source::Usb => Some(Target::Usb {
            udid: config().unwrap_or_default().udid,
        }),
        Source::Network => {
            let config = config()?;
            Some(Target::Network {
                host: config.host.context("agent.json has no host")?,
                port: config.port.unwrap_or(49152),
                udid: config.udid.context("agent.json has no udid")?,
            })
        }
        Source::Replay(_) => None,
    };
    let units = match &options.source {
        Source::Replay(file) => {
            let data = std::fs::read(file).context("cannot read the replay file")?;
            let units = codec::pictures(&data);
            ensure!(
                units.first().is_some_and(|u| u.key),
                "the replay file must start on a key picture"
            );
            Some(units)
        }
        _ => None,
    };

    if generated {
        println!("http://127.0.0.1:{port}/?t={token}");
    } else {
        println!("http://127.0.0.1:{port}/?t=$IOSRC_TOKEN");
    }
    let ready = hub.clone();
    tokio::spawn(async move {
        ready.ready().await;
        println!("ready");
    });

    let (asks, requests) = mpsc::channel(4);
    let link = match &options.source {
        Source::Usb => "usb",
        Source::Network => "network",
        Source::Replay(_) => "replay",
    };
    let app = Arc::new(http::App {
        token,
        link,
        hub: hub.clone(),
        commands,
        asks,
    });

    // Not spawned: the futures of `idevice` are not `Send`.
    let source = {
        let target = target.clone();
        async move {
            match (units, target) {
                (Some(units), _) => session::replay(units, hub, queue, stopped).await,
                (None, Some(target)) => session::run(target, hub, queue, stopped).await,
                (None, None) => {}
            }
        }
    };
    let mut source = pin!(source);
    // Not a graceful shutdown: the video response never ends by itself.
    let served = tokio::select! {
        served = axum::serve(listener, http::router(app)) => served.context("HTTP server"),
        done = interrupted() => done,
        () = side::run(target, requests) => Ok(()),
        () = &mut source => bail!("the video source stopped"),
    };
    // Stop the media stream so the app can take the iPhone back.
    let _ = stop.send(true);
    let _ = tokio::time::timeout(Duration::from_secs(10), source).await;
    served
}
