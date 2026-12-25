//! Connections of their own for request/answer work (screenshot, clipboard, language),
//! opened on first use, so a slow answer cannot block input or drop the video.

use std::{
    future::pending,
    time::{Duration, Instant},
};

use anyhow::Context;
use tokio::{
    sync::{mpsc, oneshot},
    time::{MissedTickBehavior, interval, timeout},
};

use crate::{
    agent::state::Vitals,
    device::{
        Device, Target,
        arrival::{arriving, reason},
    },
    stats::{Reason, Stats},
    turn::now_ms,
    viewer::session::Kept,
};

const ASK_TIMEOUT: Duration = Duration::from_secs(30);
const VITALS_EVERY: Duration = Duration::from_secs(15);

/// A capture, or why there is none.
pub type Picture = Result<Vec<u8>, Reason>;

/// Each variant carries its answer; a dropped sender means it failed.
pub enum Ask {
    /// The PNG a person saves.
    Screenshot(oneshot::Sender<Picture>),
    /// The screen as the iPhone encodes it, for the page and the MCP.
    Still(oneshot::Sender<Picture>),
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
    fn picture(&self) -> bool {
        matches!(self, Ask::Screenshot(_) | Ask::Still(_) | Ask::Thumb(_))
    }

    fn abandoned(&self) -> bool {
        match self {
            Ask::Screenshot(reply) | Ask::Still(reply) => reply.is_closed(),
            Ask::Copied(reply) => reply.is_closed(),
            Ask::Language(reply) => reply.is_closed(),
            Ask::Vitals(reply) => reply.is_closed(),
            Ask::Locked(reply) => reply.is_closed(),
            Ask::Thumb(reply) => reply.is_closed(),
        }
    }
}

/// Pictures wait in a queue of their own and everything else in another: a capture may
/// take minutes, and a lock reading is only waited for 10 s.
async fn lanes(
    asks: &mut mpsc::Receiver<Ask>,
    mut picture: impl AsyncFnMut(Ask),
    others: impl AsyncFnOnce(mpsc::Receiver<Ask>),
) {
    let (to_pictures, mut pictures) = mpsc::channel(4);
    let (to_others, queued) = mpsc::channel(4);
    // A full queue drops the ask, which tells whoever sent it that it failed.
    let sort = async move {
        while let Some(ask) = asks.recv().await {
            let lane = if ask.picture() {
                &to_pictures
            } else {
                &to_others
            };
            let _ = lane.try_send(ask);
        }
    };
    let shots = async {
        while let Some(ask) = pictures.recv().await {
            if !ask.abandoned() {
                picture(ask).await;
            }
        }
    };
    tokio::join!(sort, shots, others(queued));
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
    let power = Box::pin(device.battery_and_lock()).await?;
    Ok(Vitals {
        model: fixed.model.clone(),
        ios: fixed.ios.clone(),
        battery: power.battery,
        charging: power.charging,
        // A failed read means unknown, never unlocked.
        locked: power.locked,
        ..Vitals::default()
    })
}

async fn answer(device: &mut Device, ask: Ask, fixed: &mut Fixed) -> anyhow::Result<()> {
    // A failed send only means the page gave up waiting.
    match ask {
        Ask::Copied(reply) => drop(reply.send(Box::pin(device.copied_text()).await?)),
        Ask::Language(reply) => drop(reply.send(Box::pin(device.language()).await?)),
        Ask::Vitals(reply) => drop(reply.send(vitals(device, fixed).await?)),
        Ask::Locked(reply) => drop(reply.send(Box::pin(device.password_protected()).await?)),
        // Handled by `capture`.
        Ask::Screenshot(_) | Ask::Still(_) | Ask::Thumb(_) => {}
    }
    Ok(())
}

/// The connection is taken out, so a failed or abandoned request reconnects next time.
async fn connection(
    target: &Target,
    slot: &mut Option<Device>,
    stats: &Stats,
) -> anyhow::Result<Device> {
    match slot.take() {
        Some(device) => Ok(device),
        None => Device::connect(target, &stats.meter()).await,
    }
}

/// Takes one picture; `gone` resolves once nobody waits for it, and then it stops
/// arriving. One that a hold of `kept.private` crosses is taken again afterwards.
async fn capture(
    target: &Target,
    slot: &mut Option<Device>,
    kept: &Kept,
    png: bool,
    gone: impl Future<Output = ()>,
) -> Option<anyhow::Result<Vec<u8>>> {
    let stats = kept.stats();
    let attempt = async || {
        let started = Instant::now();
        let taken = async {
            let mut device = connection(target, slot, stats).await?;
            let meter = device.meter().clone();
            let _capturing = meter.capture();
            let work = async {
                if png {
                    Box::pin(device.screenshot()).await
                } else {
                    Box::pin(device.capture()).await
                }
            };
            let image = arriving(|| meter.received(), work).await?;
            *slot = Some(device);
            anyhow::Ok(image)
        };
        (taken.await, started)
    };
    let (taken, started) = tokio::select! {
        taken = kept.private().unseen(attempt) => taken,
        () = gone => return None,
    };
    if let Ok(image) = &taken {
        stats.screen(image);
    }
    let result = taken.as_ref().map(Vec::len).map_err(reason);
    stats.capture(started.elapsed(), result, now_ms());
    Some(taken)
}

