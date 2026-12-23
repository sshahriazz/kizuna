//! What a picture is drawn from ([`MediaSource`]) and the size it is decoded at ([`Want`]).
//!
//! A source is a stable **key** (a media id, a content hash, a path) and where its bytes come
//! from. Two sources with the same key are the same picture: the key is what the cache files
//! it under, so the caller picks one that changes when the picture does. The kit never
//! fetches: the bytes are already in memory, in a file, or produced by the caller's own
//! loader, which runs on the background executor beside the decode (a read from the
//! encrypted cache, a download the host already started).

use std::fmt;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64};

use gpui::{Pixels, SharedString, Size, px, size};

/// What a caller's loader ([`MediaSource::fetch`]) hands back, on the background executor.
pub enum Fetched {
    /// Encoded bytes (PNG, JPEG, GIF's first frame, WebP, BMP, TIFF, ICO, PNM, …).
    Encoded(Vec<u8>),
    /// Pixels already decoded: `width` × `height`, 8-bit RGBA, straight (not premultiplied)
    /// alpha, row by row.
    Pixels {
        width: u32,
        height: u32,
        pixels: Vec<u8>,
    },
}

/// A caller's loader: runs on the background executor; `Err` says why it failed (logged).
/// Its flag is set once the picture has left view for a while: a loader that waits or
/// streams may stop early ([`MediaSource::fetch_stoppable`]).
pub type Fetch = dyn Fn(&AtomicBool) -> Result<Fetched, String> + Send + Sync;

/// Whether a picture's bytes can be read yet, and how to ask for them: the host's, given to a
/// source with [`MediaSource::once_ready`] (a download whose link isn't known yet). Shared by
/// every source of the same picture; cheap to ask (it is asked each time the picture is drawn).
pub trait Readiness: Send + Sync {
    /// The bytes can be read now (the host knows where they are). Once it says so it should
    /// keep saying so, so a picture shown doesn't go back to its stand-in.
    fn ready(&self) -> bool;
    /// Not ready: the host should make it so (ask for its link). Said each time the picture is
    /// drawn before then, so the host asks once, and for all such pictures together, however
    /// often it is said; it draws its windows again once one is ready.
    fn want(&self);
}

/// Where a source's bytes are.
#[derive(Clone)]
pub(crate) enum Origin {
    Bytes(Arc<[u8]>),
    File(Arc<Path>),
    Fetch(Arc<Fetch>),
}

/// A picture to draw: a stable key and where its bytes are. Cheap to clone (shared parts);
/// build it once, when the picture is known, and keep it with the data.
#[derive(Clone)]
pub struct MediaSource {
    key: SharedString,
    pub(crate) origin: Origin,
    pub(crate) pool: Pool,
    /// Every frame of an animated GIF or WebP is decoded (else its first).
    pub(crate) animate: bool,
    /// Failed, it loads again once this count has moved on ([`MediaSource::retry_when`]).
    pub(crate) revived: Option<Arc<AtomicU64>>,
    /// Read only once this says it can be ([`MediaSource::once_ready`]).
    gate: Option<Arc<dyn Readiness>>,
}

/// Which share of the cache's budget a picture counts against ([`super::Limits`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) enum Pool {
    /// Attachments, avatars, link cards: everything but the emoji.
    #[default]
    Pictures,
    /// The kit's emoji art (`emoji::cache`), within its own share.
    Emoji,
}

impl MediaSource {
    /// Encoded bytes already in memory (a finished download, a pasted image), filed under
    /// `key`.
    #[must_use]
    pub fn bytes(key: impl Into<SharedString>, bytes: impl Into<Arc<[u8]>>) -> Self {
        Self {
            key: key.into(),
            origin: Origin::Bytes(bytes.into()),
            pool: Pool::Pictures,
            animate: false,
            revived: None,
            gate: None,
        }
    }

    /// A file on disk, read on the background executor; filed under its path.
    #[must_use]
    pub fn file(path: impl Into<Arc<Path>>) -> Self {
        let path = path.into();
        Self {
            key: format!("file:{}", path.to_string_lossy()).into(),
            origin: Origin::File(path),
            pool: Pool::Pictures,
            animate: false,
            revived: None,
            gate: None,
        }
    }

    /// Bytes or pixels the caller's `fetch` produces on the background executor (a read from
    /// an encrypted cache, a picture drawn by code), filed under `key`. It runs once per size
    /// the picture is drawn at, and again only after [`super::retry`].
    #[must_use]
    pub fn fetch(
        key: impl Into<SharedString>,
        fetch: impl Fn() -> Result<Fetched, String> + Send + Sync + 'static,
    ) -> Self {
        Self::fetch_stoppable(key, move |_| fetch())
    }

    /// As [`MediaSource::fetch`], for a loader that waits or streams: its flag is set once the
    /// picture is drawn nowhere (its row scrolled away or closed) while it loads, and the
    /// loader may stop then (its result is thrown away).
    #[must_use]
    pub fn fetch_stoppable(
        key: impl Into<SharedString>,
        fetch: impl Fn(&AtomicBool) -> Result<Fetched, String> + Send + Sync + 'static,
    ) -> Self {
        Self {
            key: key.into(),
            origin: Origin::Fetch(Arc::new(fetch)),
            pool: Pool::Pictures,
            animate: false,
            revived: None,
            gate: None,
        }
    }

