//! A second connection for request/answer work (screenshot, clipboard, language),
//! opened on first use, so a slow answer cannot block input or drop the video.

use std::{future::pending, time::Duration};

use anyhow::Context;
use tokio::{
    sync::{mpsc, oneshot},
    time::{MissedTickBehavior, interval, timeout},
};

use crate::{
    agent::state::Vitals,
    device::{Device, Target},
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

/// `ios` does not change while connected, so it is read once.
async fn vitals(device: &mut Device, ios: &mut Option<String>) -> anyhow::Result<Vitals> {
    if ios.is_none() {
        *ios = Some(Box::pin(device.ios()).await?);
    }
    let (battery, charging) = Box::pin(device.battery()).await?;
    Ok(Vitals {
        ios: ios.clone(),
        battery,
        charging,
        // A failed read means unknown, never unlocked.
        locked: device.password_protected().await.ok(),
    })
}

async fn answer(device: &mut Device, ask: Ask, ios: &mut Option<String>) -> anyhow::Result<()> {
    // A failed send only means the page gave up waiting.
    match ask {
        Ask::Screenshot(reply) => drop(reply.send(Box::pin(device.screenshot()).await?)),
        Ask::Copied(reply) => drop(reply.send(Box::pin(device.copied_text()).await?)),
        Ask::Language(reply) => drop(reply.send(Box::pin(device.language()).await?)),
        Ask::Vitals(reply) => drop(reply.send(vitals(device, ios).await?)),
        Ask::Locked(reply) => drop(reply.send(Box::pin(device.password_protected()).await?)),
        Ask::Thumb(reply) => drop(reply.send(Box::pin(device.capture()).await?)),
    }
    Ok(())
}

async fn serve(
    target: &Target,
    slot: &mut Option<Device>,
    ask: Ask,
    ios: &mut Option<String>,
) -> anyhow::Result<()> {
    // Taken out so a failed or abandoned request reconnects next time.
    let mut device = match slot.take() {
        Some(device) => device,
        None => Device::connect(target).await?,
    };
    timeout(ASK_TIMEOUT, answer(&mut device, ask, ios))
        .await
        .context("timed out")??;
    *slot = Some(device);
    Ok(())
}

/// Answers what is asked and, when nothing is, reads the vitals into `report`.
/// Never returns.
pub async fn run(target: &Target, asks: &mut mpsc::Receiver<Ask>, report: impl Fn(Vitals)) {
    let mut device = None;
    let mut ios = None;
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
        if let Err(error) = serve(target, &mut device, ask, &mut ios).await {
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
