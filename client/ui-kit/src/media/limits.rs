//! How much the picture cache keeps and how much work it runs at once ([`Limits`]).

use std::time::Duration;

/// How much the cache keeps and how much work it runs at once. The emoji art has its own share
/// of the pixels and the pictures; the queue (`waiting`) and the decodes are one, shared by both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Decoded pixels kept, in bytes (4 per device pixel), beyond what was drawn within
    /// `hold`.
    pub bytes: usize,
    /// Pictures kept (decoded, failed or loading), beyond what was drawn within `hold`.
    pub pictures: usize,
    /// Loads waiting for a decode, emoji and other pictures together, beyond what the last
    /// frame asked for; past this, the least recently drawn waiting ones are dropped (their
    /// views are told, and ask again if they still show them).
    pub waiting: usize,
    /// Decodes running at once on the background executor, emoji and other pictures together
    /// (each holds a full-size picture while it scales it down). At least 1.
    pub decodes: usize,
    /// Of `bytes`, the emoji art's own share: emoji are evicted within it and every other
    /// picture within the rest, so browsing the emoji picker never evicts a chat's pictures
    /// (nor a busy chat the picker's stills). At most half of `bytes`, so the other pictures
    /// always keep at least as much.
    pub emoji_bytes: usize,
    /// Of `pictures`, the emoji art's own share, likewise. At most half of `pictures`.
    pub emoji_pictures: usize,
    /// How long after the frame it was drawn in a picture is held: never evicted, however
    /// many frames have swept since. What animates is drawn at its own rate, whatever the
    /// display's or however many windows draw (a frame of a 120 Hz display, or of another
    /// window, sweeps between two of the emoji clock's). `None`, the default: two of the emoji
    /// clock's periods (the theme's `emoji-fps`; 67 ms at 30 fps), and nothing while the clock
    /// is stopped (nothing plays). A test whose frames take no time says `Some(ZERO)`.
    pub hold: Option<Duration>,
}

impl Default for Limits {
    /// 80 MiB of pixels, 1,024 pictures, 64 waiting loads, 3 decodes at once, held two of the
    /// emoji clock's periods. Of these, the emoji get 32 MiB
    /// and 384 pictures (docs/04 §8.8.6): 8 sheets playing at the jumbo size are about 22 MB
    /// (2.7 MB each, R1), and a share smaller than what plays evicts sheets still on screen, to
    /// rasterise them again at their next tick; the rest holds the picker's grid in view
    /// (about 90 stills, 16 KiB each at 2×), the reaction stills of the messages in view and
    /// recent sheets, so replaying one needs no new raster. Every other picture gets the other
    /// 48 MiB (about 24 attachments at their largest on a 2× display, or 3,000 avatars).
    fn default() -> Self {
        Self {
            bytes: 80 << 20,
            pictures: 1024,
            waiting: 64,
            decodes: 3,
            emoji_bytes: 32 << 20,
            emoji_pictures: 384,
            hold: None,
        }
    }
}

impl Limits {
    /// These limits as the cache keeps to them: at least one decode, the emoji's share at most
    /// half of each budget.
    #[must_use]
    pub(crate) fn clamped(self) -> Self {
        Self {
            decodes: self.decodes.max(1),
            emoji_bytes: self.emoji_bytes.min(self.bytes / 2),
            emoji_pictures: self.emoji_pictures.min(self.pictures / 2),
            ..self
        }
    }

    /// The hold ([`Self::hold`]) while the emoji clock runs at `fps`.
    #[must_use]
    pub(crate) fn hold_at(self, fps: f32) -> Duration {
        self.hold.unwrap_or_else(|| {
            if fps > 0.0 {
                Duration::try_from_secs_f32(fps.recip())
                    .map_or(Duration::ZERO, |p| p.saturating_mul(2))
            } else {
                Duration::ZERO
            }
        })
    }
}