    /// The same source, playing if it is an animated GIF or WebP: every frame is decoded
    /// (within a budget; past it, the first frame only), and the picture plays while it shows,
    /// stopping under reduce motion and in a window not in front (GPUI's `img`). Its frames
    /// count against the cache's budget.
    #[must_use]
    pub const fn animated(mut self) -> Self {
        self.animate = true;
        self
    }

    /// The same source, loading again after it failed once `revived` has moved on: the host's
    /// count of "what failed may work now" (a download link arrived, the connection came back),
    /// moved before it draws its windows again. Without it a failure stands until [`super::retry`].
    #[must_use]
    pub fn retry_when(mut self, revived: Arc<AtomicU64>) -> Self {
        self.revived = Some(revived);
        self
    }

    /// The same source, read only once `gate` says it can be: until then it isn't loaded (no
    /// load is filed, no block shows; an avatar shows the initials) and the gate is told it is
    /// wanted, each time it is drawn. The host draws its windows again once it is ready.
    #[must_use]
    pub fn once_ready(mut self, gate: Arc<dyn Readiness>) -> Self {
        self.gate = Some(gate);
        self
    }

    /// Whether it can be read now: always, unless its gate ([`MediaSource::once_ready`]) says
    /// not yet, and is then told it is wanted.
    #[must_use]
    pub fn ready(&self) -> bool {
        match &self.gate {
            Some(gate) if !gate.ready() => {
                gate.want();
                false
            }
            _ => true,
        }
    }

    /// It may have to wait before it can be read ([`MediaSource::once_ready`]): its stand-in was
    /// likely on screen when it became ready.
    #[must_use]
    pub(crate) const fn gated(&self) -> bool {
        self.gate.is_some()
    }

    /// The same source counted in the emoji's share of the budget (the kit's emoji art).
    #[must_use]
    pub(crate) fn emoji(self) -> Self {
        Self {
            pool: Pool::Emoji,
            ..self
        }
    }

    /// The key the cache files it under.
    #[must_use]
    pub const fn key(&self) -> &SharedString {
        &self.key
    }
}

impl fmt::Debug for MediaSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let origin = match &self.origin {
            Origin::Bytes(bytes) => format!("{} bytes", bytes.len()),
            Origin::File(path) => path.to_string_lossy().into_owned(),
            Origin::Fetch(_) => "the caller's loader".to_owned(),
        };
        f.debug_struct("MediaSource")
            .field("key", &self.key)
            .field("origin", &origin)
            .finish()
    }
}

/// How a picture fills its box.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Fit {
    /// Fills the box, its middle cropped to the box's shape: avatars, tiles in a grid, an
    /// attachment whose box already has its shape.
    #[default]
    Cover,
    /// Whole, as large as fits, its shape kept (letterboxed where the box's shape differs).
    Contain,
}

/// The biggest side a picture is decoded at, in device pixels: a box asking for more is drawn
/// from a picture this size (GPUI scales it up), so a mistaken size can't take the memory.
pub(crate) const MAX_SIDE: u32 = 4096;

/// A size a picture is decoded at: its box in device pixels, and how it fills it. Part of the
/// cache key: the same source drawn at two sizes is two pictures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Want {
    pub width: u32,
    pub height: u32,
    pub fit: Fit,
    /// Every frame, for a picture that may play ([`MediaSource::animated`]).
    pub animate: bool,
}

impl Want {
    #[cfg(test)]
    pub(crate) const fn new(width: u32, height: u32, fit: Fit) -> Self {
        Self {
            width,
            height,
            fit,
            animate: false,
        }
    }
}

/// The size a box `size` (logical pixels) is decoded at on a display `scale` device pixels to
/// the pixel: rounded up, at least 1 and at most [`MAX_SIDE`] each way.
pub(crate) fn want(size: Size<Pixels>, scale: f32, fit: Fit) -> Want {
    let device = |length: Pixels| {
        let v = (f32::from(length) * scale).ceil();
        if v.is_finite() && v >= 1.0 {
            // In range: at least 1, and capped below u32's limit before the cast.
            v.min(MAX_SIDE as f32) as u32
        } else {
            1
        }
    };
    Want {
        width: device(size.width),
        height: device(size.height),
        fit,
        animate: false,
    }
}

/// The box a picture `source` pixels across takes within `max` (an attachment within
/// `size-attachment-max`): its own shape, a logical pixel per picture pixel, scaled down to fit
/// and never up.
#[must_use]
pub fn fit_within(source: (u32, u32), max: Size<Pixels>) -> Size<Pixels> {
    let (w, h) = (source.0.max(1) as f32, source.1.max(1) as f32);
    let k = (f32::from(max.width) / w)
        .min(f32::from(max.height) / h)
        .min(1.0);
    size(px(w * k), px(h * k))
}
