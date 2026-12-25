//! A second connection for request/answer work (screenshot, clipboard, language),
//! opened on first use, so a slow answer cannot block input or drop the video.

use std::{
    future::pending,
    time::{Duration, Instant},
};

use anyhow::Context;
use tokio::{
    sync::{mpsc, oneshot},
    time::{MissedTickBehavior, error::Elapsed, interval, timeout},
};

use crate::{
    agent::state::Vitals,
    device::{Device, Target},
    stats::{Reason, Stats},
    turn::now_ms,
};

const ASK_TIMEOUT: Duration = Duration::from_secs(30);
const VITALS_EVERY: Duration = Duration::from_secs(15);

/// Each variant carries its answer; a dropped sender means it failed.
pub enum Ask {
    Screenshot(oneshot::Sender<Vec<u8>>),
    /// Text on the iPhone pasteboard, if it holds any.
    Copied(oneshot::Sender<Option<String>>),
    /// System language of the iPhone, such as `es-CO`.
    Language(oneshot::Sender<String>),
    Vitals(oneshot::Sender<Vitals>),
    /// A fresh reading of the lock; dropped when it cannot be read.
    Locked(oneshot::Sender<bool>),
    /// The screen as fast as the iPhone gives it, to be shrunk.
    Thumb(oneshot::Sender<Vec<u8>>),
}

impl Ask {
    fn abandoned(&self) -> bool {
        match self {
            Ask::Screenshot(reply) => reply.is_closed(),
            Ask::Copied(reply) => reply.is_closed(),
            Ask::Language(reply) => reply.is_closed(),
            Ask::Vitals(reply) => reply.is_closed(),
            Ask::Locked(reply) => reply.is_closed(),
            Ask::Thumb(reply) => reply.is_closed(),
        }
    }
}

/// Neither changes while connected, so both are read once.
#[derive(Default)]
struct Fixed {
    model: Option<String>,
    ios: Option<String>,
}

async fn vitals(device: &mut Device, fixed: &mut Fixed) -> anyhow::Result<Vitals> {
    if fixed.ios.is_none() {
        fixed.ios = Some(Box::pin(device.ios()).await?);
    }
    // Over the network nothing else says it. Without it the rest is still reported.
    if fixed.model.is_none() {
        fixed.model = Box::pin(device.product_type()).await.ok();
    }
    let (battery, charging) = Box::pin(device.battery()).await?;
    Ok(Vitals {
        model: fixed.model.clone(),
        ios: fixed.ios.clone(),
        battery,
        charging,
        // A failed read means unknown, never unlocked.
        locked: device.password_protected().await.ok(),
        ..Vitals::default()
    })
}

/// The size of the image, for the captures.
async fn answer(
    device: &mut Device,
    ask: Ask,
    fixed: &mut Fixed,
    stats: &Stats,
) -> anyhow::Result<usize> {
    let mut size = 0;
    let mut image = |bytes: Vec<u8>| {
        stats.screen(&bytes);
        size = bytes.len();
        bytes
    };
    // A failed send only means the page gave up waiting.
    match ask {
        Ask::Screenshot(reply) => drop(reply.send(image(Box::pin(device.screenshot()).await?))),
        Ask::Copied(reply) => drop(reply.send(Box::pin(device.copied_text()).await?)),
        Ask::Language(reply) => drop(reply.send(Box::pin(device.language()).await?)),
        Ask::Vitals(reply) => drop(reply.send(vitals(device, fixed).await?)),
        Ask::Locked(reply) => drop(reply.send(Box::pin(device.password_protected()).await?)),
        Ask::Thumb(reply) => drop(reply.send(image(Box::pin(device.capture()).await?))),
    }
    Ok(size)
}

async fn serve(
    target: &Target,
    slot: &mut Option<Device>,
    ask: Ask,
    fixed: &mut Fixed,
    stats: &Stats,
) -> anyhow::Result<()> {
    let capture = matches!(ask, Ask::Screenshot(_) | Ask::Thumb(_));
    let vitals = matches!(ask, Ask::Vitals(_));
    let started = Instant::now();
    let answered = async {
        // Taken out so a failed or abandoned request reconnects next time.
        let mut device = match slot.take() {
            Some(device) => device,
            None => Device::connect(target, &stats.meter()).await?,
        };
        let _capturing = capture.then(|| device.meter().capture());
        let size = timeout(ASK_TIMEOUT, answer(&mut device, ask, fixed, stats))
            .await
            .context("timed out")??;
        if let Some(latency) = device.latency().filter(|_| vitals) {
            stats.latency(latency, now_ms());
        }
        *slot = Some(device);
        anyhow::Ok(size)
    }
    .await;
    if capture {
        let result = answered.as_ref().map(|size| *size).map_err(|error| {
            if error.is::<Elapsed>() {
                Reason::Stalled
            } else {
                Reason::Link
            }
        });
        stats.capture(started.elapsed(), result, now_ms());
    }
    answered.map(drop)
}

/// Answers what is asked and, when nothing is, reads the vitals into `report`.
/// Never returns.
pub async fn run(
    target: &Target,
    asks: &mut mpsc::Receiver<Ask>,
    stats: &Stats,
    report: impl Fn(Vitals),
) {
    let mut device = None;
    let mut fixed = Fixed::default();
    let mut due = interval(VITALS_EVERY);
    due.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        let mut own = None;
        let ask = tokio::select! {
            biased;
            ask = asks.recv() => match ask {
                Some(ask) => ask,
                None => break,
            },
            _ = due.tick() => {
                let (reply, answer) = oneshot::channel();
                own = Some(answer);
                Ask::Vitals(reply)
            }
        };
        if ask.abandoned() {
            continue;
        }
        if let Err(error) = serve(target, &mut device, ask, &mut fixed, stats).await {
            eprintln!("request failed: {error:#}");
        }
        if let Some(vitals) = own.and_then(|mut answer| answer.try_recv().ok()) {
            // The link broke while reading the lock: connect again next time.
            if vitals.locked.is_none() {
                device = None;
            }
            report(vitals);
        }
    }
    pending().await
}
