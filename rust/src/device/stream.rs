//! Screen media stream: negotiation, picture assembly and RTCP feedback.

use std::time::Duration;

use anyhow::{Context, anyhow};
use idevice::{
    ReadWrite, RsdService,
    core_device::{
        CallInfoBlob, DisplayServiceClient, HevcDepacketizer, ReportBlock, RtpPacket,
        build_frame_ack, build_liveness, build_pli, build_rctl, build_screen_audio_offer,
        build_screen_video_offer, build_start_audio_parameters, build_start_video_parameters,
        is_rtcp,
    },
    rsd::RsdHandshake,
    tcp::handle::{AdapterHandle, UdpSocketHandle},
};
use tokio::{
    sync::mpsc,
    task::JoinHandle,
    time::{Instant, Interval, MissedTickBehavior, interval},
};
use uuid::Uuid;

use super::{h264, offer};

/// What the controller supports (Device Hub value), not the device's mask.
const CLIENT_SUPPORTED_FEATURES: u64 = 140;
const MAIN_DISPLAY: i64 = 1;
const VIDEO_PAYLOAD_TYPE: u8 = 100;
/// More often than this stalls the iOS 27 encoder.
const PLI_INTERVAL: Duration = Duration::from_millis(700);
const CNAME: &str = "ios-viewer";

/// One picture in Annex-B, without access unit delimiters.
pub struct AccessUnit {
    pub key: bool,
    pub annexb: Vec<u8>,
}

/// What comes out of an open stream.
pub enum Next {
    Picture(AccessUnit),
    /// An answer handed to [`Stream::next_or`]: whatever the iPhone sent before it has
    /// already come out.
    Answer(bool),
}

/// Which RCTL receiver report layout to send.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Rctl {
    #[default]
    Idevice,
    Alternative,
}

pub(super) const START_CODE: [u8; 4] = [0, 0, 0, 1];
const SLICE_TRAILER: [u8; 14] = [
    0x04, 0xf0, 0x0a, 0xc0, 0x00, 0x00, 0x03, 0x00, 0x00, 0x04, 0xec, 0x0a, 0xb0, 0x03,
];

#[derive(Default)]
struct Pictures {
    depacketizer: HevcDepacketizer,
    h264: h264::Depacketizer,
}

impl Pictures {
    // ponytail: flushes on the marker packet as it arrives; a reordered marker
    // would merge two pictures. The tunnel is ordered, so it has not been needed.
    fn push(&mut self, packet: &RtpPacket<'_>) -> Option<AccessUnit> {
        // The iPhone picks the codec from the offer, and the payload type says which.
        if packet.payload_type == h264::PAYLOAD_TYPE {
            let (sequence, marker) = (packet.sequence_number, packet.marker);
            return self.h264.push(sequence, marker, packet.payload);
        }
        self.depacketizer
            .push(packet.sequence_number, packet.timestamp, packet.payload);
        if !packet.marker {
            return None;
        }
        clean(&self.depacketizer.take_output())
    }
}

/// Drops AUD NALs and the vendor trailer of slices, and flags key pictures.
fn clean(raw: &[u8]) -> Option<AccessUnit> {
    let mut starts: Vec<usize> = raw
        .windows(4)
        .enumerate()
        .filter_map(|(i, w)| (w == START_CODE).then_some(i))
        .collect();
    starts.push(raw.len());

    let mut unit = AccessUnit {
        key: false,
        annexb: Vec::with_capacity(raw.len()),
    };
    for pair in starts.windows(2) {
        let mut nal = &raw[pair[0] + 4..pair[1]];
        let Some(&header) = nal.first() else { continue };
        let kind = (header >> 1) & 0x3f;
        if kind == 35 {
            continue;
        }
        if kind < 32 {
            nal = nal.strip_suffix(&SLICE_TRAILER).unwrap_or(nal);
        }
        unit.key |= (19..=21).contains(&kind);
        unit.annexb.extend(START_CODE);
        unit.annexb.extend(nal);
    }
    (!unit.annexb.is_empty()).then_some(unit)
}

