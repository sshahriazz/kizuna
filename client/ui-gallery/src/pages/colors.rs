//! The Theme page's colours: every colour role, and the tone triplets.

use gpui::{Div, Hsla, ParentElement as _, Styled as _, div};
use kizuna_ui_kit::theme::Tone;
use kizuna_ui_kit::tokens::ColorSet;
use kizuna_ui_kit::{Theme, TypographyExt as _};

use crate::chrome::{labelled, section, wrap};

/// Every colour role (docs/04 §2), a swatch each, in the tokens' order.
pub fn roles(theme: &Theme) -> Div {
    let swatches = ColorSet::<()>::NAMES
        .iter()
        .zip(theme.colors.fields())
        .map(|(name, color)| {
            let swatch = div()
                .h(theme.size.control)
                .w_full()
                .rounded(theme.radius.sm)
                .border(theme.line.swatch)
                .border_color(theme.colors.border_edge)
                .bg(*color);
            labelled(swatch, *name, hex(*color), theme)
        });
    section("Colour roles", theme).child(wrap(theme).children(swatches))
}

/// A colour as the tokens write it: `#RRGGBB`, or `#RRGGBBAA` when it isn't opaque.
fn hex(color: Hsla) -> String {
    let rgba = u32::from(color.to_rgb());
    if rgba & 0xff == 0xff {
        format!("#{:06X}", rgba >> 8)
    } else {
        format!("#{rgba:08X}")
    }
}

/// The status and accent triplets (docs/04 §2.2): a fill with its edge and text, and the solid.
pub fn tones(theme: &Theme) -> Div {
    let tones = Tone::ALL.iter().map(|tone| {
        let colors = theme.tone(*tone);
        div()
            .flex()
            .items_center()
            .gap(theme.space.s2)
            .px(theme.space.s3)
            .h(theme.size.control)
            .rounded(theme.radius.md)
            .border(theme.line.tone)
            .border_color(colors.border)
            .bg(colors.bg)
            .child(
                div()
                    .size(theme.size.dot)
                    .rounded(theme.radius.full)
                    .bg(colors.solid),
            )
            .child(
                div()
                    .type_style(&theme.text.label)
                    .text_color(colors.text)
                    .child(format!("{tone:?}")),
            )
    });
    section("Tones", theme).child(wrap(theme).children(tones))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_read_as_the_tokens_write_them() {
        let opaque = gpui::Rgba {
            r: 1.,
            g: 0.,
            b: 0.,
            a: 1.,
        };
        assert_eq!(hex(opaque.into()), "#FF0000");
        let clear = gpui::Rgba { a: 0., ..opaque };
        assert_eq!(hex(clear.into()), "#FF000000");
    }
}
