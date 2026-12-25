//! Counts what the iPhone sends, by reading the IP headers inside the tunnel.

use std::{
    io,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    task::{Context, Poll},
};

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

const HEADER: usize = 40;
/// Inside the tunnel only the video and its sound go over UDP.
const UDP: u8 = 17;

/// Bytes received from one iPhone, over all its connections.
#[derive(Debug, Default)]
pub struct Traffic {
    pub(super) video: AtomicU64,
    captures: AtomicU64,
    rest: AtomicU64,
}

impl Traffic {
    /// Video, captures and rest.
    pub(super) fn totals(&self) -> [u64; 3] {
        [&self.video, &self.captures, &self.rest].map(|count| count.load(Ordering::Relaxed))
    }
}

/// One per connection; the default counts into nothing anybody reads.
#[derive(Debug, Clone, Default)]
pub struct Meter {
    pub(super) traffic: Arc<Traffic>,
    pub(super) capturing: Arc<AtomicBool>,
    /// By this connection only; `traffic` adds up all of them.
    pub(super) received: Arc<AtomicU64>,
}

impl Meter {
    pub fn wrap<S>(&self, inner: S) -> Metered<S> {
        Metered {
            inner,
            meter: self.clone(),
            packet: Packet::default(),
        }
    }

    pub fn received(&self) -> u64 {
        self.received.load(Ordering::Relaxed)
    }

    /// While this is held, what is not video is a capture.
    pub fn capture(&self) -> Capturing {
        self.capturing.store(true, Ordering::Relaxed);
        Capturing(self.capturing.clone())
    }
}

/// Clears on drop: captures are cancelled by their timeout.
pub struct Capturing(Arc<AtomicBool>);

impl Drop for Capturing {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Relaxed);
    }
}

/// Where the stream is inside a packet: reads cut them anywhere.
#[derive(Debug)]
enum Packet {
    Header {
        bytes: [u8; HEADER],
        filled: usize,
    },
    Payload {
        next: u8,
        left: usize,
    },
    /// Not IPv6: the boundaries are lost.
    Unknown,
}

impl Default for Packet {
    fn default() -> Packet {
        Packet::Header {
            bytes: [0; HEADER],
            filled: 0,
        }
    }
}

#[derive(Debug)]
pub struct Metered<S> {
    inner: S,
    meter: Meter,
    packet: Packet,
}

impl<S> Metered<S> {
    fn count(&mut self, mut data: &[u8]) {
        self.meter
            .received
            .fetch_add(data.len() as u64, Ordering::Relaxed);
        let traffic = &self.meter.traffic;
        let add = |next: Option<u8>, bytes: usize| {
            let count = if next == Some(UDP) {
                &traffic.video
            } else if next.is_some() && self.meter.capturing.load(Ordering::Relaxed) {
                &traffic.captures
            } else {
                &traffic.rest
            };
            count.fetch_add(bytes as u64, Ordering::Relaxed);
        };
        while !data.is_empty() {
            match &mut self.packet {
                Packet::Header { bytes, filled } => {
                    let take = data.len().min(HEADER - *filled);
                    bytes[*filled..*filled + take].copy_from_slice(&data[..take]);
                    *filled += take;
                    data = &data[take..];
                    if bytes[0] >> 4 != 6 {
                        add(None, *filled);
                        self.packet = Packet::Unknown;
                    } else if *filled == HEADER {
                        let next = bytes[6];
                        let left = usize::from(u16::from_be_bytes([bytes[4], bytes[5]]));
                        add(Some(next), HEADER);
                        self.packet = if left == 0 {
                            Packet::default()
                        } else {
                            Packet::Payload { next, left }
                        };
                    }
                }
                Packet::Payload { next, left } => {
                    let take = data.len().min(*left);
                    add(Some(*next), take);
                    *left -= take;
                    data = &data[take..];
                    if *left == 0 {
                        self.packet = Packet::default();
                    }
                }
                Packet::Unknown => {
                    add(None, data.len());
                    data = &[];
                }
            }
        }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Metered<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = buf.filled().len();
        let read = Pin::new(&mut self.inner).poll_read(cx, buf);
        if matches!(read, Poll::Ready(Ok(()))) {
            self.count(&buf.filled()[before..]);
        }
        read
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Metered<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        data: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, data)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}