fn rctl_alt(ssrc: u32, rtp_ts: u32, frame_packets: u32, received: u32) -> Vec<u8> {
    let mut out = vec![0x80, 204, 0, 7];
    out.extend(ssrc.to_be_bytes());
    out.extend(b"RCTL");
    out.extend([0x85, 0, 0, 4]);
    for word in [
        ((rtp_ts >> 8) & 0xffff) << 16,
        frame_packets,
        ((rtp_ts / 24) & 0xffff) << 16,
        ((received & 0xffff) << 16) | 0xea61,
    ] {
        out.extend(word.to_be_bytes());
    }
    out
}

/// RTCP endpoint and SSRCs from the answer. Names there are from the device's side.
struct Peer {
    rtcp_port: u16,
    our_ssrc: u32,
    device_ssrc: u32,
}

impl Peer {
    fn from_answer(answer: &plist::Value) -> anyhow::Result<Peer> {
        let config = answer
            .as_dictionary()
            .and_then(|a| a.get("connection"))
            .and_then(plist::Value::as_dictionary)
            .and_then(|c| c.get("streamConfig"))
            .and_then(plist::Value::as_dictionary)
            .context("media answer has no connection.streamConfig")?;
        let number = |name: &str| {
            config
                .get(name)
                .and_then(plist::Value::as_unsigned_integer)
                .with_context(|| format!("streamConfig has no {name}"))
        };
        Ok(Peer {
            rtcp_port: number("SourcePort")?.try_into()?,
            our_ssrc: number("RemoteSSRC")? as u32,
            device_ssrc: number("LocalSSRC")? as u32,
        })
    }

    fn report(&self, highest_seq: u32) -> Vec<u8> {
        let block = ReportBlock {
            source_ssrc: self.device_ssrc,
            fraction_lost: 0,
            cumulative_lost: 0,
            highest_seq,
            jitter: 0,
            lsr: 0,
            dlsr: 0,
        };
        build_liveness(self.our_ssrc, CNAME, &[block])
    }
}

/// Extends the 16-bit RTP sequence number across wraparounds.
fn extend_seq(highest: Option<u32>, seq: u16) -> u32 {
    let Some(highest) = highest else {
        return u32::from(seq);
    };
    let delta = seq.wrapping_sub(highest as u16) as i16;
    highest.max(highest.saturating_add_signed(i32::from(delta)))
}

/// Discards the audio RTP but keeps reporting: the device reaps a silent receiver.
async fn drain_audio(socket: UdpSocketHandle, peer: Peer) {
    let mut tick = interval(Duration::from_secs(1));
    let mut highest = None;
    loop {
        tokio::select! {
            datagram = socket.recv() => {
                let Ok(datagram) = datagram else { return };
                if !is_rtcp(&datagram.data) && let Some(p) = RtpPacket::parse(&datagram.data) {
                    highest = Some(extend_seq(highest, p.sequence_number));
                }
            }
            _ = tick.tick() => {
                if socket.send_to(peer.rtcp_port, peer.report(highest.unwrap_or(0))).await.is_err() {
                    return;
                }
            }
        }
    }
}

pub struct Stream {
    pub rctl: Rctl,
    /// `None` only in tests, where nothing was started on an iPhone.
    client: Option<DisplayServiceClient<Box<dyn ReadWrite>>>,
    video: UdpSocketHandle,
    audio: JoinHandle<()>,
    peer: Peer,
    pictures: Pictures,
    liveness: Interval,
    feedback: Interval,
    started: Instant,
    last_pli: Option<Instant>,
    want_keyframe: bool,
    /// A picture not yet handed out: the caller may drop `next` while it is acknowledged.
    unread: Option<AccessUnit>,
    /// An answer waiting for the pictures ahead of it.
    answer: Option<bool>,
    first_seq: Option<u32>,
    highest_seq: Option<u32>,
    received: u32,
    frames: u32,
    packets_in_frame: u32,
    last_frame_packets: u32,
    last_frame_ts: u32,
}

