//! Drawing an emoji in its fixed box (docs/04 §8.8.2, §8.8.3): a still is one cell of art
//! painted with `paint_image`; a playing emoji paints the clock's cell of its sprite sheet. An
//! emoji with no art (none bundled, or one the build doesn't know) is drawn as text in the same
//! box, so nothing around it moves.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Bounds, Corners, Div, IntoElement, ParentElement as _, Pixels, SharedString,
    Styled as _, Window, canvas, div, size,
};

use super::assets::{self, Art, Have, Key};
use super::catalog::{Ref, catalog};
use super::clock;
use super::play::{Frame, Playback};
use super::sheet::device_side;
use super::source::Look;
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// The emoji sizes of docs/04 §8.8.2, as size tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EmojiSize {
    /// In a reaction chip (`size-emoji-reaction`).
    Reaction,
    /// A jumbo message (`size-emoji-jumbo`).
    Jumbo,
    /// A menu row: the composer's emoji menu, the skin-tone choices (`size-emoji-menu`).
    Menu,
    /// A cell of the picker's grid (`size-emoji-picker`, in a `size-emoji-cell` cell).
    Picker,
    /// The picker's preview (`size-emoji-preview`).
    Preview,
}

impl EmojiSize {
    /// Its side, from the theme.
    #[must_use]
    pub fn side(self, theme: &Theme) -> Pixels {
        let s = &theme.size;
        match self {
            Self::Reaction => s.emoji_reaction,
            Self::Jumbo => s.emoji_jumbo,
            Self::Menu => s.emoji_menu,
            Self::Picker => s.emoji_picker,
            Self::Preview => s.emoji_preview,
        }
    }
}

/// A fixed box of `side`, its content centred.
pub(crate) fn emoji_box(side: Pixels) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(side)
}

/// `text` as text in a `side` box: an emoji with no art.
pub(crate) fn as_text(text: SharedString, side: Pixels, theme: &Theme) -> AnyElement {
    emoji_box(side)
        .type_style(&theme.text.body.sized(side))
        .child(text)
        .into_any_element()
}

/// The still of the emoji written `text` (its font glyph) at `size`: the picker's grid, menus,
/// the skin-tone choices. Never animates. An emoji with no art is its text.
pub fn emoji_still(
    text: impl Into<SharedString>,
    size: EmojiSize,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    still_at(text.into(), size, None, window, cx)
}

/// [`emoji_still`] rasterised at `density` device pixels to the logical pixel, or the window's
/// (the Gallery shows each size at 1x and 2x on any display).
pub(crate) fn still_at(
    text: SharedString,
    size: EmojiSize,
    density: Option<f32>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = std::sync::Arc::clone(cx.theme());
    let side = size.side(&theme);
    let found = catalog().find(&text);
    let device = device_side(side, density.unwrap_or_else(|| window.scale_factor()));
    let Some(emoji) = found.filter(|e| {
        let key = Key {
            emoji: *e,
            look: Look::Glyph,
            side: device,
        };
        !assets::missing(key, cx)
    }) else {
        return as_text(text, side, &theme);
    };
    emoji_box(side)
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, cx| {
                    let scale = density.unwrap_or_else(|| window.scale_factor());
                    let side = device_side(bounds.size.width, scale);
                    paint_still(emoji, Look::Glyph, side, bounds, window, cx);
                },
            )
            .size(side),
        )
        .into_any_element()
}

/// Paints cell 0 of `look` of `emoji`, rasterised `side` device pixels square, over `bounds`,
/// if it has landed; returns what it painted.
pub(crate) fn paint_still(
    emoji: Ref,
    look: Look,
    side: u16,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> Option<Art> {
    let key = Key { emoji, look, side };
    let Have::Ready(art) = assets::get(key, window, cx) else {
        return None;
    };
    let placed = art.layout.image_bounds(0, bounds);
    let image = Arc::clone(&art.image);
    if let Err(e) = window.paint_image(bounds, placed, Corners::default(), image, 0, false) {
        log::debug!("emoji: a still didn't paint: {e}");
    }
    Some(art)
}

/// Notes on `playback` the centre pixel of what was painted for it: cell `cell` of `art`, or
/// nothing (tests read it with [`Playback::painted`]).
#[cfg(feature = "test-support")]
fn probe(playback: &Playback, painted: Option<(&Art, u32)>) {
    playback.note_painted(painted.and_then(|(art, cell)| art.centre(cell)));
}

#[cfg(not(feature = "test-support"))]
const fn probe(_: &Playback, _: Option<(&Art, u32)>) {}

/// Paints an emoji that can play: the clock's cell of its sheet while it plays, else its rest
/// frame. `box_bounds` is its fixed box; `scale` the pop's drawn size (1 at rest), about its
/// centre. Registers with the clock only when the box meets the content mask.
pub(crate) fn paint_playing(
    emoji: Ref,
    playback: &Playback,
    scale: f32,
    box_bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let side = device_side(box_bounds.size.width, window.scale_factor());
    let visible = box_bounds.intersects(&window.content_mask().bounds);
    let now = cx.background_executor().now();
    let ask_max = cx.theme().motion.emoji.ask_max;
    let wanted = playback.is_playing() || playback.wants(now, ask_max).is_some();
    let mut sheet = None;
    if wanted && visible && clock::open(window, cx) {
        let key = Key {
            emoji,
            look: Look::Sheet,
            side,
        };
        if let Have::Ready(art) = assets::get(key, window, cx) {
            sheet = Some(art);
        }
    }
    let cells = sheet.as_ref().map(|a| a.layout.cells);
    let frame = clock::step(playback, cells, visible, window, cx);
    let grown = size(
        box_bounds.size.width * scale,
        box_bounds.size.height * scale,
    );
    let drawn = Bounds::centered_at(box_bounds.center(), grown);
    match (frame, sheet) {
        (Frame::Cell(cell), Some(art)) => {
            let placed = art.layout.image_bounds(cell, drawn);
            let image = Arc::clone(&art.image);
            if let Err(e) = window.paint_image(drawn, placed, Corners::default(), image, 0, false) {
                log::debug!("emoji: a frame didn't paint: {e}");
            }
            probe(playback, Some((&art, cell)));
        }
        _ => {
            let art = paint_still(emoji, Look::Rest, side, drawn, window, cx);
            probe(playback, art.as_ref().map(|a| (a, 0)));
        }
    }
}
