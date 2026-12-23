//! Gestures, sent to the running app or over a stream of our own.

use std::time::Duration;

use anyhow::{Context, anyhow};
use tokio::{
    sync::{MutexGuard, oneshot},
    task::JoinHandle,
    time::{sleep, timeout},
};

use super::{Link, Phone, Point, bounded, forget_on_error};
use crate::{
    device::{Input, Stream},
    viewer_client::Viewer,
};

const KEY_V: u8 = 0x19;
const KEY_COMMAND: u8 = 0xe3;
/// Touch samples per second of a swipe.
const SAMPLE_RATE: f64 = 50.0;
const FIRST_PICTURE: Duration = Duration::from_secs(10);

/// A stream that is polled in the background until stopped or dropped.
struct OwnStream {
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

impl OwnStream {
    /// Returns once the first key picture arrived, when input starts to land.
    async fn open(mut stream: Stream) -> anyhow::Result<OwnStream> {
        let (ready_tx, ready_rx) = oneshot::channel();
        // A dropped sender also ends the loop, so a cancelled call stops the stream.
        let (stop, mut stopped) = oneshot::channel::<()>();
        let task = tokio::spawn(async move {
            stream.request_keyframe();
            let mut ready = Some(ready_tx);
            loop {
                tokio::select! {
                    _ = &mut stopped => break,
                    unit = stream.next() => match unit {
                        Ok(unit) if unit.key => {
                            if let Some(ready) = ready.take() {
                                let _ = ready.send(());
                            }
                        }
                        Ok(_) => {}
                        Err(_) => break,
                    },
                }
            }
            stream.stop().await;
        });
        let own = OwnStream { stop, task };
        match timeout(FIRST_PICTURE, ready_rx).await {
            Ok(Ok(())) => Ok(own),
            _ => {
                own.close().await;
                Err(anyhow!("the video stream sent no picture"))
            }
        }
    }

    async fn close(self) {
        let _ = self.stop.send(());
        let _ = self.task.await;
    }
}

enum Route<'a> {
    Viewer(Viewer),
    Own {
        input: Box<Input>,
        stream: OwnStream,
        link: MutexGuard<'a, Option<Link>>,
    },
}

/// Keeps the tunnel locked while it holds an open stream.
struct Gesture<'a> {
    route: Route<'a>,
    _turn: MutexGuard<'a, ()>,
}

impl Phone {
    async fn gesture(&self) -> anyhow::Result<Gesture<'_>> {
        let turn = self.gesture.lock().await;
        let key_path = self.config_path.with_file_name("access.key");
        if let Some(viewer) = Viewer::find(&self.agent_url, &key_path).await {
            return Ok(Gesture {
                route: Route::Viewer(viewer),
                _turn: turn,
            });
        }
        let mut link = self.link.lock().await;
        let opened = bounded(async {
            let device = self.open(&mut link).await?;
            let stream = OwnStream::open(device.start_stream().await?).await?;
            match device.input().await {
                Ok(input) => Ok((Box::new(input), stream)),
                Err(error) => {
                    stream.close().await;
                    Err(error)
                }
            }
        })
        .await;
        let (input, stream) = forget_on_error(&mut link, opened)?;
        Ok(Gesture {
            route: Route::Own {
                input,
                stream,
                link,
            },
            _turn: turn,
        })
    }
}

