//! The open app as a decoder: it turns a key picture of the video into a JPEG.

use std::{
    io::Cursor,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use anyhow::Context;
use image::{ImageFormat, ImageReader};
use tokio::sync::{mpsc, oneshot};

use crate::viewer::key_picture::KeyPicture;

/// The largest answer taken from the app.
pub const MAX_ANSWER: usize = 16 * 1024 * 1024;
const MAX_SIDE: u32 = 8192;

pub struct Job {
    pub picture: KeyPicture,
    /// The real screen, to crop to.
    pub screen: Option<(u32, u32)>,
    /// Dropped: it could not be decoded.
    pub reply: oneshot::Sender<Vec<u8>>,
}

struct Connected {
    hevc: bool,
    jobs: mpsc::Sender<Job>,
}

/// The apps that can decode now, the newest last.
#[derive(Clone, Default)]
pub struct Decoders(Arc<Mutex<Vec<Connected>>>);

impl Decoders {
    fn open(&self) -> MutexGuard<'_, Vec<Connected>> {
        let mut connected = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        connected.retain(|one| !one.jobs.is_closed());
        connected
    }

    /// Dropping the receiver disconnects.
    pub fn connect(&self, hevc: bool) -> mpsc::Receiver<Job> {
        let (jobs, queue) = mpsc::channel(4);
        self.open().push(Connected { hevc, jobs });
        queue
    }

    pub fn count(&self) -> usize {
        self.open().len()
    }

    /// Whether the one that would be asked decodes HEVC; `None` without any.
    pub fn any(&self) -> Option<bool> {
        self.open().last().map(|one| one.hevc)
    }

    pub async fn jpeg(
        &self,
        picture: KeyPicture,
        screen: Option<(u32, u32)>,
    ) -> anyhow::Result<Vec<u8>> {
        let hevc = picture.codec.starts_with("hev");
        let jobs = self
            .open()
            .iter()
            .rev()
            .find(|one| one.hevc || !hevc)
            .map(|one| one.jobs.clone());
        let (reply, jpeg) = oneshot::channel();
        let job = Job {
            picture,
            screen,
            reply,
        };
        let jobs = jobs.context("no decoder")?;
        jobs.send(job).await.ok().context("the decoder went away")?;
        jpeg.await.context("the picture was not decoded")
    }
}

/// `u32 id | u16 width | u16 height | u8 n | codec | Annex-B`, big endian; 0 and 0 for
/// an unknown screen.
pub fn pack(id: u32, picture: &KeyPicture, screen: Option<(u32, u32)>) -> Vec<u8> {
    let (width, height) = screen
        .and_then(|(width, height)| Some((u16::try_from(width).ok()?, u16::try_from(height).ok()?)))
        .unwrap_or_default();
    // A codec string is a few dozen bytes.
    let codec = &picture.codec.as_bytes()[..picture.codec.len().min(u8::MAX.into())];
    [
        &id.to_be_bytes()[..],
        &width.to_be_bytes(),
        &height.to_be_bytes(),
        &[codec.len() as u8],
        codec,
        &picture.annexb,
    ]
    .concat()
}

/// The id of an answer and what follows it.
pub fn unpack(answer: &[u8]) -> Option<(u32, &[u8])> {
    let (id, rest) = answer.split_first_chunk()?;
    Some((u32::from_be_bytes(*id), rest))
}

/// Input from outside: a JPEG by its header, with sides a screen could have.
pub fn is_jpeg(data: &[u8]) -> bool {
    let reader = ImageReader::with_format(Cursor::new(data), ImageFormat::Jpeg);
    data.starts_with(&[0xff, 0xd8, 0xff])
        && reader.into_dimensions().is_ok_and(|(width, height)| {
            (1..=MAX_SIDE).contains(&width) && (1..=MAX_SIDE).contains(&height)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture() -> KeyPicture {
        KeyPicture {
            codec: "avc1.640033".into(),
            annexb: vec![7, 8].into(),
        }
    }

    #[test]
    fn a_job_is_packed_and_its_answer_unpacked() {
        let packed = pack(258, &picture(), Some((1170, 2532)));
        assert_eq!(packed[..9], [0, 0, 1, 2, 4, 146, 9, 228, 11]);
        assert_eq!(&packed[9..], b"avc1.640033\x07\x08");
        assert_eq!(pack(1, &picture(), None)[4..8], [0; 4]);
        assert_eq!(pack(1, &picture(), Some((70_000, 1)))[4..8], [0; 4]);
        assert_eq!(unpack(&[0, 0, 1, 2, 9]), Some((258, &[9][..])));
        assert_eq!(unpack(&[0, 0, 1, 2]), Some((258, &[][..])));
        assert_eq!(unpack(&[0, 0, 1]), None);
    }
}
