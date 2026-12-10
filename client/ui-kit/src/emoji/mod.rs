//! Emoji (docs/04 §8.8; R1, `docs/design/spikes/r1-animated-emoji.md`): the catalog the build
//! knows, the art that draws it (Noto's stills and Lottie animations, rasterised on the CPU),
//! the clock that plays it, the reaction chip's motion, and the picker.
//!
//! **Drawing** (§8.8.6, R1's verdict). Every emoji is a picture the kit rasterises itself and
//! hands GPUI as one `RenderImage`: a still is the pinned `Noto-COLRv1.ttf`'s glyph, drawn by
//! id; an animation is one cycle of its Lottie file at `emoji-fps`, in a sprite sheet (one
//! image, cells with a 1 px gutter) so the GPU atlas holds one texture an emoji and a frame is
//! a crop of it. Rasters are made off the main thread and kept in the app's one picture cache
//! (K22's [`crate::media`], within its byte budget, through [`assets`]); at most 2 new sheets
//! and 24 new stills are uploaded a frame a window.
//! Without the bundled art (the `noto` feature off, or the art not fetched) every emoji is its
//! text, as an emoji the build doesn't know always is.
//!
//! **Playing** (§8.8.3). One clock a window at `emoji-fps` ([`clock`]) notifies only the leaf
//! views that painted a playing emoji last tick ([`AnimatedEmoji`]), so a row that plays
//! doesn't redraw its siblings; at most `emoji-max-playing` play at once (your own and what
//! you point at displace the oldest someone-else's); nothing starts under reduce motion, with
//! the Animate emoji switch off ([`set_animate`]), at `emoji-fps` 0 (tests), or in a window
//! that is hidden or not focused; an emoji outside its view's content mask never registers.
//!
//! **Where it shows:** the reaction chip ([`ReactionMotion`], `chip/reaction_face.rs`), jumbo
//! messages and the preview footer ([`animated_emoji`]), the picker's grid, menus and the
//! skin tones ([`emoji_still`]: never animate), the picker ([`EmojiPicker`]).

pub mod assets;
mod burst;
mod cache;
pub mod catalog;
pub mod clock;
mod draw;
pub mod picker;
mod places;
mod play;
pub mod prefs;
#[cfg(feature = "noto")]
mod raster;
mod reaction;
pub mod search;
pub mod sheet;
mod source;
mod specimens;
mod view;

pub use assets::{has_stills, set_art};
pub use burst::{Burst, burst_view};
pub use catalog::{Emoji, Group, Ref, SkinTone, catalog};
pub use clock::set_animate;
pub use draw::{EmojiSize, emoji_still};
pub use picker::{EmojiPicker, Opener, PickerEvent};
pub use play::{Cause, PlayMode, Playback};
pub use prefs::EmojiPrefs;
pub use reaction::{ReactionFrame, ReactionMotion};
pub use source::{Drawn, EmojiArt, Look, TestArt, file_key};
pub use view::{AnimatedEmoji, EmojiProps, animated_emoji};

/// Builds the emoji table and the search index on the background executor (parsing 3,700
/// lines and indexing their names and keywords), so the first picker or jumbo message doesn't
/// do it on the UI thread. One that comes first waits for this, never builds twice.
pub(crate) fn init(cx: &mut gpui::App) {
    cx.background_executor()
        .spawn(async {
            let _ = search::index();
        })
        .detach();
}
