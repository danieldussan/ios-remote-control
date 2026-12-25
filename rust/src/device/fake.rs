//! A tunnel to an iPhone made of packets, for tests: the real IP stack on this side, and on
//! the other a peer that answers lockdown late, the way a slow link does.

use std::{
    collections::VecDeque,
    net::{IpAddr, Ipv6Addr},
    time::Duration,
};

use idevice::tcp::{
    adapter::Adapter,
    handle::AdapterHandle,
    packets::{Ipv6Packet, ProtocolNumber, TcpFlags, TcpPacket, UdpPacket},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::mpsc,
    time::{Instant, sleep_until},
};

const HOST: Ipv6Addr = Ipv6Addr::new(0xfd00, 0, 0, 0, 0, 0, 0, 1);
const PEER: Ipv6Addr = Ipv6Addr::new(0xfd00, 0, 0, 0, 0, 0, 0, 2);
pub const PORT: u16 = 62078;

enum Order {
    /// A datagram to a port of the host, sent at once.
    Now(u16, Vec<u8>),
    /// One that goes right ahead of the next lockdown value.
    AheadOfValue(u16, Vec<u8>),
}

pub struct Fake {
    orders: mpsc::UnboundedSender<Order>,
    /// When each datagram from this side reached the peer.
    pub heard: mpsc::UnboundedReceiver<Instant>,
}

impl Fake {
    pub fn datagram(&self, port: u16, data: Vec<u8>) {
        let _ = self.orders.send(Order::Now(port, data));
    }

    pub fn ahead_of_value(&self, port: u16, data: Vec<u8>) {
        let _ = self.orders.send(Order::AheadOfValue(port, data));
    }
}

/// SYN-ACKs and lockdown answers arrive `trip` after what they answer.
pub fn tunnel(trip: Duration) -> (AdapterHandle, Fake) {
    let (host, peer) = tokio::io::duplex(1 << 20);
    let (mut from_host, mut to_host) = tokio::io::split(peer);
    let adapter = Adapter::new(Box::new(host), IpAddr::V6(HOST), IpAddr::V6(PEER));
    let (orders, mut ordered) = mpsc::unbounded_channel();
    let (hear, heard) = mpsc::unbounded_channel();

    let (packets, mut received) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        loop {
            let mut header = [0; 40];
            if from_host.read_exact(&mut header).await.is_err() {
                return;
            }
            let length = u16::from_be_bytes([header[4], header[5]]);
            let mut payload = vec![0; usize::from(length)];
            if from_host.read_exact(&mut payload).await.is_err() {
                return;
            }
            let _ = packets.send((header[6], payload));
        }
    });

    tokio::spawn(async move {
        let mut links: std::collections::HashMap<u16, Link> = Default::default();
        let mut ahead = Vec::new();
        // Each with the time it arrives; all take as long, so they stay in order.
        let mut late: VecDeque<(Instant, u16, Late)> = VecDeque::new();
        loop {
            let due = late.front().map(|(at, ..)| *at);
            let out = tokio::select! {
                Some((protocol, payload)) = received.recv() => {
                    if protocol == ProtocolNumber::Udp as u8 {
                        let _ = hear.send(Instant::now());
                        continue;
                    }
                    let packet = TcpPacket::parse(&payload).expect("TCP from the host");
                    let port = packet.source_port;
                    let link = links.entry(port).or_default();
                    if packet.flags.syn {
                        // A SYN sent again is already being answered.
                        if std::mem::replace(&mut link.opened, true) {
                            continue;
                        }
                        link.expects = packet.sequence_number.wrapping_add(1);
                        late.push_back((Instant::now() + trip, port, Late::Accept));
                        continue;
                    }
                    if packet.payload.is_empty() || packet.sequence_number != link.expects {
                        continue;
                    }
                    link.expects = link.expects.wrapping_add(packet.payload.len() as u32);
                    link.buffer.extend(&packet.payload);
                    for answer in link.requests() {
                        late.push_back((Instant::now() + trip, port, answer));
                    }
                    vec![link.segment(port, TcpFlags { ack: true, ..Default::default() }, &[])]
                }
                () = sleep_until(due.unwrap_or_else(Instant::now)), if due.is_some() => {
                    let (_, port, answer) = late.pop_front().expect("one is due");
                    let link = links.entry(port).or_default();
                    match answer {
                        Late::Accept => {
                            let flags = TcpFlags { syn: true, ack: true, ..Default::default() };
                            let segment = link.segment(port, flags, &[]);
                            link.sequence = link.sequence.wrapping_add(1);
                            vec![segment]
                        }
                        Late::Plist(body, value) => {
                            let mut out = Vec::new();
                            if value {
                                out.append(&mut ahead);
                            }
                            let flags = TcpFlags { psh: true, ack: true, ..Default::default() };
                            let segment = link.segment(port, flags, &body);
                            link.sequence = link.sequence.wrapping_add(body.len() as u32);
                            out.push(segment);
                            out
                        }
                    }
                }
                Some(order) = ordered.recv() => match order {
                    Order::Now(port, data) => vec![udp(port, &data)],
                    Order::AheadOfValue(port, data) => {
                        ahead.push(udp(port, &data));
                        continue;
                    }
                },
                else => return,
            };
            for packet in out {
                if to_host.write_all(&packet).await.is_err() {
                    return;
                }
            }
        }
    });

    (adapter.to_async_handle(), Fake { orders, heard })
}

