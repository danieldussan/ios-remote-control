//! Connections of their own for request/answer work (screenshot, clipboard, language),
//! opened on first use, so a slow answer cannot block input or drop the video.

use std::{future::pending, time::Duration};

use anyhow::Context;
use tokio::{
    sync::{mpsc, oneshot},
    time::{Instant, MissedTickBehavior, interval, timeout},
};

use crate::{
    agent::state::Vitals,
    device::{Device, Target, arrival::arriving},
    stats::{Reason, Stats},
    turn::now_ms,
    viewer::{light, session::Hub},
};

const ASK_TIMEOUT: Duration = Duration::from_secs(30);
const VITALS_EVERY: Duration = Duration::from_secs(15);

/// A capture, or why there is none.
pub type Picture = Result<Vec<u8>, Reason>;

/// Each variant carries its answer; a dropped sender means it failed.
pub enum Ask {
    /// The PNG a person saves.
    Screenshot(oneshot::Sender<Picture>),
    /// The screen now, for the page and the MCP: from the video if the open app can
    /// decode it, as the iPhone encodes it otherwise.
    Still(oneshot::Sender<Picture>),
    /// Like `Still`, always as the iPhone encodes it.
    Full(oneshot::Sender<Picture>),
    /// Text on the iPhone pasteboard, if it holds any.
    Copied(oneshot::Sender<Option<String>>),
    /// System language of the iPhone, such as `es-CO`.
    Language(oneshot::Sender<String>),
    Vitals(oneshot::Sender<Vitals>),
    /// A fresh reading of the lock; dropped when it cannot be read.
    Locked(oneshot::Sender<bool>),
    /// The screen as fast as there is one, to be shrunk.
    Thumb(oneshot::Sender<Vec<u8>>),
}

impl Ask {
    fn picture(&self) -> bool {
        matches!(
            self,
            Ask::Screenshot(_) | Ask::Still(_) | Ask::Full(_) | Ask::Thumb(_)
        )
    }

    fn abandoned(&self) -> bool {
        match self {
            Ask::Screenshot(reply) | Ask::Still(reply) | Ask::Full(reply) => reply.is_closed(),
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
pub(crate) async fn lanes(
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
    screen_asked: bool,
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
        // Handled by `light`.
        Ask::Screenshot(_) | Ask::Still(_) | Ask::Full(_) | Ask::Thumb(_) => {}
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

/// A capture the way the iPhone gives it, over the connection for pictures.
async fn whole(
    target: &Target,
    slot: &mut Option<Device>,
    stats: &Stats,
    png: bool,
) -> anyhow::Result<Vec<u8>> {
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
    Ok(image)
}

async fn serve(
    target: &Target,
    slot: &mut Option<Device>,
    ask: Ask,
    fixed: &mut Fixed,
    hub: &Hub,
    paused: &mut Option<Instant>,
) -> anyhow::Result<()> {
    let stats = hub.kept().stats();
    if ask.picture() {
        let whole = async |png| whole(target, slot, stats, png).await;
        return light::answer(hub, ask, paused, whole).await;
    }
    let vitals = matches!(ask, Ask::Vitals(_));
    let mut device = connection(target, slot, stats).await?;
    timeout(ASK_TIMEOUT, answer(&mut device, ask, fixed))
        .await
        .context("timed out")??;
    if let Some(latency) = device.latency().filter(|_| vitals) {
        stats.latency(latency, now_ms());
    }
    // For the crop of a light capture; a capture says it too, so a failure is no matter.
    if vitals
        && !std::mem::replace(&mut fixed.screen_asked, true)
        && let Ok(Ok(size)) = timeout(ASK_TIMEOUT, Box::pin(device.screen_size())).await
    {
        stats.screen_hint(size);
    }
    *slot = Some(device);
    Ok(())
}

/// Answers what is asked and, when nothing is, reads the vitals into `report`. Pictures
/// go over a connection of their own. Never returns.
pub async fn run(
    target: &Target,
    asks: &mut mpsc::Receiver<Ask>,
    hub: &Hub,
    report: impl Fn(Vitals),
) {
    let mut camera = None;
    let mut unused = Fixed::default();
    let mut paused = None;
    let picture = async |ask| {
        if let Err(error) = serve(target, &mut camera, ask, &mut unused, hub, &mut paused).await {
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
            if let Err(error) = serve(target, &mut device, ask, &mut fixed, hub, &mut None).await {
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
