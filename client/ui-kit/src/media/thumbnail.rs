//! A picture's preview, made on the sender's device as a file is attached (slice 11.2; owner
//! decision 2026-12-07: the server never decodes a file). The contract's rules, as the server
//! checks the uploaded preview: PNG, JPEG or WebP, its longer side at most 640 px (and at least
//! 32, or the original's if smaller), the original's shape, at most 256 KiB; with a BlurHash
//! of it for readers to see while it loads.
//!
//! [`make_preview`] reads and decodes the picture (turned upright, as it is shown), scales it
//! down, and makes it a JPEG (PNG when it has see-through parts), smaller again until it fits
//! the size; whoever sends it writes it where it goes. Blocking: run it on the background
//! executor. Only pictures the kit decodes
//! (PNG, JPEG, GIF's first frame, WebP, BMP) get one; videos go without (no decoder here).

use std::io::Cursor;
use std::path::Path;

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{DynamicImage, ExtendedColorType, ImageEncoder as _, RgbaImage};

use super::blurhash;
use super::decode::{decode, read_capped, scale};
use super::source::{Fit, Want};

/// A preview's longest side (the contract's `PREVIEW_SIDE_MAX`).
pub const SIDE_MAX: u32 = 640;
/// A preview's longer side at least, or the original's if smaller (`PREVIEW_SIDE_MIN`).
pub const SIDE_MIN: u32 = 32;
/// The largest preview (`PREVIEW_SIZE_MAX`, 256 KiB).
pub const SIZE_MAX: u64 = 256 * 1024;
/// The JPEG qualities tried, best first, before the picture is made smaller.
const QUALITIES: [u8; 3] = [82, 70, 55];

/// A preview made on this device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    pub bytes: Vec<u8>,
    /// Its format, as a file's extension.
    pub extension: &'static str,
    /// Its size, upright.
    pub width: u32,
    pub height: u32,
    /// A BlurHash of it (4 × 3 components, turned for a tall picture).
    pub blurhash: String,
}

/// Whether the file at `path` is a picture the kit can make a preview of, by its first bytes.
#[must_use]
pub fn can_preview(path: &Path) -> bool {
    let mut head = [0u8; 32];
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let Ok(n) = std::io::Read::read(&mut file, &mut head) else {
        return false;
    };
    decodable(&head[..n])
}

/// Whether a file named `name` is a picture by its extension (before its bytes are read): its
/// tile shows `photo` while its preview is made.
#[must_use]
pub fn named_like_picture(name: &str) -> bool {
    const PICTURES: [&str; 8] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "heic", "avif"];
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| PICTURES.iter().any(|p| ext.eq_ignore_ascii_case(p)))
}

fn decodable(head: &[u8]) -> bool {
    matches!(
        image::guess_format(head),
        Ok(image::ImageFormat::Png
            | image::ImageFormat::Jpeg
            | image::ImageFormat::Gif
            | image::ImageFormat::WebP
            | image::ImageFormat::Bmp)
    )
}

/// The preview of the picture at `source`. Blocking.
///
/// # Errors
/// Why not, for the log: not a picture the kit decodes, unreadable, or nothing small enough.
pub fn make_preview(source: &Path) -> Result<Made, String> {
    let bytes = read_capped(source)?;
    if !decodable(&bytes) {
        return Err("not a picture the kit decodes".to_owned());
    }
    let rgba = decode(&bytes)?;
    let (bytes, (width, height), png) = encode_small(rgba.clone())?;
    Ok(Made {
        bytes,
        extension: if png { "png" } else { "jpg" },
        width,
        height,
        blurhash: hash_of(rgba).unwrap_or_default(),
    })
}

/// `rgba` scaled to at most `side` on its longer side, its shape kept.
fn fitted(rgba: RgbaImage, side: u32) -> RgbaImage {
    let want = Want {
        width: side,
        height: side,
        fit: Fit::Contain,
        animate: false,
    };
    scale(rgba, want)
}

/// A preview's bytes, its size, and whether it is PNG.
type Encoded = (Vec<u8>, (u32, u32), bool);

