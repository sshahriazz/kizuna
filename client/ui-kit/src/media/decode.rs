//! Decoding and scaling a picture down, on the background executor: the bytes are read and
//! decoded at full size (EXIF orientation applied, as GPUI's own loader does), cropped to the
//! box's shape for [`Fit::Cover`], scaled down to the box in device pixels (never up: GPUI
//! scales a small picture up when it draws it), and swapped to the BGRA GPUI draws. Only the
//! scaled picture outlives the call. Animated GIF and WebP give their first frame.

use std::io::Cursor;
use std::sync::Arc;

use gpui::RenderImage;
use image::{DynamicImage, Frame, ImageDecoder as _, ImageReader, RgbaImage, imageops};

use super::source::{Fetched, Fit, Origin, Want};

/// A decoded picture, ready to draw.
pub(crate) struct Decoded {
    pub image: Arc<RenderImage>,
    /// Its pixels' size in memory: 4 bytes a pixel.
    pub bytes: usize,
    /// Its size at its source, in pixels.
    pub source: (u32, u32),
}

/// Reads, decodes and scales `origin` for `want`. Runs on the background executor.
pub(crate) fn run(origin: &Origin, want: Want) -> Result<Decoded, String> {
    let rgba = pixels(origin)?;
    let source = rgba.dimensions();
    if source.0 == 0 || source.1 == 0 {
        return Err("the picture has no pixels".to_owned());
    }
    let mut bgra = scale(rgba, want);
    for pixel in bgra.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let (w, h) = bgra.dimensions();
    let bytes = (w as usize) * (h as usize) * 4;
    let image = Arc::new(RenderImage::new(vec![Frame::new(bgra)]));
    Ok(Decoded {
        image,
        bytes,
        source,
    })
}

/// The picture at full size, RGBA.
fn pixels(origin: &Origin) -> Result<RgbaImage, String> {
    match origin {
        Origin::Bytes(bytes) => decode(bytes),
        Origin::File(path) => {
            let bytes = std::fs::read(path)
                .map_err(|e| format!("reading {}: {e}", path.to_string_lossy()))?;
            decode(&bytes)
        }
        Origin::Fetch(fetch) => match fetch()? {
            Fetched::Encoded(bytes) => decode(&bytes),
            Fetched::Pixels {
                width,
                height,
                pixels,
            } => {
                let got = pixels.len();
                RgbaImage::from_raw(width, height, pixels)
                    .ok_or_else(|| format!("{width} × {height} RGBA pixels can't be {got} bytes"))
            }
        },
    }
}

/// Encoded bytes, decoded, turned upright.
pub(super) fn decode(bytes: &[u8]) -> Result<RgbaImage, String> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let orientation = decoder.orientation().map_err(|e| e.to_string())?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    image.apply_orientation(orientation);
    Ok(image.into_rgba8())
}

/// What to take from a picture and the size to scale it to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Plan {
    /// `(x, y, width, height)` of the source.
    pub crop: (u32, u32, u32, u32),
    /// The decoded size, in device pixels.
    pub out: (u32, u32),
}

/// `a / b`, rounded, as a side length (at least 1).
fn ratio(a: u64, b: u64) -> u32 {
    u32::try_from((a + b / 2) / b.max(1))
        .unwrap_or(u32::MAX)
        .max(1)
}

/// How a picture `source` pixels across is fitted to `want`.
///
/// - **Cover:** the largest centred part of the source with the box's shape, scaled down to
///   the box (or kept at its size when it is smaller than the box).
/// - **Contain:** all of the source, scaled down until it fits the box (or kept).
pub(crate) fn plan(source: (u32, u32), want: Want) -> Plan {
    let (sw, sh) = (source.0.max(1), source.1.max(1));
    let (tw, th) = (want.width.max(1), want.height.max(1));
    // Whether the source is wider than the box, compared without dividing.
    let wider = u64::from(sw) * u64::from(th) > u64::from(sh) * u64::from(tw);
    match want.fit {
        Fit::Cover => {
            let (cw, ch) = if wider {
                (
                    ratio(u64::from(sh) * u64::from(tw), u64::from(th)).min(sw),
                    sh,
                )
            } else {
                (
                    sw,
                    ratio(u64::from(sw) * u64::from(th), u64::from(tw)).min(sh),
                )
            };
            let out = if cw > tw || ch > th {
                (tw, th)
            } else {
                (cw, ch)
            };
            Plan {
                crop: ((sw - cw) / 2, (sh - ch) / 2, cw, ch),
                out,
            }
        }
        Fit::Contain => {
            let out = if sw <= tw && sh <= th {
                (sw, sh)
            } else if wider {
                (tw, ratio(u64::from(sh) * u64::from(tw), u64::from(sw)))
            } else {
                (ratio(u64::from(sw) * u64::from(th), u64::from(sh)), th)
            };
            Plan {
                crop: (0, 0, sw, sh),
                out,
            }
        }
    }
}

/// `rgba` cropped and scaled down for `want`.
pub(crate) fn scale(mut rgba: RgbaImage, want: Want) -> RgbaImage {
    let Plan { crop, out } = plan(rgba.dimensions(), want);
    let (x, y, w, h) = crop;
    if out == (w, h) {
        if (x, y, w, h) == (0, 0, rgba.width(), rgba.height()) {
            return rgba;
        }
        return imageops::crop_imm(&rgba, x, y, w, h).to_image();
    }
    // Averaged with premultiplied alpha, so clear pixels don't darken the edges they border.
    let translucent = premultiply(&mut rgba);
    let mut scaled = imageops::thumbnail(&*imageops::crop_imm(&rgba, x, y, w, h), out.0, out.1);
    if translucent {
        unpremultiply(&mut scaled);
    }
    scaled
}

/// Multiplies each pixel's colour by its alpha; whether any pixel wasn't opaque.
pub(crate) fn premultiply(rgba: &mut [u8]) -> bool {
    let mut translucent = false;
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let a = u16::from(pixel[3]);
        if a < 255 {
            translucent = true;
            for c in &mut pixel[..3] {
                *c = ((u16::from(*c) * a + 127) / 255) as u8;
            }
        }
    }
    translucent
}

/// Divides each pixel's colour by its alpha again.
pub(crate) fn unpremultiply(rgba: &mut [u8]) {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let a = u16::from(pixel[3]);
        if (1..255).contains(&a) {
            for c in &mut pixel[..3] {
                *c = ((u16::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}
