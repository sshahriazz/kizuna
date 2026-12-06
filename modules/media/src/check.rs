//! The checks a file's plaintext passes as it streams in: its real type
//! from its first bytes (programs refused; [`crate::sniff`]), its SHA-256,
//! and an image's size when its first chunk tells it.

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

#[cfg(test)]
mod tests {
    use super::*;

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