impl Stream {
    /// Audio first (it creates the screen sharing session), then video on it.
    pub(super) async fn start(
        adapter: &mut AdapterHandle,
        handshake: &mut RsdHandshake,
        bitrate_cap: Option<u64>,
        h264: bool,
    ) -> anyhow::Result<Stream> {
        let mut client = DisplayServiceClient::connect_rsd(adapter, handshake)
            .await
            .map_err(|e| anyhow!("display service: {e}"))?;
        let audio = adapter.bind_udp(0).await.context("bind audio socket")?;
        let video = adapter.bind_udp(0).await.context("bind video socket")?;
        let host_ip = adapter.host_ip().to_string();
        let device_ip = adapter.peer_ip().to_string();
        let session = Uuid::new_v4();
        let call_id = || Uuid::new_v4().to_string().to_uppercase();
        let info = CallInfoBlob {
            call_id: 0,
            client_version: 1,
            device_type: "Mac17,7".into(),
            framework_version: "2205.3.1".into(),
            os_version: "25F71".into(),
            device_name: None,
            audio_device_uid: None,
        };

        let offer =
            build_screen_audio_offer(&call_id(), &info).map_err(|e| anyhow!("audio offer: {e}"))?;
        let params = build_start_audio_parameters(
            &host_ip,
            audio.local_port(),
            &device_ip,
            50000,
            offer,
            CLIENT_SUPPORTED_FEATURES,
            session,
        );
        let answer = client
            .start_media_stream(params)
            .await
            .map_err(|e| anyhow!("start audio stream: {e}"))?;
        let audio_peer = Peer::from_answer(&answer);

        // From here on the device holds a session: stop it on any failure.
        let started = async {
            let audio_peer = audio_peer?;
            let mut offer =
                build_screen_video_offer(&call_id(), &info, Uuid::new_v4().as_u128() as u32)
                    .map_err(|e| anyhow!("video offer: {e}"))?;
            if h264 {
                offer = offer::without_hevc(&offer)?;
            }
            if let Some(cap) = bitrate_cap {
                offer = offer::cap(&offer, cap)?;
            }
            let params = build_start_video_parameters(
                &host_ip,
                video.local_port(),
                &device_ip,
                50001,
                offer,
                CLIENT_SUPPORTED_FEATURES,
                MAIN_DISPLAY,
                session,
            );
            let answer = client
                .start_media_stream(params)
                .await
                .map_err(|e| anyhow!("start video stream: {e}"))?;
            anyhow::Ok((audio_peer, Peer::from_answer(&answer)?))
        }
        .await;
        let (audio_peer, peer) = match started {
            Ok(peers) => peers,
            Err(error) => {
                let _ = client.stop_media_stream().await;
                return Err(error);
            }
        };

        let audio = tokio::spawn(drain_audio(audio, audio_peer));
        Ok(Stream::over(Some(client), video, audio, peer))
    }

    fn over(
        client: Option<DisplayServiceClient<Box<dyn ReadWrite>>>,
        video: UdpSocketHandle,
        audio: JoinHandle<()>,
        peer: Peer,
    ) -> Stream {
        let mut feedback = interval(Duration::from_millis(50));
        feedback.set_missed_tick_behavior(MissedTickBehavior::Delay);
        Stream {
            rctl: Rctl::default(),
            client,
            video,
            audio,
            peer,
            pictures: Pictures::default(),
            liveness: interval(Duration::from_secs(1)),
            feedback,
            started: Instant::now(),
            last_pli: None,
            want_keyframe: false,
            unread: None,
            answer: None,
            first_seq: None,
            highest_seq: None,
            received: 0,
            frames: 0,
            packets_in_frame: 0,
            last_frame_packets: 0,
            last_frame_ts: 0,
        }
    }

    /// A stream read from `video`, for tests over a fake tunnel.
    #[cfg(test)]
    pub(crate) fn fake(video: UdpSocketHandle) -> Stream {
        let peer = Peer {
            rtcp_port: 50001,
            our_ssrc: 1,
            device_ssrc: 2,
        };
        Stream::over(None, video, tokio::spawn(async {}), peer)
    }

    /// Next picture. RTCP feedback is only sent while this is being polled, so
    /// keep calling it for as long as the stream is open.
    pub async fn next(&mut self) -> anyhow::Result<AccessUnit> {
        // Nothing can answer, so only pictures come out.
        let (_, mut none) = mpsc::unbounded_channel();
        loop {
            if let Next::Picture(unit) = self.next_or(&mut none).await? {
                return Ok(unit);
            }
        }
    }

