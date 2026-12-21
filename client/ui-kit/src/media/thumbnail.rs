//! A picture's preview, made on the sender's device as a file is attached (slice 11.2; owner
//! decision 2026-12-07: the server never decodes a file). The contract's rules, as the server
//! checks the uploaded preview: PNG, JPEG or WebP, its longer side at most 640 px (and at least
//! 32, or the original's if smaller), the original's shape, at most 256 KiB; with a BlurHash
//! of it for readers to see while it loads.
//!
//! [`make_preview`] reads and decodes the picture (turned upright, as it is shown), scales it
//! down, and writes it as JPEG (PNG when it has see-through parts), smaller again until it fits
//! the size. Blocking: run it on the background executor. Only pictures the kit decodes
//! (PNG, JPEG, GIF's first frame, WebP, BMP) get one; videos go without (no decoder here).

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{DynamicImage, ExtendedColorType, ImageEncoder as _, RgbaImage};

use super::blurhash;
use super::decode::{decode, scale};
use super::source::{Fit, Want};

/// A preview's longest side (the contract's `PREVIEW_SIDE_MAX`).
pub const SIDE_MAX: u32 = 640;
/// A preview's longer side at least, or the original's if smaller (`PREVIEW_SIDE_MIN`).
pub const SIDE_MIN: u32 = 32;
/// The largest preview (`PREVIEW_SIZE_MAX`, 256 KiB).
pub const SIZE_MAX: u64 = 256 * 1024;
/// The largest picture read to make one (the contract's largest file).
const READ_MAX: u64 = 100 * 1024 * 1024;
/// The JPEG qualities tried, best first, before the picture is made smaller.
const QUALITIES: [u8; 3] = [82, 70, 55];
/// Previews older than this are swept from the folder as new ones are made.
const KEEP_FOR: Duration = Duration::from_secs(DAY_SECS);
/// A day, in seconds: how long a preview file is kept, not a design value (no token).
const DAY_SECS: u64 = 24 * 60 * 60;

/// A preview made on this device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    /// Where its bytes are (in the folder given).
    pub path: PathBuf,
    pub size_bytes: u64,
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

/// The preview of the picture at `source`, written into `folder` (made if missing; previews
/// there older than a day are swept first). Blocking.
///
/// # Errors
/// Why not, for the log: not a picture the kit decodes, unreadable, or nothing small enough.
pub fn make_preview(source: &Path, folder: &Path) -> Result<Made, String> {
    let size = std::fs::metadata(source).map_err(|e| e.to_string())?.len();
    if size > READ_MAX {
        return Err("too big to read".to_owned());
    }
    let bytes = std::fs::read(source).map_err(|e| e.to_string())?;
    if !decodable(&bytes) {
        return Err("not a picture the kit decodes".to_owned());
    }
    let rgba = decode(&bytes)?;
    let (encoded, (width, height), png) = encode_small(rgba.clone())?;
    let blurhash = hash_of(rgba).unwrap_or_default();
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    sweep(folder);
    let path = folder.join(name(if png { "png" } else { "jpg" }));
    std::fs::write(&path, &encoded).map_err(|e| e.to_string())?;
    Ok(Made {
        path,
        size_bytes: u64::try_from(encoded.len()).unwrap_or(u64::MAX),
        width,
        height,
        blurhash,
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

/// A new preview's file name: unique for the run and the moment.
fn name(extension: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let at = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("preview-{at}-{n}.{extension}")
}

/// Removes the previews in `folder` older than [`KEEP_FOR`] (their uploads are long done).
fn sweep(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|at| now.duration_since(at).ok())
            .is_some_and(|age| age > KEEP_FOR);
        let ours = entry.file_name().to_string_lossy().starts_with("preview-");
        if old && ours {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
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
        let made = make_preview(&source, &dir.join("previews")).expect("made");
        assert_eq!((made.width, made.height), (640, 480));
        assert!(made.size_bytes <= SIZE_MAX);
        assert!(made.path.extension().is_some_and(|e| e == "jpg"));
        let back = std::fs::read(&made.path).unwrap_or_default();
        assert_eq!(
            image::guess_format(&back).ok(),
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
        let made = make_preview(&source, &dir).expect("made");
        assert_eq!((made.width, made.height), (20, 10), "never scaled up");
        assert!(made.path.extension().is_some_and(|e| e == "png"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_isn_t_a_picture_gets_none() {
        let dir = folder("none");
        let source = dir.join("notes.txt");
        std::fs::write(&source, b"just words").unwrap_or_default();
        assert!(!can_preview(&source));
        assert!(make_preview(&source, &dir).is_err());
        assert!(!can_preview(&dir.join("missing.png")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
