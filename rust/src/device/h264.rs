//! H.264 RTP depacketization (RFC 6184), for viewers that cannot decode HEVC.

use super::stream::{AccessUnit, START_CODE};

pub(super) const PAYLOAD_TYPE: u8 = 123;
const IDR: u8 = 5;
const STAP_A: u8 = 24;
const FU_A: u8 = 28;

#[derive(Default)]
pub(super) struct Depacketizer {
    /// SPS and PPS, repeated before every key picture.
    parameters: Vec<u8>,
    picture: Vec<u8>,
    /// A NAL unit being joined from its fragments.
    fragment: Vec<u8>,
    key: bool,
    next: Option<u16>,
}

/// SPS and PPS out of the `avcC` box, in Annex-B.
fn parameter_sets(description: &[u8]) -> Option<Vec<u8>> {
    let at = description.windows(4).position(|w| w == b"avcC")?;
    // Version, profile, compatibility, level and NAL length size.
    let mut rest = description.get(at + 9..)?;
    let mut out = Vec::new();
    for count_bits in [0x1f, 0xff] {
        let (&count, tail) = rest.split_first()?;
        rest = tail;
        for _ in 0..count & count_bits {
            let length = usize::from(u16::from_be_bytes(rest.get(..2)?.try_into().ok()?));
            out.extend(START_CODE);
            out.extend(rest.get(2..2 + length)?);
            rest = &rest[2 + length..];
        }
    }
    Some(out)
}

impl Depacketizer {
    fn unit(&mut self, nal: &[u8]) {
        // Type 0 is unspecified: the iPhone sends it and decoders do not need it.
        let kind = nal.first().map_or(0, |header| header & 0x1f);
        if kind == 0 {
            return;
        }
        self.key |= kind == IDR;
        self.picture.extend(START_CODE);
        self.picture.extend(nal);
    }

    fn aggregate(&mut self, mut rest: &[u8]) {
        while let [high, low, tail @ ..] = rest {
            let length = usize::from(u16::from_be_bytes([*high, *low]));
            let Some(nal) = tail.get(..length) else {
                return;
            };
            self.unit(nal);
            rest = &tail[length..];
        }
    }

    pub(super) fn push(
        &mut self,
        sequence: u16,
        marker: bool,
        payload: &[u8],
    ) -> Option<AccessUnit> {
        // A fragment with a hole in it is not a NAL unit any more.
        if self
            .next
            .replace(sequence.wrapping_add(1))
            .is_some_and(|next| next != sequence)
        {
            self.fragment.clear();
        }
        match *payload {
            // The forbidden bit: not a NAL unit, but the `avc1` sample description.
            [header, ..] if header & 0x80 != 0 => {
                if let Some(parameters) = parameter_sets(payload) {
                    self.parameters = parameters;
                }
            }
            [indicator, header, ref data @ ..] if indicator & 0x1f == FU_A => {
                if header & 0x80 != 0 {
                    self.fragment.clear();
                    self.fragment.push(indicator & 0xe0 | header & 0x1f);
                }
                if !self.fragment.is_empty() {
                    self.fragment.extend(data);
                    if header & 0x40 != 0 {
                        let nal = std::mem::take(&mut self.fragment);
                        self.unit(&nal);
                    }
                }
            }
            [header, ref data @ ..] if header & 0x1f == STAP_A => self.aggregate(data),
            _ => self.unit(payload),
        }
        if !marker || self.picture.is_empty() {
            return None;
        }
        let key = std::mem::take(&mut self.key);
        let mut annexb = if key {
            self.parameters.clone()
        } else {
            Vec::new()
        };
        annexb.append(&mut self.picture);
        Some(AccessUnit { key, annexb })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn annexb(list: &[&[u8]]) -> Vec<u8> {
        list.iter()
            .flat_map(|n| [&START_CODE[..], n].concat())
            .collect()
    }

    /// The shape the iPhone sends: a header, then `avcC` with one SPS and one PPS.
    fn description() -> Vec<u8> {
        [
            &[0x92, 0xe6, 0xc0, 0xa3][..],
            b"avc1....avcC",
            &[1, 0x64, 0, 0x33, 0xff, 0xe1, 0, 4, 0x27, 0x64, 0, 0x33],
            &[1, 0, 2, 0x28, 0x4a],
            &[0xe3, 0xcb],
        ]
        .concat()
    }

    #[test]
    fn a_fragmented_key_picture_carries_the_parameter_sets() {
        let mut d = Depacketizer::default();
        assert!(d.push(1, false, &description()).is_none());
        assert!(d.push(2, false, &[0x3c, 0x85, 0xaa]).is_none());
        let unit = d.push(3, true, &[0x3c, 0x45, 0xbb]).unwrap();
        assert!(unit.key);
        assert_eq!(
            unit.annexb,
            annexb(&[&[0x27, 0x64, 0, 0x33], &[0x28, 0x4a], &[0x25, 0xaa, 0xbb]])
        );
        let delta = d.push(4, true, &[0x21, 0xcc]).unwrap();
        assert!(!delta.key);
        assert_eq!(delta.annexb, annexb(&[&[0x21, 0xcc]]));
    }

    #[test]
    fn a_fragment_with_a_lost_packet_is_dropped() {
        let mut d = Depacketizer::default();
        d.push(1, false, &[0x3c, 0x81, 0xaa]);
        assert!(d.push(3, true, &[0x3c, 0x41, 0xbb]).is_none());
    }

    #[test]
    fn aggregated_and_unspecified_units() {
        let mut d = Depacketizer::default();
        let stap = [0x38, 0, 2, 0x21, 0xaa, 0, 2, 0x00, 0xbb, 0, 9, 0x21];
        let unit = d.push(1, true, &stap).unwrap();
        assert_eq!(unit.annexb, annexb(&[&[0x21, 0xaa]]));
    }
}