    /// [`Stream::next`], or an answer that reached this side over the tunnel. Only here are
    /// the two in order: the tunnel queues the video that preceded an answer before it
    /// hands the answer over, so it is given once that queue is empty and no picture is
    /// half read.
    pub async fn next_or(
        &mut self,
        answers: &mut mpsc::UnboundedReceiver<bool>,
    ) -> anyhow::Result<Next> {
        loop {
            if let Some(unit) = self.unread.take() {
                return Ok(Next::Picture(unit));
            }
            tokio::select! {
                // The video is looked at before the answer, every time round.
                biased;
                _ = self.liveness.tick() => {
                    let report = self.peer.report(self.highest_seq.unwrap_or(0));
                    self.send(report).await?;
                }
                _ = self.feedback.tick() => self.send_feedback().await?,
                datagram = self.video.recv() => {
                    let datagram = datagram.context("video socket")?;
                    if let Some(unit) = self.receive(&datagram.data) {
                        self.unread = Some(unit);
                        let ack = build_frame_ack(self.peer.our_ssrc, self.last_frame_ts);
                        self.send(ack).await?;
                    }
                }
                Some(answer) = answers.recv(), if self.answer.is_none() => {
                    self.answer = Some(answer);
                }
                () = std::future::ready(()), if self.answer.is_some() && self.packets_in_frame == 0 => {
                    let answer = self.answer.take().context("no answer")?;
                    return Ok(Next::Answer(answer));
                }
            }
        }
    }

    pub fn request_keyframe(&mut self) {
        self.want_keyframe = true;
    }

    pub async fn stop(mut self) {
        self.audio.abort();
        if let Some(client) = &mut self.client {
            // Bounded: a dead link must not hang the exit.
            let _ = tokio::time::timeout(Duration::from_secs(5), client.stop_media_stream()).await;
        }
    }

    fn receive(&mut self, data: &[u8]) -> Option<AccessUnit> {
        if is_rtcp(data) {
            return None;
        }
        let packet = RtpPacket::parse(data)
            .filter(|p| [VIDEO_PAYLOAD_TYPE, h264::PAYLOAD_TYPE].contains(&p.payload_type))?;
        let seq = extend_seq(self.highest_seq, packet.sequence_number);
        self.first_seq.get_or_insert(seq);
        self.highest_seq = Some(seq);
        self.received = self.received.wrapping_add(1);
        self.packets_in_frame += 1;
        let unit = self.pictures.push(&packet);
        if packet.marker {
            self.last_frame_packets = std::mem::take(&mut self.packets_in_frame);
            self.last_frame_ts = packet.timestamp;
            self.frames = self.frames.wrapping_add(1);
        }
        unit
    }

    async fn send_feedback(&mut self) -> anyhow::Result<()> {
        if self.want_keyframe && self.last_pli.is_none_or(|t| t.elapsed() >= PLI_INTERVAL) {
            self.want_keyframe = false;
            self.last_pli = Some(Instant::now());
            self.send(build_pli(self.peer.our_ssrc, self.peer.device_ssrc))
                .await?;
        }
        let (Some(first), Some(highest)) = (self.first_seq, self.highest_seq) else {
            return Ok(());
        };
        let report = match self.rctl {
            Rctl::Idevice => build_rctl(
                self.peer.our_ssrc,
                self.started.elapsed().as_millis() as u16,
                self.frames as u16,
                highest.wrapping_sub(first) as u16,
            ),
            Rctl::Alternative => rctl_alt(
                self.peer.our_ssrc,
                self.last_frame_ts,
                self.last_frame_packets,
                self.received,
            ),
        };
        self.send(report).await
    }

