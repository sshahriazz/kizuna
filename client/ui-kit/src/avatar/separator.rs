//! The workspace rail's separator (docs/04 §9.5 "Workspace rail"), below the DM tile: one of
//! the rail's parts beside its tiles (`tile.rs`). The rail screen places it.

use gpui::{Div, Styled as _, div};

use crate::Theme;

/// The rail's separator: a `line-strong` line in `border-strong`, half a tile wide, with
/// `space-0-5` above and below; the rail centres it in its column. Decorative: it is not in the
/// accessibility tree (the tiles around it say what they are).
#[must_use]
pub fn rail_separator(theme: &Theme) -> Div {
    div()
        .flex_none()
        .w(theme.size.rail_tile / 2.)
        .h(theme.line.strong)
        .my(theme.space.s0_5)
        .bg(theme.colors.border_strong)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::{Density, Identity, Variant};

    #[test]
    fn the_separator_is_half_a_tile_of_strong_line() {
        for identity in Identity::ALL {
            for variant in Variant::ALL {
                let theme = Theme::new(identity, variant, Density::Comfortable, 1.0);
                let mut separator = rail_separator(&theme);
                let style = separator.style();
                let width = theme.size.rail_tile / 2.;
                assert_eq!(style.size.width, Some(width.into()));
                assert_eq!(style.size.height, Some(theme.line.strong.into()));
                assert_eq!(style.margin.top, Some(theme.space.s0_5.into()));
                assert_eq!(style.margin.bottom, Some(theme.space.s0_5.into()));
                let fill = style.background.as_ref().and_then(gpui::Fill::color);
                assert_eq!(
                    fill.and_then(|fill| fill.as_solid()),
                    Some(theme.colors.border_strong)
                );
            }
        }
    }
}
