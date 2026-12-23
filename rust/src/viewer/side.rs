//! A second connection for request/answer work (screenshot, clipboard, language),
//! opened on first use, so a slow answer cannot block input or drop the video.

use std::{future::pending, time::Duration};

use anyhow::Context;
use idevice::core_device::RotationDirection;
use tokio::{
    sync::{mpsc, oneshot},
    time::timeout,
};

use crate::device::{Device, Target};

const ASK_TIMEOUT: Duration = Duration::from_secs(30);

/// Each variant carries its answer; a dropped sender means it failed.
pub enum Ask {
    Screenshot(oneshot::Sender<Vec<u8>>),
    /// Text on the iPhone pasteboard, if it holds any.
    Copied(oneshot::Sender<Option<String>>),
    /// System language of the iPhone, such as `es-CO`.
    Language(oneshot::Sender<String>),
    Rotate(RotationDirection, oneshot::Sender<()>),
}

impl Ask {
    fn abandoned(&self) -> bool {
        match self {
            Ask::Screenshot(reply) => reply.is_closed(),
            Ask::Copied(reply) => reply.is_closed(),
            Ask::Language(reply) => reply.is_closed(),
            Ask::Rotate(_, reply) => reply.is_closed(),
        }
    }
}

async fn answer(device: &mut Device, ask: Ask) -> anyhow::Result<()> {
    // A failed send only means the page gave up waiting.
    match ask {
        Ask::Screenshot(reply) => drop(reply.send(device.screenshot().await?)),
        Ask::Copied(reply) => drop(reply.send(device.copied_text().await?)),
        Ask::Language(reply) => drop(reply.send(device.language().await?)),
        Ask::Rotate(direction, reply) => {
            device.rotate(direction).await?;
            let _ = reply.send(());
        }
    }
    Ok(())
}

async fn serve(target: &Target, slot: &mut Option<Device>, ask: Ask) -> anyhow::Result<()> {
    // Taken out so a failed or abandoned request reconnects next time.
    let mut device = match slot.take() {
        Some(device) => device,
        None => Device::connect(target).await?,
    };
    timeout(ASK_TIMEOUT, answer(&mut device, ask))
        .await
        .context("timed out")??;
    *slot = Some(device);
    Ok(())
}

/// `target` is `None` in replay mode: there is no iPhone to ask.
/// Never returns.
pub async fn run(target: Option<&Target>, asks: &mut mpsc::Receiver<Ask>) {
    let mut device = None;
    while let Some(ask) = asks.recv().await {
        let Some(target) = target else {
            continue;
        };
        if ask.abandoned() {
            continue;
        }
        if let Err(error) = serve(target, &mut device, ask).await {
            eprintln!("request failed: {error:#}");
        }
    }
    pending().await
}
