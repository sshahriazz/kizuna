//! The stills on the Animated emoji page (docs/04 §8.8.7 item 6): every size rasterised at 1x
//! and at 2x, whatever the display, and a sample beside Noto's own pictures (the bitmaps of
//! `NotoColorEmoji.ttf` that `raster/stills_check.rs` compares every still with).

use std::sync::Arc;

use gpui::{AnyElement, App, IntoElement, ParentElement as _, Styled as _, Window, div};

use super::draw::{EmojiSize, still_at};
use crate::ActiveTheme as _;
use crate::text::secondary;

/// The sizes, smallest first.
const SIZES: [EmojiSize; 5] = [
    EmojiSize::Reaction,
    EmojiSize::Menu,
    EmojiSize::Picker,
    EmojiSize::Preview,
    EmojiSize::Jumbo,
];

/// Each size of 😀 and 🇯🇵, rasterised at 1x and at 2x.
pub(super) fn densities(window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = Arc::clone(cx.theme());
    let mut rows = div().flex().flex_col().gap(theme.space.s2);
    for (density, name) in [(1.0, "1x"), (2.0, "2x")] {
        let mut row = div()
            .flex()
            .items_end()
            .gap(theme.space.s3)
            .child(secondary(name));
        for emoji in ["\u{1f600}", "\u{1f1ef}\u{1f1f5}"] {
            for size in SIZES {
                row = row.child(still_at(emoji.into(), size, Some(density), window, cx));
            }
        }
        rows = rows.child(row);
    }
    rows.into_any_element()
}

/// Noto's bitmaps of a sample, each 136 by 128 (the glyph's advance by its height): `(text,
/// name, png)`. The face in clouds is one whose bitmap is wrong (its fog came out dark).
#[cfg(feature = "noto")]
const NOTO: [(&str, &str, &[u8]); 4] = [
    (
        "\u{1f600}",
        "grinning face",
        include_bytes!("../../assets/emoji/png-sample/1f600.png"),
    ),
    (
        "\u{1f3f3}\u{fe0f}\u{200d}\u{1f308}",
        "rainbow flag",
        include_bytes!("../../assets/emoji/png-sample/1f3f3_200d_1f308.png"),
    ),
    (
        "\u{1f469}\u{200d}\u{2764}\u{fe0f}\u{200d}\u{1f468}",
        "couple with heart: woman, man",
        include_bytes!("../../assets/emoji/png-sample/1f469_200d_2764_200d_1f468.png"),
    ),
    (
        "\u{1f636}\u{200d}\u{1f32b}\u{fe0f}",
        "face in clouds",
        include_bytes!("../../assets/emoji/png-sample/1f636_200d_1f32b.png"),
    ),
];

/// Each of [`NOTO`] as the kit's jumbo still beside Noto's bitmap at the same size.
#[cfg(feature = "noto")]
pub(super) fn beside_noto(window: &mut Window, cx: &mut App) -> AnyElement {
    use crate::media::{MediaSource, picture};

    let theme = Arc::clone(cx.theme());
    let side = EmojiSize::Jumbo.side(&theme);
    // The bitmap's height in our square: 128 of the advance's 136.
    let height = side * (128.0 / 136.0);
    let mut row = div().flex().items_center().gap(theme.space.s4);
    for (i, (text, name, png)) in NOTO.into_iter().enumerate() {
        let source = MediaSource::bytes(format!("noto-png:{name}"), png);
        let alt: gpui::SharedString = format!("Noto's picture of {name}").into();
        let theirs = picture(("noto-png", i), &source, gpui::size(side, height))
            .corners(gpui::Corners::default())
            .label(alt);
        row = row.child(
            div()
                .flex()
                .gap(theme.space.s1)
                .child(still_at(text.into(), EmojiSize::Jumbo, None, window, cx))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .size(side)
                        .child(theirs),
                ),
        );
    }
    row.into_any_element()
}

/// Without the art there are no stills to compare.
#[cfg(not(feature = "noto"))]
pub(super) fn beside_noto(_: &mut Window, _: &mut App) -> AnyElement {
    div().into_any_element()
}
