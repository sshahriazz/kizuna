//! Decoding and scaling a picture down, on the background executor: the bytes are read and
//! decoded at full size (EXIF orientation applied, as GPUI's own loader does), cropped to the
//! box's shape for [`Fit::Cover`], scaled down to the box in device pixels (never up: GPUI
//! scales a small picture up when it draws it), and swapped to the BGRA GPUI draws. Only the
//! scaled picture outlives the call. Animated GIF and WebP give their first frame, unless
//! every frame is asked for ([`Want::animate`]): then each frame is composed, scaled the same
//! way and kept with its delay, within [`FRAMES_MAX`] frames and [`ANIMATION_BYTES_MAX`] bytes
//! (past either, the first frame only).
//!
//! **Bounded.** Pictures come from other people, so every decode is capped before it
//! allocates: no side over [`SIDE_MAX`], no canvas over [`CANVAS_BYTES_MAX`] (checked from the
//! header, then enforced by the decoder's own limits), no file read over [`READ_MAX`], and an
//! animation stops (first frame only) once its frames' canvases add up to [`WORK_MAX`] pixels.
//! A GIF whose screen claims 65535 × 65535 is refused, not allocated.

use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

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

/// The most frames an animated picture keeps.
pub(crate) const FRAMES_MAX: usize = 400;
/// The most bytes of decoded pixels an animated picture's frames take, all told (48 MB).
pub(crate) const ANIMATION_BYTES_MAX: usize = 48 * 1024 * 1024;

/// The longest side a picture may have to be decoded.
pub(crate) const SIDE_MAX: u32 = 8192;
/// The most bytes one decoded canvas may take (RGBA, 128 MB).
pub(crate) const CANVAS_BYTES_MAX: u64 = 128 * 1024 * 1024;
/// The most bytes of a file read to decode it (the contract's largest file).
pub(crate) const READ_MAX: u64 = 100 * 1024 * 1024;
/// The most canvas pixels an animation's frames may take to compose, all told.
pub(crate) const WORK_MAX: u64 = 256 * 1024 * 1024;

/// Whether a canvas `width` × `height` may be decoded.
pub(crate) const fn fits(width: u32, height: u32) -> bool {
    width <= SIDE_MAX
        && height <= SIDE_MAX
        && (width as u64) * (height as u64) * 4 <= CANVAS_BYTES_MAX
}

/// The limits every decoder is given.
fn limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(SIDE_MAX);
    limits.max_image_height = Some(SIDE_MAX);
    limits.max_alloc = Some(CANVAS_BYTES_MAX);
    limits
}

/// The file at `path`, read whole if it is no bigger than [`READ_MAX`] (100 MB): never more is
/// read, whatever the file claims or grows to.
///
/// # Errors
/// It can't be read, or is bigger.
pub fn read_capped(path: &std::path::Path) -> Result<Vec<u8>, String> {
    use std::io::Read as _;
    let shown = || path.to_string_lossy().into_owned();
    let file = std::fs::File::open(path).map_err(|e| format!("reading {}: {e}", shown()))?;
    let mut bytes = Vec::new();
    file.take(READ_MAX + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("reading {}: {e}", shown()))?;
    if bytes.len() as u64 > READ_MAX {
        return Err(format!("{} is too big to show", shown()));
    }
    Ok(bytes)
}

/// Reads, decodes and scales `origin` for `want`. Runs on the background executor; a
/// caller's loader may stop early once `stop` is set (the picture left view).
pub(crate) fn run(origin: &Origin, want: Want, stop: &AtomicBool) -> Result<Decoded, String> {
    if want.animate
        && let Some(bytes) = encoded(origin, stop)?
    {
        if let Some(decoded) = animation(&bytes, want) {
            return Ok(decoded);
        }
        return still(decode(&bytes)?, want);
    }
    still(pixels(origin, stop)?, want)
}

