//! One picture of the screen: the light way through the open app, or a whole capture.

use std::time::Duration;

use image::{DynamicImage, ImageFormat};
use tokio::{
    sync::oneshot,
    time::{Instant, timeout_at},
};

use crate::{
    device::arrival::{LIGHT_WITHIN, reason},
    turn::now_ms,
    viewer::{
        session::Hub,
        side::{Ask, Picture},
    },
};

/// After a key picture that did not come, this iPhone does not try the light way.
const PAUSE: Duration = Duration::from_secs(60);

#[derive(Clone, Copy)]
enum Want {
    Png,
    Full,
    Still,
    Thumb,
}

/// What the light way gave.
enum Light {
    /// The JPEG, and the bytes of the key picture it came from.
    Taken(Vec<u8>, usize),
    /// A whole capture instead.
    Whole,
    /// No key picture came: a thumbnail is left for the next time.
    Missing,
}

/// No channel above this anywhere, and there is nothing in the picture.
const BLACK: u8 = 8;

/// Some HEVC stacks decode to solid black without an error. Every pixel is looked at, so
/// a dark screen with anything on it passes; one that is really black costs a whole
/// capture, which says the same.
fn shows_something(picture: &DynamicImage) -> bool {
    picture.to_rgb8().as_raw().iter().any(|&c| c > BLACK)
}

/// The size of what the decoder gave, if it is a picture that can be used.
fn size_of(jpeg: &[u8]) -> Option<(u32, u32)> {
    let picture = image::load_from_memory_with_format(jpeg, ImageFormat::Jpeg).ok()?;
    shows_something(&picture).then(|| (picture.width(), picture.height()))
}

/// [`size_of`] on a thread for blocking work: this task also moves the iPhone's video and
/// input, and decoding a whole screen takes a while. Gives the JPEG back.
async fn measured(jpeg: Vec<u8>) -> Option<(Vec<u8>, (u32, u32))> {
    let measure = move || size_of(&jpeg).map(|size| (jpeg, size));
    tokio::task::spawn_blocking(measure).await.ok()?
}

async fn light(hub: &Hub, thumb: bool, paused: &mut Option<Instant>) -> Light {
    let decoders = hub.kept().decoders();
    let Some(hevc) = decoders.any() else {
        return Light::Whole;
    };
    let now = Instant::now();
    if paused.is_some_and(|until| now < until) {
        return Light::Missing;
    }
    let screen = hub.stats().screen_size();
    // Without the size there is nothing to crop to: a whole capture teaches it.
    if screen.is_none() && !thumb {
        return Light::Whole;
    }
    let deadline = now + LIGHT_WITHIN;
    let picture = match timeout_at(deadline, hub.key_picture(hevc)).await {
        Ok(Ok(picture)) => picture,
        // Somebody watches in HEVC and the decoder cannot: it is the decoder that fails.
        Ok(Err(_)) if !hevc && hub.codec().is_some_and(|codec| codec.starts_with("hev")) => {
            return Light::Whole;
        }
        _ => {
            *paused = Some(Instant::now() + PAUSE);
            return Light::Missing;
        }
    };
    let sent = picture.annexb.len();
    let Ok(Ok(jpeg)) = timeout_at(deadline, decoders.jpeg(picture, screen)).await else {
        return Light::Whole;
    };
    // A size that is not the screen's, either way up, means the screen is wrong: a still
    // corrects it.
    let fits = |size: (u32, u32)| {
        thumb
            || screen
                .is_some_and(|(width, height)| size == (width, height) || size == (height, width))
    };
    match measured(jpeg).await {
        Some((jpeg, size)) if fits(size) => Light::Taken(jpeg, sent),
        _ => Light::Whole,
    }
}

/// Takes one picture; `gone` resolves once nobody waits for it, and then it stops
/// arriving. One that a hold of `private` crosses is taken again afterwards. `None`:
/// there is no picture and nothing failed.
async fn take(
    hub: &Hub,
    want: Want,
    paused: &mut Option<Instant>,
    gone: impl Future<Output = ()>,
    mut whole: impl AsyncFnMut(bool) -> anyhow::Result<Vec<u8>>,
) -> Option<anyhow::Result<Vec<u8>>> {
    let attempt = async || {
        let started = Instant::now();
        if let Want::Still | Want::Thumb = want {
            let thumb = matches!(want, Want::Thumb);
            match light(hub, thumb, paused).await {
                Light::Taken(jpeg, sent) => return (Some(Ok((jpeg, Some(sent)))), started),
                Light::Missing if thumb => return (None, started),
                Light::Missing | Light::Whole => {}
            }
        }
        let started = Instant::now();
        let taken = whole(matches!(want, Want::Png)).await;
        (Some(taken.map(|image| (image, None))), started)
    };
    let (taken, started) = tokio::select! {
        taken = hub.kept().private().unseen(attempt) => taken,
        () = gone => return None,
    };
    let taken = taken?;
    let stats = hub.stats();
    // Only a whole capture says how large the screen is.
    if let Ok((image, None)) = &taken {
        stats.screen(image);
    }
    // What crossed the link: the key picture, not the JPEG the app made of it.
    let result = taken
        .as_ref()
        .map(|(image, sent)| sent.unwrap_or(image.len()))
        .map_err(reason);
    stats.capture(started.elapsed(), result, now_ms());
    Some(taken.map(|(image, _)| image))
}

