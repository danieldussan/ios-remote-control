//! Lowers the bitrate the video offer allows, for slow links.

use std::io::{Read, Write};

use anyhow::Context;

/// The bitrate ceilings of the screen blob, in the order they appear.
const CEILINGS: [u64; 6] = [
    20_000_000,
    60_000_000,
    40_000_000,
    6_000_000,
    100_000_000,
    75_000_000,
];
const BLOB: &str = "avcMediaStreamNegotiatorMediaBlob";

/// Protobuf varint padded to `len` bytes, so the enclosing length prefixes stay valid.
fn varint(mut value: u64, len: usize) -> Vec<u8> {
    (0..len)
        .map(|i| {
            let byte = (value & 0x7f) as u8 | if i + 1 < len { 0x80 } else { 0 };
            value >>= 7;
            byte
        })
        .collect()
}

fn cap_blob(blob: &mut [u8], bitrate: u64) -> anyhow::Result<()> {
    for ceiling in CEILINGS {
        let len = (64 - ceiling.leading_zeros() as usize).div_ceil(7);
        let from = varint(ceiling, len);
        let at = blob
            .windows(len)
            .position(|w| w == from)
            .context("video offer: bitrate ceiling not found")?;
        blob[at..at + len].copy_from_slice(&varint(bitrate, len));
    }
    Ok(())
}

/// Rewrites the media blob inside the offer.
fn edit(
    offer: &[u8],
    change: impl FnOnce(&mut Vec<u8>) -> anyhow::Result<()>,
) -> anyhow::Result<Vec<u8>> {
    let mut value: plist::Value = plist::from_bytes(offer)?;
    let dict = value.as_dictionary_mut().context("video offer")?;
    let packed = dict
        .get(BLOB)
        .and_then(plist::Value::as_data)
        .context("video offer: no media blob")?;
    let mut blob = Vec::new();
    flate2::read::ZlibDecoder::new(packed).read_to_end(&mut blob)?;
    change(&mut blob)?;
    let mut zlib = flate2::write::ZlibEncoder::new(Vec::new(), Default::default());
    zlib.write_all(&blob)?;
    dict.insert(BLOB.into(), plist::Value::Data(zlib.finish()?));
    let mut out = Vec::new();
    plist::to_writer_binary(&mut out, &value)?;
    Ok(out)
}

/// The same offer with every ceiling replaced by `bitrate` bits per second.
pub fn cap(offer: &[u8], bitrate: u64) -> anyhow::Result<Vec<u8>> {
    edit(offer, |blob| cap_blob(blob, bitrate))
}

fn read_varint(bytes: &mut &[u8]) -> anyhow::Result<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = bytes.split_first().context("video offer: cut short")?;
        *bytes = rest;
        value |= u64::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return Ok(value);
        }
    }
    anyhow::bail!("video offer: bad varint")
}

/// Number, all its bytes, and its body if length-delimited.
type Field<'a> = (u64, &'a [u8], Option<&'a [u8]>);

/// The next protobuf field.
fn field<'a>(bytes: &mut &'a [u8]) -> anyhow::Result<Field<'a>> {
    let whole = *bytes;
    let key = read_varint(bytes)?;
    let mut body = None;
    match key & 7 {
        0 => drop(read_varint(bytes)?),
        2 => {
            let length = usize::try_from(read_varint(bytes)?)?;
            let (head, rest) = bytes
                .split_at_checked(length)
                .context("video offer: cut short")?;
            (body, *bytes) = (Some(head), rest);
        }
        wire => anyhow::bail!("video offer: unknown wire type {wire}"),
    }
    Ok((key >> 3, &whole[..whole.len() - bytes.len()], body))
}

