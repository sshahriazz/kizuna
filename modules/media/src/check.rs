//! The checks a file's plaintext passes as it streams in: its real type
//! from its first bytes (programs refused; [`crate::sniff`]), its SHA-256,
//! and an image's size when its first chunk tells it. A preview (11.2)
//! then has to fit its file ([`preview_fits`]), from those alone.

use aws_lc_rs::digest;

use crate::sniff::{Sniffed, sniff};

/// The file is a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refused;

/// What the checks learned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub content_type: &'static str,
    pub sha256: Vec<u8>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// Checks a file chunk by chunk (feed every chunk, in order, at least one).
pub struct Check {
    sha: digest::Context,
    content_type: Option<&'static str>,
    dims: Option<(u32, u32)>,
}

impl std::fmt::Debug for Check {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Check")
            .field("content_type", &self.content_type)
            .finish_non_exhaustive()
    }
}

impl Default for Check {
    fn default() -> Self {
        Self::new()
    }
}

impl Check {
    #[must_use]
    pub fn new() -> Self {
        Self {
            sha: digest::Context::new(&digest::SHA256),
            content_type: None,
            dims: None,
        }
    }

    /// The next chunk.
    ///
    /// # Errors
    /// `Refused` when the first one shows a program.
    pub fn feed(&mut self, chunk: &[u8]) -> Result<(), Refused> {
        if self.content_type.is_none() {
            let Sniffed::Type(t) = sniff(chunk) else {
                return Err(Refused);
            };
            self.content_type = Some(t);
            if t.starts_with("image/") {
                self.dims = imagesize::blob_size(chunk).ok().and_then(|s| {
                    Some((u32::try_from(s.width).ok()?, u32::try_from(s.height).ok()?))
                });
            }
        }
        self.sha.update(chunk);
        Ok(())
    }

    /// What was learned; a file never fed is `application/octet-stream`.
    #[must_use]
    pub fn finish(self) -> Checked {
        Checked {
            content_type: self.content_type.unwrap_or("application/octet-stream"),
            sha256: self.sha.finish().as_ref().to_vec(),
            width: self.dims.map(|d| d.0),
            height: self.dims.map(|d| d.1),
        }
    }
}

/// What a preview may be (11.2): the contract's limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreviewRules<'a> {
    /// Its sniffed types.
    pub types: &'a [&'a str],
    /// Its longest side.
    pub side_max: u32,
    /// Its longer side at least (or the original's, if smaller).
    pub side_min: u32,
}

/// Why a preview doesn't fit its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Misfit {
    /// Not one of the types.
    Type,
    /// No size in its header, or too large or too small.
    Size,
    /// Not the original's shape.
    Shape,
}

/// Whether a preview `checked` (its sniffed type and header size) fits an
/// original of `original` (width, height): one of the types, within the
/// sides, and the original's shape either way round (an EXIF-turned
/// photo) within a pixel of rounding. Nothing is decoded.
///
/// # Errors
/// The [`Misfit`].
pub fn preview_fits(
    rules: &PreviewRules<'_>,
    checked: &Checked,
    original: (u32, u32),
) -> Result<(), Misfit> {
    if !rules.types.contains(&checked.content_type) {
        return Err(Misfit::Type);
    }
    let (Some(w), Some(h)) = (checked.width, checked.height) else {
        return Err(Misfit::Size);
    };
    let long = w.max(h);
    let floor = rules.side_min.min(original.0.max(original.1)).max(1);
    if w == 0 || h == 0 || long > rules.side_max || long < floor {
        return Err(Misfit::Size);
    }
    // w/h against ow/oh: |w·oh − h·ow| ≤ ow + oh when each side is the
    // original's scaled and rounded (off by at most one pixel).
    let shaped = |(ow, oh): (u32, u32)| {
        let (w, h, ow, oh) = (u64::from(w), u64::from(h), u64::from(ow), u64::from(oh));
        (w * oh).abs_diff(h * ow) <= ow + oh
    };
    if shaped(original) || shaped((original.1, original.0)) {
        Ok(())
    } else {
        Err(Misfit::Shape)
    }
}

