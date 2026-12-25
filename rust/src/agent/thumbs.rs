//! One small picture of each iPhone, in memory only.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use axum::body::Bytes;
use tokio::{sync::oneshot, time::Instant};

use super::state::DeviceState;
use crate::{screen, viewer::side::Ask};

const STALE: Duration = Duration::from_secs(20);
/// At most 360 px wide; the height only keeps the ratio.
const BOUNDS: (u32, u32) = (360, 1280);

#[derive(Default)]
struct Slot {
    picture: Option<(Bytes, Instant)>,
    asking: bool,
    /// Callers that are typing something private right now.
    held: u32,
    /// Moves on with every hold and release: a capture that saw it move is dropped.
    epoch: u64,
}

#[derive(Default)]
struct Inner {
    slots: HashMap<String, Slot>,
    /// Never repeats, so an erased slot is not mistaken for its successor.
    turns: u64,
}

impl Inner {
    fn slot(&mut self, id: &str) -> &mut Slot {
        let turns = &mut self.turns;
        self.slots.entry(id.into()).or_insert_with(|| {
            *turns += 1;
            Slot {
                epoch: *turns,
                ..Slot::default()
            }
        })
    }
}

#[derive(Default)]
pub struct Thumbs(Mutex<Inner>);

/// No picture is taken or kept while this lives.
pub struct Hold {
    thumbs: Arc<Thumbs>,
    id: String,
}

impl Drop for Hold {
    fn drop(&mut self) {
        self.thumbs.hold_by(&self.id, false);
    }
}

fn is_locked(device: &DeviceState) -> bool {
    device.kept.reported().vitals.locked == Some(true)
}

impl Thumbs {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The picture there is and its age, at once. Asks for a new one if it is old,
    /// unless the iPhone is saving data.
    pub fn get(self: &Arc<Self>, device: &Arc<DeviceState>) -> Option<(Bytes, Duration)> {
        let id = device.id();
        let mut inner = self.lock();
        let slot = inner.slot(&id);
        let picture = slot
            .picture
            .as_ref()
            .map(|(bytes, at)| (bytes.clone(), at.elapsed()));
        let old = picture.as_ref().is_none_or(|(_, age)| *age > STALE);
        if old
            && !device.kept.reported().data_saver
            && !slot.asking
            && slot.held == 0
            && !is_locked(device)
            && let Some(asker) = device.asker()
        {
            let (reply, answer) = oneshot::channel();
            if asker.try_send(Ask::Thumb(reply)).is_ok() {
                slot.asking = true;
                let started = slot.epoch;
                tokio::spawn(self.clone().keep(device.clone(), answer, started));
            }
        }
        picture
    }

    async fn keep(
        self: Arc<Self>,
        device: Arc<DeviceState>,
        answer: oneshot::Receiver<Vec<u8>>,
        started: u64,
    ) {
        let small = match answer.await {
            Ok(capture) => {
                tokio::task::spawn_blocking(move || screen::shrink(&capture, BOUNDS).ok())
                    .await
                    .ok()
                    .flatten()
            }
            Err(_) => None,
        };
        let mut inner = self.lock();
        let Some(slot) = inner.slots.get_mut(&device.id()) else {
            return;
        };
        slot.asking = false;
        if let Some(shot) = small
            && slot.epoch == started
            && !is_locked(&device)
        {
            slot.picture = Some((shot.bytes.into(), Instant::now()));
        }
    }

    fn hold_by(&self, id: &str, more: bool) {
        let mut inner = self.lock();
        inner.turns += 1;
        let turns = inner.turns;
        // Erased meanwhile: nothing left to protect.
        if !more && !inner.slots.contains_key(id) {
            return;
        }
        let slot = inner.slot(id);
        slot.held = match more {
            true => slot.held + 1,
            false => slot.held.saturating_sub(1),
        };
        slot.epoch = turns;
    }

    pub fn hold(self: &Arc<Self>, id: &str) -> Hold {
        self.hold_by(id, true);
        Hold {
            thumbs: self.clone(),
            id: id.into(),
        }
    }

    pub fn erase(&self, id: &str) {
        self.lock().slots.remove(id);
    }

    pub fn reset(&self) {
        self.lock().slots.clear();
    }
}

#[cfg(test)]
mod tests {
    use tokio::{sync::mpsc, time::sleep};

    use super::*;
    use crate::agent::state::{Shared, Vitals};

    fn png() -> Vec<u8> {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(1170, 2532)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        png.into_inner()
    }

    fn setup() -> (Arc<Thumbs>, Arc<DeviceState>, mpsc::Receiver<Ask>) {
        let device = Arc::new(Shared::new()).add("a1b2c3d4", None);
        let (asker, asks) = mpsc::channel(4);
        device.set_asker(Some(asker));
        (Arc::default(), device, asks)
    }

    async fn answer(asks: &mut mpsc::Receiver<Ask>) {
        let Some(Ask::Thumb(reply)) = asks.recv().await else {
            panic!("no capture was asked");
        };
        reply.send(png()).unwrap();
    }

    async fn stored(thumbs: &Arc<Thumbs>, device: &Arc<DeviceState>) -> Bytes {
        for _ in 0..200 {
            if let Some((picture, _)) = thumbs.get(device) {
                return picture;
            }
            sleep(Duration::from_millis(20)).await;
        }
        panic!("no picture");
    }

    #[tokio::test]
    async fn one_capture_at_a_time_then_a_small_picture_until_erased() {
        let (thumbs, device, mut asks) = setup();
        assert!(thumbs.get(&device).is_none());
        assert!(thumbs.get(&device).is_none());
        answer(&mut asks).await;
        assert!(asks.try_recv().is_err(), "a second capture was started");
        let picture = stored(&thumbs, &device).await;
        let size = image::load_from_memory(&picture).unwrap().to_rgb8();
        assert_eq!(size.width(), 360);
        assert!(asks.try_recv().is_err(), "still fresh");
        thumbs.erase("a1b2c3d4");
        assert!(thumbs.get(&device).is_none());
        answer(&mut asks).await;
        stored(&thumbs, &device).await;
        thumbs.reset();
        assert!(thumbs.get(&device).is_none());
    }

    #[tokio::test]
    async fn with_data_saving_the_old_picture_is_served_and_none_is_asked() {
        let (thumbs, device, mut asks) = setup();
        device.set_data_saver(true);
        assert!(thumbs.get(&device).is_none());
        let old = Instant::now() - STALE * 2;
        thumbs.lock().slot("a1b2c3d4").picture = Some((Bytes::from_static(b"old"), old));
        assert_eq!(thumbs.get(&device).unwrap().0, "old");
        assert!(asks.try_recv().is_err());
        device.set_data_saver(false);
        thumbs.get(&device);
        answer(&mut asks).await;
    }

    #[tokio::test]
    async fn nothing_is_captured_while_locked_or_typing() {
        let (thumbs, device, mut asks) = setup();
        device.set_vitals(Vitals {
            locked: Some(true),
            ..Vitals::default()
        });
        assert!(thumbs.get(&device).is_none());
        assert!(asks.try_recv().is_err());
        device.set_vitals(Vitals::default());
        let hold = thumbs.hold("a1b2c3d4");
        thumbs.get(&device);
        assert!(asks.try_recv().is_err());
        drop(hold);
        // A capture that a secret crossed is dropped.
        thumbs.get(&device);
        drop(thumbs.hold("a1b2c3d4"));
        answer(&mut asks).await;
        sleep(Duration::from_millis(300)).await;
        assert!(thumbs.get(&device).is_none());
    }
}