/// `rgba` as a preview's bytes within the size.
fn encode_small(rgba: RgbaImage) -> Result<Encoded, String> {
    let (w, h) = rgba.dimensions();
    let long = w.max(h);
    let floor = SIDE_MIN.min(long).max(1);
    let mut side = SIDE_MAX.min(long);
    let png = rgba.pixels().any(|p| p[3] < 255);
    loop {
        let picture = fitted(rgba.clone(), side);
        let dims = picture.dimensions();
        if png {
            let bytes = png_bytes(&picture)?;
            if bytes.len() as u64 <= SIZE_MAX {
                return Ok((bytes, dims, true));
            }
        } else {
            let rgb = DynamicImage::ImageRgba8(picture).into_rgb8();
            for quality in QUALITIES {
                let bytes = jpeg_bytes(&rgb, quality)?;
                if bytes.len() as u64 <= SIZE_MAX {
                    return Ok((bytes, dims, false));
                }
            }
        }
        if side <= floor {
            return Err("no preview small enough".to_owned());
        }
        side = (side * 3 / 4).max(floor);
    }
}

fn png_bytes(picture: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut out = Cursor::new(Vec::new());
    let (w, h) = picture.dimensions();
    PngEncoder::new(&mut out)
        .write_image(picture.as_raw(), w, h, ExtendedColorType::Rgba8)
        .map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

fn jpeg_bytes(picture: &image::RgbImage, quality: u8) -> Result<Vec<u8>, String> {
    let mut out = Cursor::new(Vec::new());
    let (w, h) = picture.dimensions();
    JpegEncoder::new_with_quality(&mut out, quality)
        .write_image(picture.as_raw(), w, h, ExtendedColorType::Rgb8)
        .map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// A BlurHash of `rgba`, from a small copy: 4 × 3 components, 3 × 4 for a tall picture.
fn hash_of(rgba: RgbaImage) -> Option<String> {
    let small = fitted(rgba, 32);
    let (w, h) = small.dimensions();
    let (x, y) = if h > w { (3, 4) } else { (4, 3) };
    blurhash::encode(small.as_raw(), w, h, x, y)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kizuna-thumbs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap_or_default();
        dir
    }

    /// A noisy picture (so it doesn't compress to nothing), opaque or not.
    fn picture(w: u32, h: u32, alpha: u8) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| {
            let n = (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503)) as u8;
            image::Rgba([n, n.wrapping_mul(3), x as u8, alpha])
        })
    }

    fn write_png(path: &Path, p: &RgbaImage) {
        std::fs::write(path, png_bytes(p).unwrap_or_default()).unwrap_or_default();
    }

    #[test]
    fn a_big_photo_gets_a_small_jpeg_of_its_shape() {
        let dir = folder("photo");
        let source = dir.join("photo.png");
        write_png(&source, &picture(1600, 1200, 255));
        assert!(can_preview(&source));
        let made = make_preview(&source).expect("made");
        assert_eq!((made.width, made.height), (640, 480));
        assert!(made.bytes.len() as u64 <= SIZE_MAX);
        assert_eq!(made.extension, "jpg");
        assert_eq!(
            image::guess_format(&made.bytes).ok(),
            Some(image::ImageFormat::Jpeg)
        );
        assert_eq!(made.blurhash.len(), 4 + 2 * 12);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_see_through_picture_stays_png_and_a_small_one_keeps_its_size() {
        let dir = folder("clear");
        let source = dir.join("icon.png");
        write_png(&source, &picture(20, 10, 128));
        let made = make_preview(&source).expect("made");
        assert_eq!((made.width, made.height), (20, 10), "never scaled up");
        assert_eq!(made.extension, "png");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_isn_t_a_picture_gets_none() {
        let dir = folder("none");
        let source = dir.join("notes.txt");
        std::fs::write(&source, b"just words").unwrap_or_default();
        assert!(!can_preview(&source));
        assert!(make_preview(&source).is_err());
        assert!(!can_preview(&dir.join("missing.png")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
