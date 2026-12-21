//! A role's colour dot (docs/04 §9.7 *Tag*, the role dot): a `size-dot` disc in the colour
//! the role was given (`0xRRGGBB`, as the server stores it), or in `border-strong` when it has
//! none. It sits before the role's name on member chips ([`crate::badge::Tag::role`]),
//! hierarchy rows and the permission matrix's headers. A chosen colour is drawn as saved, so
//! when it falls under 3:1 against the surface it sits on (a dark one on a dark theme, a pale
//! one on a light theme), and always in the high-contrast themes, the dot gets a
//! `line-edge` ring in `border-strong` so it still shows. The name always follows, so the
//! colour is never the only signal; it is decorative and takes no pointer.

use gpui::prelude::FluentBuilder as _;
use gpui::{Div, Hsla, Styled as _, div};

use crate::Theme;
use crate::contrast::{Kind, drawn_ratio};
use crate::theme::stored;
use crate::tokens::Variant;

/// The colour a role's dot is drawn in: its own, else `border-strong`.
#[must_use]
pub fn role_colour(colour: Option<u32>, theme: &Theme) -> Hsla {
    colour.map_or(theme.colors.border_strong, stored)
}

/// Whether the dot needs its ring on `surface`: a chosen colour under the UI minimum against
/// it (3:1), or any chosen colour in a high-contrast theme.
#[must_use]
pub fn role_dot_edged(colour: Option<u32>, surface: Hsla, theme: &Theme) -> bool {
    colour.is_some_and(|c| {
        theme.variant().is_high_contrast()
            || drawn_ratio(stored(c), surface) < Kind::Ui.minimum(Variant::Light)
    })
}

/// A role's colour dot on `surface` (the fill under it): `size-dot`, fully round, not
/// shrinking in a row, with its ring when the colour wouldn't show.
#[must_use]
pub fn role_dot(colour: Option<u32>, surface: Hsla, theme: &Theme) -> Div {
    div()
        .flex_none()
        .size(theme.size.dot)
        .rounded_full()
        .bg(role_colour(colour, theme))
        .when(role_dot_edged(colour, surface, theme), |d| {
            d.border(theme.line.edge)
                .border_color(theme.colors.border_strong)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::{Density, Identity, Variant};

    #[test]
    fn a_role_without_a_colour_takes_border_strong() {
        let theme = Theme::new(Identity::Matsuri, Variant::Light, Density::Comfortable, 1.0);
        assert_eq!(role_colour(None, &theme), theme.colors.border_strong);
        let red: Hsla = gpui::rgb(0x00ff_0000).into();
        assert_eq!(role_colour(Some(0x00ff_0000), &theme), red);
        assert_eq!(
            role_colour(Some(0xff00_0000 | 0x00ff_0000), &theme),
            red,
            "only the low 24 bits are a colour"
        );
    }

    #[test]
    fn a_colour_that_would_not_show_gets_its_ring() {
        let theme = |variant| Theme::new(Identity::Matsuri, variant, Density::Comfortable, 1.0);
        let (light, dark, high) = (
            theme(Variant::Light),
            theme(Variant::Dark),
            theme(Variant::HighContrastLight),
        );
        let (pale, deep, blue) = (0x00f4_f4f0, 0x0011_1114, 0x0025_63eb);
        // A pale colour vanishes on a light surface, a deep one on a dark surface.
        assert!(role_dot_edged(Some(pale), light.colors.bg_raised, &light));
        assert!(role_dot_edged(Some(deep), dark.colors.bg_raised, &dark));
        // A clear one doesn't need it; nor does a role with no colour (drawn in border-strong).
        assert!(!role_dot_edged(Some(blue), light.colors.bg_raised, &light));
        assert!(!role_dot_edged(None, light.colors.bg_raised, &light));
        // In high contrast every chosen colour has it.
        assert!(role_dot_edged(Some(blue), high.colors.bg_raised, &high));
    }
}
