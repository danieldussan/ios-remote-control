//! Requests for one fresh key picture of the video, apart from the pages that watch it.

use axum::body::Bytes;
use tokio::sync::oneshot;

pub struct KeyPicture {
    pub codec: String,
    pub annexb: Bytes,
}

struct Waiting {
    reply: oneshot::Sender<KeyPicture>,
    /// Whoever asked can decode HEVC.
    hevc: bool,
    /// The next key picture was sent by the iPhone after the request.
    fresh: bool,
    /// The round trip under way was started for it.
    asked: bool,
}

/// Everything the iPhone sends is one queue: on a slow link a key picture older than the
/// request may still arrive. So one counts only from a stream opened after it, or behind
/// the answer to a round trip started after it; [`crate::device::Stream::next_or`] keeps
/// that order.
#[derive(Default)]
pub struct Requests(Vec<Waiting>);

impl Requests {
    pub fn add(&mut self, hevc: bool) -> oneshot::Receiver<KeyPicture> {
        let (reply, picture) = oneshot::channel();
        self.0.push(Waiting {
            reply,
            hevc,
            fresh: false,
            asked: false,
        });
        picture
    }

    /// Whether anybody still waits.
    pub fn waiting(&mut self) -> bool {
        self.0.retain(|waiting| !waiting.reply.is_closed());
        !self.0.is_empty()
    }

    pub fn needs_h264(&mut self) -> bool {
        self.waiting() && self.0.iter().any(|waiting| !waiting.hevc)
    }

    /// Whether a request is neither fresh nor behind the round trip under way.
    pub fn wants_round(&mut self) -> bool {
        self.waiting() && self.0.iter().any(|w| !w.fresh && !w.asked)
    }

    pub fn round_started(&mut self) {
        self.0.iter_mut().for_each(|waiting| waiting.asked = true);
    }

    pub fn round_answered(&mut self) {
        self.0.iter_mut().for_each(|w| w.fresh |= w.asked);
    }

    pub fn round_failed(&mut self) {
        self.0.retain(|waiting| waiting.fresh || !waiting.asked);
    }

    /// Every waiting one takes the next key picture: the stream is opened after them.
    /// Says whether any waits.
    pub fn freshen(&mut self) -> bool {
        self.0.iter_mut().for_each(|waiting| waiting.fresh = true);
        self.waiting()
    }