    async fn send(&self, packet: Vec<u8>) -> anyhow::Result<()> {
        self.video
            .send_to(self.peer.rtcp_port, packet)
            .await
            .context("send RTCP")
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.audio.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SC: [u8; 4] = [0, 0, 0, 1];

    fn push(
        p: &mut Pictures,
        seq: u16,
        ts: u32,
        marker: bool,
        payload: &[u8],
    ) -> Option<AccessUnit> {
        let mut raw = vec![0x80, if marker { 0xe4 } else { 100 }];
        raw.extend(seq.to_be_bytes());
        raw.extend(ts.to_be_bytes());
        raw.extend([0, 0, 0, 1]);
        raw.extend(payload);
        p.push(&RtpPacket::parse(&raw).unwrap())
    }

    #[test]
    fn picture_is_flushed_on_marker_only() {
        let mut p = Pictures::default();
        assert!(push(&mut p, 1, 10, false, &[0x02, 0x01, 0xaa]).is_none());
        let au = push(&mut p, 2, 10, true, &[0x02, 0x01, 0xbb]).unwrap();
        assert!(!au.key);
        assert_eq!(
            au.annexb,
            [&SC[..], &[0x02, 0x01, 0xaa], &SC, &[0x02, 0x01, 0xbb]].concat()
        );
    }

    #[test]
    fn access_unit_delimiters_are_removed() {
        let mut p = Pictures::default();
        push(&mut p, 1, 10, true, &[0x02, 0x01, 0xaa]).unwrap();
        // The depacketizer emits an AUD when the timestamp changes.
        let au = push(&mut p, 2, 20, true, &[0x02, 0x01, 0xbb]).unwrap();
        assert_eq!(au.annexb, [&SC[..], &[0x02, 0x01, 0xbb]].concat());
    }

    #[test]
    fn fragments_are_joined_and_idr_is_a_key_picture() {
        let mut p = Pictures::default();
        // FU (type 49) carrying an IDR_W_RADL (type 19) in two halves.
        assert!(push(&mut p, 1, 10, false, &[0x62, 0x01, 0x93, 0x11]).is_none());
        let au = push(&mut p, 2, 10, true, &[0x62, 0x01, 0x53, 0x22]).unwrap();
        assert!(au.key);
        assert_eq!(au.annexb, [&SC[..], &[0x26, 0x01, 0x11, 0x22]].concat());
    }

    #[test]
    fn slice_trailer_is_stripped() {
        let mut p = Pictures::default();
        let trailer = [
            0x04, 0xf0, 0x0a, 0xc0, 0, 0, 0x03, 0, 0, 0x04, 0xec, 0x0a, 0xb0, 0x03,
        ];
        let payload = [&[0x02, 0x01, 0xaa][..], &trailer].concat();
        let au = push(&mut p, 1, 10, true, &payload).unwrap();
        assert_eq!(au.annexb, [&SC[..], &[0x02, 0x01, 0xaa]].concat());
    }

    #[test]
    fn alternative_rctl_layout() {
        let packet = rctl_alt(0x01020304, 0x0012_3400, 3, 0x0001_0005);
        assert_eq!(
            packet,
            [
                &[0x80, 204, 0, 7, 1, 2, 3, 4][..],
                b"RCTL",
                &[0x85, 0, 0, 4],
                &[0x12, 0x34, 0, 0],
                &[0, 0, 0, 3],
                &[0xc2, 0x2a, 0, 0],
                &[0, 0x05, 0xea, 0x61],
            ]
            .concat()
        );
    }

    #[test]
    fn sequence_numbers_survive_wraparound_and_late_packets() {
        let highest = extend_seq(Some(extend_seq(None, 0xfffe)), 1);
        assert_eq!(highest, 0x1_0001);
        assert_eq!(extend_seq(Some(highest), 0xffff), 0x1_0001);
    }

    #[test]
    fn answer_ssrc_names_are_from_the_device_side() {
        let mut config = plist::Dictionary::new();
        for (name, value) in [
            ("SourcePort", 5004u64),
            ("RemoteSSRC", 11),
            ("LocalSSRC", 22),
        ] {
            config.insert(name.into(), value.into());
        }
        let mut connection = plist::Dictionary::new();
        connection.insert("streamConfig".into(), config.into());
        let mut answer = plist::Dictionary::new();
        answer.insert("connection".into(), connection.into());
        let peer = Peer::from_answer(&answer.into()).unwrap();
        assert_eq!(
            (peer.rtcp_port, peer.our_ssrc, peer.device_ssrc),
            (5004, 11, 22)
        );
    }
}
