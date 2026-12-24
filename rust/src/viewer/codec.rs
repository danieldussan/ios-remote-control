//! Just enough Annex-B parsing: the WebCodecs codec string and the pictures of a replay file (HEVC).

use crate::device::AccessUnit;

const START_CODE: [u8; 4] = [0, 0, 0, 1];
const SPS: u8 = 33;
const AUD: u8 = 35;

fn kind(nal: &[u8]) -> u8 {
    (nal[0] >> 1) & 0x3f
}

/// NAL units without start codes.
fn nals(data: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i..i + 3] == [0, 0, 1] {
            starts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    (0..starts.len())
        .filter_map(|k| {
            let end = starts.get(k + 1).map_or(data.len(), |next| next - 3);
            let mut nal = &data[starts[k]..end];
            // The zero that belongs to the next four byte start code.
            while let [rest @ .., 0] = nal {
                nal = rest;
            }
            (!nal.is_empty()).then_some(nal)
        })
        .collect()
}

/// `avc1.PPCCLL` from an H.264 SPS. An HEVC NAL header starts on an even byte, so an
/// odd one with type 7 can only be H.264.
fn h264_codec_string(annexb: &[u8]) -> Option<String> {
    let sps = nals(annexb)
        .into_iter()
        .find(|n| n[0] & 0x9f == 0x07 && n[0] & 1 == 1)?;
    let &[_, profile, compat, level, ..] = sps else {
        return None;
    };
    Some(format!("avc1.{profile:02X}{compat:02X}{level:02X}"))
}

/// The WebCodecs codec of a key picture: `avc1.*`, or
/// `hev1.<space><profile>.<compat>.<tier><level>.<constraints>` from the SPS.
pub fn codec_string(annexb: &[u8]) -> Option<String> {
    if let Some(codec) = h264_codec_string(annexb) {
        return Some(codec);
    }
    let sps = nals(annexb).into_iter().find(|n| kind(n) == SPS)?;
    let mut zeros = 0;
    let rbsp: Vec<u8> = sps
        .iter()
        .copied()
        .filter(|&byte| {
            let emulation = zeros >= 2 && byte == 3;
            zeros = if byte == 0 { zeros + 1 } else { 0 };
            !emulation
        })
        .collect();
    // NAL header (2) and one byte of ids, then profile_tier_level.
    let ptl = rbsp.get(3..15)?;
    let space = ["", "A", "B", "C"][usize::from(ptl[0] >> 6)];
    let tier = if ptl[0] & 0x20 == 0 { 'L' } else { 'H' };
    let compat = u32::from_be_bytes(ptl[1..5].try_into().ok()?).reverse_bits();
    let mut codec = format!("hev1.{space}{}.{compat:X}.{tier}{}", ptl[0] & 0x1f, ptl[11]);
    let constraints = &ptl[5..11];
    let used = constraints
        .iter()
        .rposition(|&b| b != 0)
        .map_or(0, |i| i + 1);
    for byte in &constraints[..used] {
        codec.push_str(&format!(".{byte:X}"));
    }
    Some(codec)
}

/// One entry per picture; parameter sets and SEI travel with the slice that follows them.
pub fn pictures(data: &[u8]) -> Vec<AccessUnit> {
    let mut units: Vec<AccessUnit> = Vec::new();
    let mut prefix = Vec::new();
    for nal in nals(data) {
        let kind = kind(nal);
        if kind == AUD {
            continue;
        }
        if kind >= 32 {
            prefix.extend(START_CODE);
            prefix.extend(nal);
            continue;
        }
        // first_slice_segment_in_pic_flag
        if units.is_empty() || nal.get(2).is_some_and(|b| b & 0x80 != 0) {
            units.push(AccessUnit {
                key: false,
                annexb: Vec::new(),
            });
        }
        if let Some(unit) = units.last_mut() {
            unit.key |= (19..=21).contains(&kind);
            unit.annexb.append(&mut prefix);
            unit.annexb.extend(START_CODE);
            unit.annexb.extend(nal);
        }
    }
    units
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Main profile, level 5.0, constraint byte 0x90, with its emulation prevention bytes.
    const SPS_NAL: [u8; 19] = [
        0x42, 0x01, 0x01, 0x01, 0x60, 0, 0, 0x03, 0, 0x90, 0, 0, 0x03, 0, 0, 0x03, 0, 0x96, 0xa0,
    ];

    fn annexb(list: &[&[u8]]) -> Vec<u8> {
        list.iter()
            .flat_map(|n| [&START_CODE[..], n].concat())
            .collect()
    }

    #[test]
    fn codec_string_comes_from_the_sps() {
        let data = annexb(&[&[0x40, 0x01, 0x0c], &SPS_NAL]);
        assert_eq!(codec_string(&data).as_deref(), Some("hev1.1.6.L150.90"));
    }

    #[test]
    fn h264_codec_string_comes_from_the_sps() {
        let data = annexb(&[&[0x27, 0x64, 0x00, 0x33], &[0x25, 0xaa]]);
        assert_eq!(codec_string(&data).as_deref(), Some("avc1.640033"));
    }

    #[test]
    fn codec_string_needs_a_whole_sps() {
        assert_eq!(codec_string(&annexb(&[&[0x02, 0x01, 0xaa]])), None);
        assert_eq!(codec_string(&annexb(&[&SPS_NAL[..8]])), None);
    }

    #[test]
    fn pictures_split_on_the_first_slice_of_each() {
        let data = annexb(&[
            &[0x46, 0x01, 0x50], // AUD, dropped
            &[0x40, 0x01, 0x0c], // VPS
            &[0x26, 0x01, 0x80], // IDR, first slice
            &[0x26, 0x01, 0x10], // IDR, second slice
            &[0x02, 0x01, 0x80], // delta
        ]);
        let units = pictures(&data);
        assert_eq!(units.len(), 2);
        assert!(units[0].key && !units[1].key);
        assert_eq!(
            units[0].annexb,
            annexb(&[
                &[0x40, 0x01, 0x0c],
                &[0x26, 0x01, 0x80],
                &[0x26, 0x01, 0x10]
            ])
        );
        assert_eq!(units[1].annexb, annexb(&[&[0x02, 0x01, 0x80]]));
    }
}