/// `origin`'s encoded bytes, read whole (`None`: the caller's loader gave pixels).
fn encoded(origin: &Origin, stop: &AtomicBool) -> Result<Option<Vec<u8>>, String> {
    match origin {
        Origin::Bytes(bytes) => Ok(Some(bytes.to_vec())),
        Origin::File(path) => read_capped(path).map(Some),
        Origin::Fetch(fetch) => match fetch(stop)? {
            Fetched::Encoded(bytes) => Ok(Some(bytes)),
            Fetched::Pixels { .. } => Ok(None),
        },
    }
}

/// Every frame of an animated GIF or WebP in `bytes`, scaled for `want`; `None` for a still
/// picture, one that doesn't decode as frames, or one past the frame budget.
fn animation(bytes: &[u8], want: Want) -> Option<Decoded> {
    use image::AnimationDecoder as _;
    use image::ImageDecoder as _;
    use image::codecs::gif::GifDecoder;
    use image::codecs::webp::WebPDecoder;
    // Each frame is composed on a canvas the header's size: checked before anything is made.
    let (frames, canvas) = match image::guess_format(bytes).ok()? {
        image::ImageFormat::Gif => {
            let mut decoder = GifDecoder::new(Cursor::new(bytes)).ok()?;
            let canvas = decoder.dimensions();
            if !fits(canvas.0, canvas.1) {
                return None;
            }
            decoder.set_limits(limits()).ok()?;
            (decoder.into_frames(), canvas)
        }
        image::ImageFormat::WebP => {
            let decoder = WebPDecoder::new(Cursor::new(bytes)).ok()?;
            let canvas = decoder.dimensions();
            if !decoder.has_animation() || !fits(canvas.0, canvas.1) {
                return None;
            }
            (decoder.into_frames(), canvas)
        }
        _ => return None,
    };
    let per_frame = u64::from(canvas.0) * u64::from(canvas.1);
    let mut out = Vec::new();
    let (mut total, mut source, mut work) = (0usize, (0, 0), 0u64);
    for frame in frames.take(FRAMES_MAX + 1) {
        work += per_frame;
        if work > WORK_MAX {
            return None;
        }
        let frame = frame.ok()?;
        let delay = frame.delay();
        let rgba = frame.into_buffer();
        source = rgba.dimensions();
        let mut bgra = scale(rgba, want);
        for pixel in bgra.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        let (w, h) = bgra.dimensions();
        total += (w as usize) * (h as usize) * 4;
        if out.len() >= FRAMES_MAX || total > ANIMATION_BYTES_MAX {
            return None;
        }
        out.push(Frame::from_parts(bgra, 0, 0, delay));
    }
    if out.len() < 2 || source.0 == 0 || source.1 == 0 {
        return None;
    }
    Some(Decoded {
        image: Arc::new(RenderImage::new(out)),
        bytes: total,
        source,
    })
}

/// `rgba` scaled for `want`, as one frame.
fn still(rgba: RgbaImage, want: Want) -> Result<Decoded, String> {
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
fn pixels(origin: &Origin, stop: &AtomicBool) -> Result<RgbaImage, String> {
    match origin {
        Origin::Bytes(bytes) => decode(bytes),
        Origin::File(path) => decode(&read_capped(path)?),
        Origin::Fetch(fetch) => match fetch(stop)? {
            Fetched::Encoded(bytes) => decode(&bytes),
            Fetched::Pixels {
                width,
                height,
                pixels,
            } => {
                if !fits(width, height) {
                    return Err(format!("{width} × {height} is too big to show"));
                }
                let got = pixels.len();
                RgbaImage::from_raw(width, height, pixels)
                    .ok_or_else(|| format!("{width} × {height} RGBA pixels can't be {got} bytes"))
            }
        },
    }
}

/// Encoded bytes, decoded, turned upright; refused past [`SIDE_MAX`] or [`CANVAS_BYTES_MAX`]
/// before anything is allocated.
pub(crate) fn decode(bytes: &[u8]) -> Result<RgbaImage, String> {
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    reader.limits(limits());
    let mut decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    let (w, h) = decoder.dimensions();
    if !fits(w, h) {
        return Err(format!("{w} × {h} is too big to show"));
    }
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

#[cfg(test)]
#[path = "decode_tests.rs"]
mod tests;
