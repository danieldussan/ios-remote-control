//! Screenshots for the model: downscaling and pixel to HID coordinates.

use anyhow::{Context, bail};
use image::{ImageFormat, codecs::jpeg::JpegEncoder, imageops::FilterType};

/// A native capture (1170x2532) costs many tokens without adding useful precision.
const MAX_SIDE: u32 = 1280;
const HID_MAX: f64 = 65535.0;

pub type Size = (u32, u32);

pub struct Shot {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
    pub size: Size,
}

/// What `shrink` fits a capture for the model into.
pub const MODEL: Size = (MAX_SIDE, MAX_SIDE);

/// JPEG that fits in `bounds`.
pub fn shrink(capture: &[u8], (width, height): Size) -> anyhow::Result<Shot> {
    let mut image = image::load_from_memory(capture).context("unreadable screenshot")?;
    if image.width() > width || image.height() > height {
        image = image.resize(width, height, FilterType::CatmullRom);
    }
    let image = image.to_rgb8();
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, 80).encode_image(&image)?;
    Ok(Shot {
        bytes,
        mime: "image/jpeg",
        size: image.dimensions(),
    })
}

/// The capture as the iPhone sent it.
pub fn native(capture: Vec<u8>) -> anyhow::Result<Shot> {
    let mime = match image::guess_format(&capture)? {
        ImageFormat::Png => "image/png",
        _ => "image/jpeg",
    };
    let size = image::load_from_memory(&capture)
        .context("unreadable screenshot")?
        .to_rgb8()
        .dimensions();
    Ok(Shot {
        bytes: capture,
        mime,
        size,
    })
}

pub fn to_hid((x, y): (i64, i64), (width, height): Size) -> anyhow::Result<(u16, u16)> {
    if !(0..=i64::from(width)).contains(&x) || !(0..=i64::from(height)).contains(&y) {
        bail!("({x}, {y}) esta fuera de la captura de {width}x{height}");
    }
    let scale =
        |value: i64, max: u32| (value as f64 * HID_MAX / f64::from(max)).round_ties_even() as u16;
    Ok((scale(x, width), scale(y, height)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shrink_limits_the_long_side_and_keeps_the_ratio() {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(1170, 2532)
            .write_to(&mut png, ImageFormat::Png)
            .unwrap();
        let png = png.into_inner();
        let shot = shrink(&png, MODEL).unwrap();
        assert_eq!(shot.size, (591, 1280));
        assert_eq!(
            image::load_from_memory(&shot.bytes)
                .unwrap()
                .to_rgb8()
                .dimensions(),
            (591, 1280)
        );
        assert_eq!(native(png).unwrap().size, (1170, 2532));
    }

    #[test]
    fn pixels_map_to_the_hid_range_and_outside_points_are_rejected() {
        assert_eq!(to_hid((0, 0), (591, 1280)).unwrap(), (0, 0));
        assert_eq!(to_hid((591, 640), (591, 1280)).unwrap(), (65535, 32768));
        assert!(to_hid((600, 10), (591, 1280)).is_err());
        assert!(to_hid((-1, 10), (591, 1280)).is_err());
    }
}