    /// One who cannot decode HEVC is dropped rather than given it.
    pub fn deliver(&mut self, codec: &str, annexb: &[u8]) {
        let hevc = codec.starts_with("hev");
        let (ready, waiting): (Vec<_>, _) = std::mem::take(&mut self.0)
            .into_iter()
            .partition(|w| w.fresh);
        self.0 = waiting;
        if ready.is_empty() {
            return;
        }
        let annexb = Bytes::copy_from_slice(annexb);
        for waiting in ready.into_iter().filter(|w| w.hevc || !hevc) {
            let _ = waiting.reply.send(KeyPicture {
                codec: codec.into(),
                annexb: annexb.clone(),
            });
        }
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::{
        sync::{mpsc, oneshot::error::TryRecvError, watch},
        time::{Instant, timeout},
    };

    use crate::{
        device::AccessUnit,
        viewer::session::{Hub, replay},
    };

    const H264: &[u8] = &[0, 0, 0, 1, 0x67, 0x64, 0, 0x33];
    const HEVC: &[u8] = &[
        0, 0, 0, 1, 0x42, 1, 1, 1, 0x60, 0, 0, 0, 0x90, 0, 0, 0, 0, 0, 0x96,
    ];

    fn unit(key: bool, annexb: &[u8]) -> AccessUnit {
        AccessUnit {
            key,
            annexb: annexb.to_vec(),
        }
    }

    #[test]
    fn an_open_stream_only_answers_with_what_follows_the_round_trip() {
        let hub = Hub::new();
        let mut picture = hub.key_picture(true);
        assert!(hub.captures().wants_round());
        hub.captures().round_started();
        hub.publish(&unit(true, HEVC));
        assert!(picture.try_recv().is_err());
        hub.captures().round_answered();
        hub.publish(&unit(false, HEVC));
        assert!(picture.try_recv().is_err());
        hub.publish(&unit(true, HEVC));
        let picture = picture.try_recv().unwrap();
        assert!(picture.codec.starts_with("hev1."));
        assert_eq!(&picture.annexb[..], HEVC);
    }

    #[test]
    fn a_new_stream_answers_with_its_first_key_picture() {
        let hub = Hub::new();
        let mut picture = hub.key_picture(false);
        assert!(hub.captures().freshen());
        hub.publish(&unit(true, H264));
        assert_eq!(picture.try_recv().unwrap().codec, "avc1.640033");
        assert!(!hub.captures().freshen());
    }

    #[test]
    fn a_request_made_during_a_round_trip_needs_its_own() {
        let hub = Hub::new();
        let mut first = hub.key_picture(true);
        hub.captures().round_started();
        let mut second = hub.key_picture(true);
        hub.captures().round_answered();
        hub.publish(&unit(true, HEVC));
        assert!(first.try_recv().is_ok());
        assert!(second.try_recv().is_err());
        assert!(hub.captures().wants_round());
    }

    #[test]
    fn a_failed_round_trip_drops_only_what_it_was_for() {
        let hub = Hub::new();
        let mut first = hub.key_picture(true);
        hub.captures().round_started();
        let mut second = hub.key_picture(true);
        hub.captures().round_failed();
        assert_eq!(first.try_recv().err(), Some(TryRecvError::Closed));
        assert_eq!(second.try_recv().err(), Some(TryRecvError::Empty));
    }

    #[test]
    fn a_request_holds_the_video_open_only_while_it_waits() {
        let hub = Hub::new();
        let now = Instant::now();
        let picture = hub.key_picture(true);
        assert_eq!(hub.unwatched(now), Some(Duration::ZERO));
        assert!(!hub.watched() && !hub.wants_key());
        drop(picture);
        assert_eq!(hub.unwatched(now), None);

        let mut picture = hub.key_picture(true);
        hub.captures().freshen();
        hub.publish(&unit(true, HEVC));
        assert!(picture.try_recv().is_ok());
        assert_eq!(hub.unwatched(now), None);
    }

    #[test]
    fn a_capture_never_changes_the_codec_of_somebody_watching() {
        let hub = Hub::new();
        let now = Instant::now();
        let page = hub.subscribe(false);
        let mut picture = hub.key_picture(false);
        assert!(!hub.needs_h264(now));
        hub.captures().freshen();
        hub.publish(&unit(true, HEVC));
        // It cannot decode it: there is no picture for it.
        assert_eq!(picture.try_recv().err(), Some(TryRecvError::Closed));
        drop(page);
        let _picture = hub.key_picture(false);
        assert!(hub.needs_h264(now));
        drop(_picture);
        // Without leaving a grace period behind.
        assert!(!hub.needs_h264(now));
    }

    #[test]
    fn closing_drops_the_requests_and_a_reset_keeps_them() {
        let hub = Hub::new();
        let mut picture = hub.key_picture(true);
        hub.reset();
        assert_eq!(picture.try_recv().err(), Some(TryRecvError::Empty));
        hub.close();
        assert_eq!(picture.try_recv().err(), Some(TryRecvError::Closed));
    }

    #[tokio::test(start_paused = true)]
    async fn a_recording_answers_with_its_first_picture() {
        let hub = Hub::new();
        let (_commands, mut requests) = mpsc::channel(1);
        let (stop, mut stopped) = watch::channel(false);
        let page = async {
            let picture = timeout(Duration::from_secs(1), hub.key_picture(true)).await;
            assert_eq!(&picture.unwrap().unwrap().annexb[..], HEVC);
            let _ = stop.send(true);
        };
        let units = [unit(true, HEVC), unit(false, HEVC)];
        let source = replay(&units, hub.clone(), &mut requests, &mut stopped, |_| {});
        tokio::join!(source, page);
    }
}