/// The screen settings (field 5) list one codec per field 3, led by its payload type.
fn drop_hevc(blob: &mut Vec<u8>) -> anyhow::Result<()> {
    const SCREEN: u64 = 5;
    const HEVC: [u8; 2] = [0x08, 100];
    let (mut rest, mut out, mut dropped) = (blob.as_slice(), Vec::<u8>::new(), false);
    while !rest.is_empty() {
        let (number, whole, body) = field(&mut rest)?;
        let Some(mut screen) = body.filter(|_| number == SCREEN) else {
            out.extend(whole);
            continue;
        };
        let mut kept = Vec::<u8>::new();
        while !screen.is_empty() {
            let (number, whole, body) = field(&mut screen)?;
            if number == 3 && body.is_some_and(|codec| codec.starts_with(&HEVC)) {
                dropped = true;
            } else {
                kept.extend(whole);
            }
        }
        out.extend(varint(SCREEN << 3 | 2, 1));
        let length = (64 - (kept.len() as u64 | 1).leading_zeros() as usize).div_ceil(7);
        out.extend(varint(kept.len() as u64, length));
        out.extend(kept);
    }
    anyhow::ensure!(dropped, "video offer: HEVC entry not found");
    *blob = out;
    Ok(())
}

/// The same offer with HEVC left out, so the iPhone falls back to H.264.
pub fn without_hevc(offer: &[u8]) -> anyhow::Result<Vec<u8>> {
    edit(offer, drop_hevc)
}

#[cfg(test)]
mod tests {
    use idevice::core_device::display_stream::negotiation::build_screen_media_blob;

    use super::*;
    use crate::viewer::level::Level;

    #[test]
    fn each_level_is_lower_than_the_one_before_and_fits_the_offer() {
        let ceilings = [Level::Light, Level::Fast, Level::Ultra].map(|l| l.ceiling().unwrap());
        assert_eq!(Level::Normal.ceiling(), None);
        assert!(
            ceilings.windows(2).all(|pair| pair[1] < pair[0]),
            "{ceilings:?}"
        );
        for (bitrate, hevc) in ceilings.iter().flat_map(|c| [(*c, true), (*c, false)]) {
            let mut blob = build_screen_media_blob(1, 2);
            if !hevc {
                drop_hevc(&mut blob).unwrap();
            }
            let before = blob.len();
            cap_blob(&mut blob, bitrate).unwrap();
            assert_eq!(blob.len(), before);
            for ceiling in CEILINGS {
                let len = (64 - ceiling.leading_zeros() as usize).div_ceil(7);
                let count = |value| {
                    blob.windows(len)
                        .filter(|w| *w == varint(value, len))
                        .count()
                };
                assert_eq!(count(ceiling), 0, "{ceiling} left");
                assert!(count(bitrate) >= 1);
            }
        }
    }

    // Fails if an `idevice` upgrade changes the blob this patches.
    #[test]
    fn every_ceiling_is_replaced_in_place() {
        let original = build_screen_media_blob(1, 2);
        let mut blob = original.clone();
        cap_blob(&mut blob, 600_000).unwrap();
        assert_eq!(blob.len(), original.len());
        for ceiling in CEILINGS {
            let len = (64 - ceiling.leading_zeros() as usize).div_ceil(7);
            assert!(!blob.windows(len).any(|w| w == varint(ceiling, len)));
        }
        assert!(cap_blob(&mut blob, 600_000).is_err());
    }

    // Fails if an `idevice` upgrade changes the blob this patches.
    #[test]
    fn hevc_is_dropped_and_h264_stays() {
        let mut blob = build_screen_media_blob(1, 2);
        let before = blob.len();
        drop_hevc(&mut blob).unwrap();
        assert!(blob.len() < before);
        assert!(!blob.windows(4).any(|w| w == b"CABA"));
        assert!(blob.windows(9).any(|w| w == b"FLS;SW:1;"));
        assert!(drop_hevc(&mut blob).is_err());
        // The bitrate cap still finds its ceilings afterwards.
        cap_blob(&mut blob, 600_000).unwrap();
    }
}