impl Gesture<'_> {
    /// `kind` is `contact`, `release` or `tap`.
    async fn touch(&mut self, kind: &str, (x, y): Point) -> anyhow::Result<()> {
        match &mut self.route {
            Route::Viewer(viewer) => viewer.touch(kind, x, y).await,
            Route::Own { input, .. } => {
                bounded(async {
                    match kind {
                        "tap" => input.tap(x, y).await,
                        _ => input.touch(kind == "contact", x, y).await,
                    }
                })
                .await
            }
        }
    }

    async fn keys(&mut self, usages: &[u8]) -> anyhow::Result<()> {
        match &mut self.route {
            Route::Viewer(viewer) => viewer.keys(usages).await,
            Route::Own { input, .. } => bounded(input.keys(usages)).await,
        }
    }

    async fn press(&mut self, usages: &[u8], count: u32) -> anyhow::Result<()> {
        for _ in 0..count {
            // The modifier goes in an earlier report: iOS may ignore it otherwise.
            for held in 1..=usages.len() {
                self.keys(&usages[..held]).await?;
                sleep(Duration::from_millis(40)).await;
            }
            self.keys(&[]).await?;
            sleep(Duration::from_millis(20)).await;
        }
        Ok(())
    }

    /// Ends the stream, and drops the tunnel if the gesture failed on it.
    async fn finish(self, result: anyhow::Result<()>) -> anyhow::Result<()> {
        let Route::Own {
            stream, mut link, ..
        } = self.route
        else {
            return result;
        };
        if result.is_ok() {
            // Sending is asynchronous: closing right away can lose the last event.
            sleep(Duration::from_millis(100)).await;
        }
        stream.close().await;
        forget_on_error(&mut link, result)
    }
}

impl Phone {
    /// One request: a release travelling apart could arrive late and make a long press.
    pub async fn tap(&self, point: Point) -> anyhow::Result<()> {
        let mut gesture = self.gesture().await?;
        let result = gesture.touch("tap", point).await;
        gesture.finish(result).await
    }

    pub async fn swipe(
        &self,
        start: Point,
        end: Point,
        duration: Duration,
        hold: Duration,
        hold_end: Duration,
    ) -> anyhow::Result<()> {
        let mut gesture = self.gesture().await?;
        let steps = (duration.as_secs_f64() * SAMPLE_RATE).round().max(1.0) as u32;
        let result = async {
            // iOS only picks up an icon if the finger rests before moving.
            if !hold.is_zero() {
                gesture.touch("contact", start).await?;
                sleep(hold).await;
            }
            for step in 0..=steps {
                let at = |from: u16, to: u16| {
                    let t = f64::from(step) / f64::from(steps);
                    (f64::from(from) + (f64::from(to) - f64::from(from)) * t).round() as u16
                };
                gesture
                    .touch("contact", (at(start.0, end.0), at(start.1, end.1)))
                    .await?;
                sleep(duration / steps).await;
            }
            if !hold_end.is_zero() {
                sleep(hold_end).await;
                gesture.touch("contact", end).await?;
            }
            gesture.touch("release", end).await
        }
        .await;
        gesture.finish(result).await
    }

    /// Pasted: it handles accents and ignores the iPhone's keyboard layout.
    pub async fn type_text(&self, text: &str) -> anyhow::Result<()> {
        let mut gesture = self.gesture().await?;
        let result = async {
            match &mut gesture.route {
                Route::Viewer(viewer) => {
                    viewer.clipboard(text).await?;
                    gesture.press(&[KEY_COMMAND, KEY_V], 1).await
                }
                Route::Own { input, .. } => bounded(input.paste(text)).await,
            }
        }
        .await;
        gesture.finish(result).await
    }

    pub async fn press_key(&self, name: &str, count: u32) -> anyhow::Result<()> {
        let usage = match name {
            "enter" => 0x28,
            "escape" => 0x29,
            "backspace" => 0x2a,
            "tab" => 0x2b,
            "right" => 0x4f,
            "left" => 0x50,
            "down" => 0x51,
            "up" => 0x52,
            _ => None.context("unknown key")?,
        };
        let mut gesture = self.gesture().await?;
        let result = gesture.press(&[usage], count).await;
        gesture.finish(result).await
    }

    pub async fn press_button(&self, name: &str) -> anyhow::Result<()> {
        let mut gesture = self.gesture().await?;
        let result = async {
            match &mut gesture.route {
                Route::Viewer(viewer) => viewer.button(name).await?,
                Route::Own { input, .. } => bounded(input.button(name)).await?,
            }
            // iOS drops a launch_app that arrives during the button animation.
            sleep(Duration::from_secs(1)).await;
            Ok(())
        }
        .await;
        gesture.finish(result).await
    }
}