/// Whether a picture (11.5) `checked` fits `rules`: one of the types,
/// within the sides, and square within a pixel or two of rounding (the
/// app crops it). A preview's check against a square of the largest side.
///
/// # Errors
/// The [`Misfit`].
pub fn picture_fits(rules: &PreviewRules<'_>, checked: &Checked) -> Result<(), Misfit> {
    preview_fits(rules, checked, (rules.side_max, rules.side_max))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_small_squares() {
        const PICTURES: PreviewRules<'static> = PreviewRules {
            types: &["image/png", "image/jpeg", "image/webp"],
            side_max: 512,
            side_min: 32,
        };
        for (w, h) in [(512, 512), (256, 256), (32, 32), (200, 201)] {
            assert_eq!(picture_fits(&PICTURES, &png(w, h)), Ok(()), "{w}×{h}");
        }
        assert_eq!(picture_fits(&PICTURES, &png(512, 400)), Err(Misfit::Shape));
        assert_eq!(picture_fits(&PICTURES, &png(1024, 1024)), Err(Misfit::Size));
        assert_eq!(picture_fits(&PICTURES, &png(16, 16)), Err(Misfit::Size));
    }

    const RULES: PreviewRules<'static> = PreviewRules {
        types: &["image/png", "image/jpeg", "image/webp"],
        side_max: 640,
        side_min: 32,
    };

    fn png(w: u32, h: u32) -> Checked {
        Checked {
            content_type: "image/png",
            sha256: Vec::new(),
            width: Some(w),
            height: Some(h),
        }
    }

    #[test]
    fn previews_fit_by_type_size_and_shape() {
        // A 4032×3024 photo: 640×480, rounded either way, or turned.
        for (w, h) in [(640, 480), (640, 479), (639, 480), (480, 640)] {
            assert_eq!(
                preview_fits(&RULES, &png(w, h), (4032, 3024)),
                Ok(()),
                "{w}×{h}"
            );
        }
        // A 1920×1080 video's frame.
        assert_eq!(preview_fits(&RULES, &png(640, 360), (1920, 1080)), Ok(()));
        // A small original: its own size is enough.
        assert_eq!(preview_fits(&RULES, &png(16, 8), (16, 8)), Ok(()));
        assert_eq!(
            preview_fits(&RULES, &png(640, 640), (4032, 3024)),
            Err(Misfit::Shape)
        );
        assert_eq!(
            preview_fits(&RULES, &png(640, 400), (1920, 1080)),
            Err(Misfit::Shape)
        );
        assert_eq!(
            preview_fits(&RULES, &png(1280, 960), (4032, 3024)),
            Err(Misfit::Size)
        );
        assert_eq!(
            preview_fits(&RULES, &png(8, 6), (4032, 3024)),
            Err(Misfit::Size)
        );
        let mut gif = png(640, 480);
        gif.content_type = "image/gif";
        assert_eq!(preview_fits(&RULES, &gif, (4032, 3024)), Err(Misfit::Type));
        let mut no_size = png(640, 480);
        no_size.width = None;
        assert_eq!(
            preview_fits(&RULES, &no_size, (4032, 3024)),
            Err(Misfit::Size)
        );
    }

    /// A 3×2 PNG's header (enough for its size).
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x03\0\0\0\x02\x08\x02\0\0\0";

    #[test]
    fn types_hashes_and_measures() {
        let mut c = Check::new();
        c.feed(PNG).unwrap();
        c.feed(b"more").unwrap();
        let checked = c.finish();
        assert_eq!(checked.content_type, "image/png");
        assert_eq!((checked.width, checked.height), (Some(3), Some(2)));
        let whole = [PNG, b"more"].concat();
        assert_eq!(
            checked.sha256,
            digest::digest(&digest::SHA256, &whole).as_ref()
        );
    }

    #[test]
    fn programs_are_refused_on_the_first_chunk_only() {
        assert_eq!(Check::new().feed(b"MZ\x90\0"), Err(Refused));
        let mut c = Check::new();
        c.feed(b"hello").unwrap();
        c.feed(b"MZ later is fine").unwrap();
        assert_eq!(c.finish().content_type, "text/plain; charset=utf-8");
    }
}