async fn serve(
    target: &Target,
    slot: &mut Option<Device>,
    ask: Ask,
    fixed: &mut Fixed,
    kept: &Kept,
) -> anyhow::Result<()> {
    let stats = kept.stats();
    match ask {
        Ask::Screenshot(reply) => deliver(target, slot, kept, true, reply).await,
        Ask::Still(reply) => deliver(target, slot, kept, false, reply).await,
        Ask::Thumb(mut reply) => match capture(target, slot, kept, false, reply.closed()).await {
            Some(taken) => taken.map(|image| drop(reply.send(image))),
            None => Ok(()),
        },
        ask => {
            let vitals = matches!(ask, Ask::Vitals(_));
            let mut device = connection(target, slot, stats).await?;
            timeout(ASK_TIMEOUT, answer(&mut device, ask, fixed))
                .await
                .context("timed out")??;
            if let Some(latency) = device.latency().filter(|_| vitals) {
                stats.latency(latency, now_ms());
            }
            *slot = Some(device);
            Ok(())
        }
    }
}

/// A capture whose failure is told to whoever asked, with its reason.
async fn deliver(
    target: &Target,
    slot: &mut Option<Device>,
    kept: &Kept,
    png: bool,
    mut reply: oneshot::Sender<Picture>,
) -> anyhow::Result<()> {
    let Some(taken) = capture(target, slot, kept, png, reply.closed()).await else {
        return Ok(());
    };
    let _ = reply.send(taken.as_ref().cloned().map_err(reason));
    taken.map(drop)
}

/// Answers what is asked and, when nothing is, reads the vitals into `report`. Pictures
/// go over a connection of their own. Never returns.
pub async fn run(
    target: &Target,
    asks: &mut mpsc::Receiver<Ask>,
    kept: &Kept,
    report: impl Fn(Vitals),
) {
    let mut camera = None;
    let mut unused = Fixed::default();
    let picture = async |ask| {
        if let Err(error) = serve(target, &mut camera, ask, &mut unused, kept).await {
            eprintln!("request failed: {error:#}");
        }
    };
    let others = async |mut asks: mpsc::Receiver<Ask>| {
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
            if let Err(error) = serve(target, &mut device, ask, &mut fixed, kept).await {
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
    };
    lanes(asks, picture, others).await;
    pending().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::arrival::QUEUED_WITHIN;

    #[tokio::test(start_paused = true)]
    async fn a_lock_reading_does_not_wait_behind_a_picture() {
        let (asker, mut asks) = mpsc::channel(4);
        let session = lanes(
            &mut asks,
            async |_still| pending::<()>().await,
            async |mut others| {
                while let Some(Ask::Locked(reply)) = others.recv().await {
                    let _ = reply.send(true);
                }
            },
        );
        let unlock = async {
            let (still, _picture) = oneshot::channel();
            let (reply, locked) = oneshot::channel();
            assert!(asker.send(Ask::Still(still)).await.is_ok());
            assert!(asker.send(Ask::Locked(reply)).await.is_ok());
            // What `DeviceState::read_locked` gives it.
            timeout(Duration::from_secs(10), locked).await
        };
        tokio::select! {
            () = session => unreachable!("the asker is alive"),
            locked = unlock => assert!(matches!(locked, Ok(Ok(true)))),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_capture_behind_a_slow_one_is_answered_within_its_limit() {
        let (asker, mut asks) = mpsc::channel(4);
        // Each one takes all but the ceiling, a byte at a time.
        let session = lanes(
            &mut asks,
            async |ask| {
                let Ask::Still(reply) = ask else { return };
                tokio::time::sleep(Duration::from_secs(149)).await;
                let _ = reply.send(Ok(Vec::new()));
            },
            async |_others| pending::<()>().await,
        );
        let mcp = async {
            let (first, _first) = oneshot::channel();
            let (second, picture) = oneshot::channel();
            assert!(asker.send(Ask::Still(first)).await.is_ok());
            assert!(asker.send(Ask::Still(second)).await.is_ok());
            timeout(QUEUED_WITHIN, picture).await
        };
        tokio::select! {
            () = session => unreachable!("the asker is alive"),
            picture = mcp => assert!(picture.is_ok(), "given up while still queued"),
        }
    }
}