fn udp(port: u16, data: &[u8]) -> Vec<u8> {
    let datagram = UdpPacket::create(IpAddr::V6(PEER), IpAddr::V6(HOST), 50001, port, data);
    Ipv6Packet::create(PEER, HOST, ProtocolNumber::Udp, 255, &datagram)
}

enum Late {
    Accept,
    /// A framed plist, and whether it answers a `GetValue`.
    Plist(Vec<u8>, bool),
}

/// One TCP connection the host opened.
#[derive(Default)]
struct Link {
    opened: bool,
    sequence: u32,
    expects: u32,
    buffer: Vec<u8>,
}

impl Link {
    fn segment(&self, port: u16, flags: TcpFlags, data: &[u8]) -> Vec<u8> {
        let segment = TcpPacket::create(
            IpAddr::V6(PEER),
            IpAddr::V6(HOST),
            PORT,
            port,
            self.sequence,
            self.expects,
            flags,
            u16::MAX - 1,
            &[],
            data,
        );
        Ipv6Packet::create(PEER, HOST, ProtocolNumber::Tcp, 255, &segment)
    }

    /// What answers the whole lockdown requests buffered so far.
    fn requests(&mut self) -> Vec<Late> {
        let mut answers = Vec::new();
        while let Some(length) = self.buffer.first_chunk::<4>() {
            let end = 4 + u32::from_be_bytes(*length) as usize;
            if self.buffer.len() < end {
                break;
            }
            let body: Vec<u8> = self.buffer.drain(..end).skip(4).collect();
            let request: plist::Dictionary = plist::from_bytes(&body).expect("a plist");
            match request["Request"].as_string() {
                Some("RSDCheckin") => {
                    answers.push(frame("RSDCheckin", false));
                    answers.push(frame("StartService", false));
                }
                _ => answers.push(frame("GetValue", true)),
            }
        }
        answers
    }
}

fn frame(request: &str, value: bool) -> Late {
    let mut answer = plist::Dictionary::new();
    answer.insert("Request".into(), request.into());
    if value {
        answer.insert("Value".into(), false.into());
    }
    let mut body = Vec::new();
    plist::to_writer_xml(&mut body, &answer).expect("a plist");
    let mut framed = (body.len() as u32).to_be_bytes().to_vec();
    framed.extend(body);
    Late::Plist(framed, value)
}

/// One H.264 picture as one RTP packet, or two: an SPS ahead of a key one.
pub fn picture(sequence: &mut u16, key: bool, tag: u8) -> Vec<Vec<u8>> {
    let mut packets = Vec::new();
    let mut push = |marker: bool, nal: &[u8]| {
        // Version 2; payload type 123 is H.264.
        let mut packet = vec![0x80, 123 | u8::from(marker) << 7];
        packet.extend(sequence.to_be_bytes());
        packet.extend([0; 8]);
        packet.extend(nal);
        packets.push(packet);
        *sequence = sequence.wrapping_add(1);
    };
    if key {
        push(false, &[0x67, 0x64, 0, 0x33]);
        push(true, &[0x65, tag]);
    } else {
        push(true, &[0x61, tag]);
    }
    packets
}
