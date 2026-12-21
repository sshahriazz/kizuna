//! A role's colour dot (docs/04 §9.7 *Role colour*): a `size-dot` disc in the colour the role
//! was given (`0xRRGGBB`, as the server stores it), or in `border-strong` when it has none. It
//! sits before the role's name on member chips ([`crate::badge::Tag::role`]), hierarchy rows
//! and the permission matrix's headers. The name always follows, so the colour is never the
//! only signal; it is decorative and takes no pointer.

use gpui::{Div, Hsla, Styled as _, div};

use crate::Theme;
use crate::theme::stored;

/// The colour a role's dot is drawn in: its own, else `border-strong`.
#[must_use]
pub fn role_colour(colour: Option<u32>, theme: &Theme) -> Hsla {
    colour.map_or(theme.colors.border_strong, stored)
}

/// A role's colour dot: `size-dot`, fully round, not shrinking in a row.
#[must_use]
pub fn role_dot(colour: Option<u32>, theme: &Theme) -> Div {
    div()
        .flex_none()
        .size(theme.size.dot)
        .rounded_full()
        .bg(role_colour(colour, theme))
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
}
