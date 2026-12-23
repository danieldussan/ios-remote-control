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

/// The same offer with every ceiling replaced by `bitrate` bits per second.
pub fn cap(offer: &[u8], bitrate: u64) -> anyhow::Result<Vec<u8>> {
    let mut value: plist::Value = plist::from_bytes(offer)?;
    let dict = value.as_dictionary_mut().context("video offer")?;
    let packed = dict
        .get(BLOB)
        .and_then(plist::Value::as_data)
        .context("video offer: no media blob")?;
    let mut blob = Vec::new();
    flate2::read::ZlibDecoder::new(packed).read_to_end(&mut blob)?;
    cap_blob(&mut blob, bitrate)?;
    let mut zlib = flate2::write::ZlibEncoder::new(Vec::new(), Default::default());
    zlib.write_all(&blob)?;
    dict.insert(BLOB.into(), plist::Value::Data(zlib.finish()?));
    let mut out = Vec::new();
    plist::to_writer_binary(&mut out, &value)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use idevice::core_device::display_stream::negotiation::build_screen_media_blob;

    use super::*;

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
}
