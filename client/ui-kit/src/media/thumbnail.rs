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

/// The preview of the picture at `source`, written into `folder` (made if missing, the
/// person's alone; previews there older than a day are swept first). Blocking.
///
/// # Errors
/// Why not, for the log: not a picture the kit decodes, unreadable, or nothing small enough.
pub fn make_preview(source: &Path, folder: &Path) -> Result<Made, String> {
    let bytes = read_capped(source)?;
    if !decodable(&bytes) {
        return Err("not a picture the kit decodes".to_owned());
    }
    let rgba = decode(&bytes)?;
    let (encoded, (width, height), png) = encode_small(rgba.clone())?;
    let blurhash = hash_of(rgba).unwrap_or_default();
    private_folder(folder)?;
    sweep(folder);
    let path = folder.join(unique("preview", if png { "png" } else { "jpg" }));
    write_new(&path, &encoded).map_err(|e| e.to_string())?;
    Ok(Made {
        path,
        size_bytes: u64::try_from(encoded.len()).unwrap_or(u64::MAX),
        width,
        height,
        blurhash,
    })
}

/// Keeps a picture pasted from the clipboard as a file, so it can be sent as any file is:
/// `bytes` in a new file ending in `extension` in `folder` (the app's own, as
/// [`make_preview`]'s), swept as the previews are. Blocking.
///
/// # Errors
/// The folder isn't the app's own, or the file can't be written; the text is for the log.
pub fn keep_pasted(bytes: &[u8], extension: &str, folder: &Path) -> Result<PathBuf, String> {
    private_folder(folder)?;
    sweep(folder);
    let path = folder.join(unique("pasted", extension));
    write_new(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path)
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

/// Makes `folder` if missing, the person's alone (`0700` where folders have modes), and
/// refuses one that is a link or isn't a folder: previews never go where someone else could
/// swap them.
///
/// # Errors
/// Why not, for the log.
fn private_folder(folder: &Path) -> Result<(), String> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder).map_err(|e| e.to_string())?;
    let meta = std::fs::symlink_metadata(folder).map_err(|e| e.to_string())?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err("the previews folder isn't a folder of its own".to_owned());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
        if meta.mode() & 0o077 != 0 {
            std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Writes `bytes` to a new file at `path`, never an existing one (nor through a link).
fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(bytes)
}

/// A new file's name (`kind`: "preview", "pasted"): unique for the run and the moment.
fn unique(kind: &str, extension: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let at = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("{kind}-{at}-{n}.{extension}")
}

/// Removes the previews and pasted pictures in `folder` older than [`KEEP_FOR`] (their uploads are long done).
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
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let ours = name.starts_with("preview-") || name.starts_with("pasted-");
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

    #[test]
    fn a_pasted_picture_is_kept_as_a_file_of_its_own_each_time() {
        let dir = folder("pasted");
        let kept = dir.join("previews");
        let one = keep_pasted(b"one", "png", &kept).unwrap_or_default();
        let two = keep_pasted(b"two", "png", &kept).unwrap_or_default();
        assert_ne!(one, two);
        assert_eq!(std::fs::read(&one).ok().as_deref(), Some(&b"one"[..]));
        // A day later it goes, as the previews do.
        let old = SystemTime::now() - KEEP_FOR - Duration::from_secs(60);
        let file = std::fs::File::options().write(true).open(&one);
        assert!(file.and_then(|f| f.set_modified(old)).is_ok());
        assert!(keep_pasted(b"three", "png", &kept).is_ok());
        assert!(!one.exists() && two.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn previews_go_in_a_folder_of_the_person_s_own_never_through_a_link() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = folder("private");
        let source = dir.join("photo.png");
        write_png(&source, &picture(64, 48, 255));
        let previews = dir.join("previews");
        assert!(make_preview(&source, &previews).is_ok());
        let mode = std::fs::metadata(&previews).map(|m| m.permissions().mode() & 0o777);
        assert_eq!(mode.ok(), Some(0o700));
        let elsewhere = dir.join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap_or_default();
        let linked = dir.join("linked");
        std::os::unix::fs::symlink(&elsewhere, &linked).unwrap_or_default();
        assert!(make_preview(&source, &linked).is_err(), "a link is refused");
        assert_eq!(
            std::fs::read_dir(&elsewhere).map(Iterator::count).ok(),
            Some(0)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