/// A capture whose failure is told to whoever asked, with its reason.
async fn deliver(
    hub: &Hub,
    want: Want,
    paused: &mut Option<Instant>,
    mut reply: oneshot::Sender<Picture>,
    whole: impl AsyncFnMut(bool) -> anyhow::Result<Vec<u8>>,
) -> anyhow::Result<()> {
    let Some(taken) = take(hub, want, paused, reply.closed(), whole).await else {
        return Ok(());
    };
    let _ = reply.send(taken.as_ref().cloned().map_err(reason));
    taken.map(drop)
}

/// Answers an ask for a picture; any other is left. `whole` takes one the way the
/// iPhone gives it, as a PNG when told to.
pub async fn answer(
    hub: &Hub,
    ask: Ask,
    paused: &mut Option<Instant>,
    whole: impl AsyncFnMut(bool) -> anyhow::Result<Vec<u8>>,
) -> anyhow::Result<()> {
    match ask {
        Ask::Screenshot(reply) => deliver(hub, Want::Png, paused, reply, whole).await,
        Ask::Full(reply) => deliver(hub, Want::Full, paused, reply, whole).await,
        Ask::Still(reply) => deliver(hub, Want::Still, paused, reply, whole).await,
        Ask::Thumb(mut reply) => {
            match take(hub, Want::Thumb, paused, reply.closed(), whole).await {
                Some(taken) => taken.map(|image| drop(reply.send(image))),
                None => Ok(()),
            }
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::Cursor,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering::Relaxed},
        },
    };

    use image::RgbImage;
    use tokio::sync::{mpsc, watch};

    use crate::{
        device::AccessUnit,
        viewer::{
            decoder::Decoders,
            session::{Kept, replay},
        },
    };

    use super::*;

    const KEY: &[u8] = &[0, 0, 0, 1, 0x67, 0x64, 0, 0x33];

    /// A screen of one gray, with a last pixel of another.
    fn painted(width: u32, height: u32, format: ImageFormat, gray: u8, last: u8) -> Vec<u8> {
        let mut picture = RgbImage::from_pixel(width, height, image::Rgb([gray; 3]));
        picture.put_pixel(width - 1, height - 1, image::Rgb([last; 3]));
        let mut out = Cursor::new(Vec::new());
        picture.write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    fn encoded(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
        painted(width, height, format, 128, 128)
    }

    fn whole() -> Vec<u8> {
        encoded(390, 844, ImageFormat::Png)
    }

    /// A decoder that answers every picture with a JPEG of this size, or cannot.
    fn decoder(decoders: &Decoders, answer: Option<(u32, u32)>) {
        let mut jobs = decoders.connect(true);
        tokio::spawn(async move {
            while let Some(job) = jobs.recv().await {
                if let Some((width, height)) = answer {
                    let _ = job.reply.send(encoded(width, height, ImageFormat::Jpeg));
                }
            }
        });
    }

    /// The `Still` or the `Thumb` of an iPhone, and how many whole captures it took.
    async fn ask(
        hub: &Hub,
        thumb: bool,
        paused: &mut Option<Instant>,
        taken: &AtomicUsize,
    ) -> Option<Vec<u8>> {
        let whole = async |_png| {
            taken.fetch_add(1, Relaxed);
            Ok(whole())
        };
        if thumb {
            let (reply, picture) = oneshot::channel();
            answer(hub, Ask::Thumb(reply), paused, whole).await.unwrap();
            picture.await.ok()
        } else {
            let (reply, picture) = oneshot::channel();
            answer(hub, Ask::Still(reply), paused, whole).await.unwrap();
            picture.await.ok().and_then(Result::ok)
        }
    }

    fn jpeg_of(picture: &[u8]) -> (u32, u32) {
        assert_eq!(image::guess_format(picture).unwrap(), ImageFormat::Jpeg);
        image::load_from_memory(picture)
            .map(|p| (p.width(), p.height()))
            .unwrap()
    }

    /// `test` on an iPhone whose video is a recording.
    async fn with_video(kept: Kept, test: impl AsyncFnOnce(&Hub)) {
        let hub = Hub::with(kept);
        let (_commands, mut requests) = mpsc::channel(1);
        let (stop, mut stopped) = watch::channel(false);
        let units = [AccessUnit {
            key: true,
            annexb: KEY.to_vec(),
        }];
        let source = replay(&units, hub.clone(), &mut requests, &mut stopped, |_| {});
        let test = async {
            test(&hub).await;
            let _ = stop.send(true);
        };
        tokio::join!(source, test);
    }

    fn kept() -> (Kept, Decoders) {
        let decoders = Decoders::default();
        (Kept::default().decoding(decoders.clone()), decoders)
    }

    #[tokio::test]
    async fn without_a_decoder_or_with_one_that_fails_it_is_a_whole_capture() {
        for fails in [false, true] {
            let (kept, decoders) = kept();
            if fails {
                decoder(&decoders, None);
            }
            kept.stats().screen(&whole());
            with_video(kept, async |hub| {
                let (mut paused, taken) = (None, AtomicUsize::new(0));
                for thumb in [false, true] {
                    let picture = ask(hub, thumb, &mut paused, &taken).await;
                    assert_eq!(picture, Some(whole()));
                }
                assert_eq!(taken.load(Relaxed), 2);
            })
            .await;
        }
    }

    #[tokio::test]
    async fn an_unknown_screen_is_learned_by_a_still_and_left_by_a_thumb() {
        let (kept, decoders) = kept();
        decoder(&decoders, Some((400, 848)));
        with_video(kept, async |hub| {
            let (mut paused, taken) = (None, AtomicUsize::new(0));
            let picture = ask(hub, true, &mut paused, &taken).await.unwrap();
            assert_eq!(jpeg_of(&picture), (400, 848));
            assert_eq!((taken.load(Relaxed), hub.stats().screen_size()), (0, None));
            let picture = ask(hub, false, &mut paused, &taken).await;
            assert_eq!(picture, Some(whole()));
            assert_eq!(hub.stats().screen_size(), Some((390, 844)));
        })
        .await;
    }

    #[tokio::test]
    async fn a_jpeg_the_size_of_the_screen_is_delivered_and_counted_once() {
        for size in [(390, 844), (844, 390)] {
            let (kept, decoders) = kept();
            decoder(&decoders, Some(size));
            kept.stats().screen(&whole());
            with_video(kept, async |hub| {
                let (mut paused, taken) = (None, AtomicUsize::new(0));
                let picture = ask(hub, false, &mut paused, &taken).await.unwrap();
                assert_eq!((jpeg_of(&picture), taken.load(Relaxed)), (size, 0));
                let captures = hub.stats().report(5, now_ms()).captures;
                assert_eq!(
                    (captures.total, captures.typical_bytes),
                    (1, Some(KEY.len() as u64))
                );
                // The size of the screen did not move.
                assert_eq!(hub.stats().screen_size(), Some((390, 844)));
            })
            .await;
        }
    }

    #[tokio::test]
    async fn a_jpeg_of_another_size_corrects_a_still_and_serves_a_thumb() {
        let (kept, decoders) = kept();
        decoder(&decoders, Some((400, 848)));
        kept.stats().screen(&encoded(10, 20, ImageFormat::Png));
        with_video(kept, async |hub| {
            let (mut paused, taken) = (None, AtomicUsize::new(0));
            let picture = ask(hub, true, &mut paused, &taken).await.unwrap();
            assert_eq!(jpeg_of(&picture), (400, 848));
            let picture = ask(hub, false, &mut paused, &taken).await;
            assert_eq!((picture, taken.load(Relaxed)), (Some(whole()), 1));
            assert_eq!(hub.stats().screen_size(), Some((390, 844)));
            let captures = hub.stats().report(5, now_ms()).captures;
            assert_eq!(captures.total, 2);
        })
        .await;
    }

    #[tokio::test(start_paused = true)]
    async fn no_key_picture_pauses_the_light_way_for_that_iphone() {
        let (kept, decoders) = kept();
        decoder(&decoders, Some((390, 844)));
        kept.stats().screen(&whole());
        // No video: nobody answers the request.
        let hub = Hub::with(kept);
        let (mut paused, taken) = (None, AtomicUsize::new(0));
        let started = Instant::now();
        assert_eq!(ask(&hub, true, &mut paused, &taken).await, None);
        assert_eq!(started.elapsed(), LIGHT_WITHIN);
        assert_eq!(ask(&hub, true, &mut paused, &taken).await, None);
        assert_eq!(ask(&hub, false, &mut paused, &taken).await, Some(whole()));
        assert_eq!((started.elapsed(), taken.load(Relaxed)), (LIGHT_WITHIN, 1));
        tokio::time::advance(PAUSE).await;
        let started = Instant::now();
        assert_eq!(ask(&hub, false, &mut paused, &taken).await, Some(whole()));
        assert_eq!(started.elapsed(), LIGHT_WITHIN);
    }

    #[tokio::test]
    async fn a_jpeg_that_a_secret_crossed_is_not_delivered() {
        let (kept, decoders) = kept();
        kept.stats().screen(&whole());
        let private = kept.private().clone();
        let mut jobs = decoders.connect(true);
        let asked = Arc::new(AtomicUsize::new(0));
        let count = asked.clone();
        tokio::spawn(async move {
            while let Some(job) = jobs.recv().await {
                // The first one is answered after a secret was typed; the second is not.
                let first = count.fetch_add(1, Relaxed) == 0;
                if first {
                    drop(private.hold());
                }
                let size = if first { (844, 390) } else { (390, 844) };
                let _ = job.reply.send(encoded(size.0, size.1, ImageFormat::Jpeg));
            }
        });
        with_video(kept, async |hub| {
            let (mut paused, taken) = (None, AtomicUsize::new(0));
            let picture = ask(hub, false, &mut paused, &taken).await.unwrap();
            assert_eq!(jpeg_of(&picture), (390, 844));
            assert_eq!((asked.load(Relaxed), taken.load(Relaxed)), (2, 0));
        })
        .await;
    }

    #[tokio::test]
    async fn a_picture_decoded_to_black_is_a_whole_capture() {
        // Video black is not always 0 once it is a JPEG.
        for gray in [0, 3] {
            let (kept, decoders) = kept();
            let mut jobs = decoders.connect(true);
            tokio::spawn(async move {
                while let Some(job) = jobs.recv().await {
                    let black = painted(390, 844, ImageFormat::Jpeg, gray, gray);
                    let _ = job.reply.send(black);
                }
            });
            kept.stats().screen(&whole());
            with_video(kept, async |hub| {
                let (mut paused, taken) = (None, AtomicUsize::new(0));
                for thumb in [false, true] {
                    let picture = ask(hub, thumb, &mut paused, &taken).await;
                    assert_eq!(picture, Some(whole()), "{gray} {thumb}");
                }
                // The next one tries the light way again.
                assert_eq!((taken.load(Relaxed), paused), (2, None));
            })
            .await;
        }
    }

    #[test]
    fn a_dark_screen_with_anything_on_it_is_not_black() {
        let dark = painted(390, 844, ImageFormat::Png, 0, 0);
        assert!(!shows_something(&image::load_from_memory(&dark).unwrap()));
        // One block of dim text on black.
        let mut screen = RgbImage::new(390, 844);
        for (x, y) in (0..8).flat_map(|x| (0..8).map(move |y| (x, y))) {
            screen.put_pixel(200 + x, 400 + y, image::Rgb([60; 3]));
        }
        let mut jpeg = Cursor::new(Vec::new());
        screen.write_to(&mut jpeg, ImageFormat::Jpeg).unwrap();
        assert!(shows_something(
            &image::load_from_memory(jpeg.get_ref()).unwrap()
        ));
    }

    #[tokio::test]
    async fn a_whole_capture_is_asked_for_by_name() {
        let (kept, decoders) = kept();
        decoder(&decoders, Some((390, 844)));
        kept.stats().screen(&whole());
        with_video(kept, async |hub| {
            let (reply, picture) = oneshot::channel();
            let take = async |png: bool| {
                assert!(!png);
                Ok(whole())
            };
            answer(hub, Ask::Full(reply), &mut None, take)
                .await
                .unwrap();
            assert_eq!(picture.await.unwrap(), Ok(whole()));
        })
        .await;
    }

    #[test]
    fn a_picture_is_measured_off_the_sessions_task() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .max_blocking_threads(1)
            .build()
            .unwrap();
        runtime.block_on(async {
            // The only thread for blocking work is taken: what goes there cannot finish,
            // however fast the machine.
            let (release, held) = std::sync::mpsc::channel::<()>();
            tokio::task::spawn_blocking(move || held.recv());
            let mut measuring = std::pin::pin!(measured(encoded(390, 844, ImageFormat::Jpeg)));
            tokio::select! {
                biased;
                _ = &mut measuring => panic!("it held the task"),
                () = std::future::ready(()) => {}
            }
            drop(release);
            assert_eq!(measuring.await.map(|(_, size)| size), Some((390, 844)));
        });
    }
}
