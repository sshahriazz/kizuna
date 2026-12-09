//! The Theme page's shape: spacing, radii, corners and elevations.

use gpui::{Div, ParentElement as _, Styled as _, div};
use kizuna_ui_kit::theme::Elevation;
use kizuna_ui_kit::tokens::{CornerSet, RadiusSet};
use kizuna_ui_kit::{Theme, TypographyExt as _};

use crate::chrome::{caption, labelled, length, section, wrap};

/// The space tokens (docs/04 §4, Grid and space): the fixed scale, then the density's.
const SPACE: [&str; 31] = [
    "space-0",
    "space-0-5",
    "space-1",
    "space-1-5",
    "space-2",
    "space-2-5",
    "space-3",
    "space-3-5",
    "space-4",
    "space-4-5",
    "space-5",
    "space-6",
    "space-8",
    "space-10",
    "space-12",
    "space-16",
    "space-rail-gap",
    "space-sidebar-inset",
    "space-row-x",
    "space-row-icon",
    "space-row-gap",
    "space-section",
    "space-message-plate",
    "space-message-x",
    "space-message-y",
    "space-message-group",
    "space-avatar-gap",
    "space-day",
    "space-composer-edge",
    "space-typing-dot",
    "space-button-x",
];

/// Each space token as a bar its length, at the density above.
pub fn spacing(theme: &Theme) -> Div {
    let rows = SPACE.iter().filter_map(|name| {
        let space = theme.space.length(name)?;
        Some(
            div()
                .flex()
                .items_center()
                .gap(theme.space.s4)
                .child(
                    div()
                        .flex_none()
                        .w(theme.size.label_column)
                        .type_style(&theme.text.label)
                        .child(*name),
                )
                .child(
                    div()
                        .flex_none()
                        .w(space)
                        .h(theme.size.dot)
                        .bg(theme.colors.accent_solid),
                )
                .child(caption(length(space), theme)),
        )
    });
    section("Spacing", theme).child(div().flex().flex_col().gap(theme.space.s1).children(rows))
}

/// A tile to show a radius, corner or elevation on.
fn tile(theme: &Theme) -> Div {
    div()
        .size(theme.size.rail_tile)
        .bg(theme.colors.bg_raised)
        .border(theme.line.edge)
        .border_color(theme.colors.border_edge)
}

/// Every radius token on a tile.
pub fn radii(theme: &Theme) -> Div {
    let tiles = RadiusSet::<()>::NAMES
        .iter()
        .zip(theme.radius.fields())
        .map(|(name, radius)| {
            labelled(tile(theme).rounded(*radius), *name, length(*radius), theme)
        });
    section("Radii", theme).child(wrap(theme).children(tiles))
}

/// Every corner token on a tile the rail's size: `min(fraction × size, max)`.
pub fn corners(theme: &Theme) -> Div {
    let size = theme.size.rail_tile;
    let tiles = CornerSet::<()>::NAMES
        .iter()
        .zip(theme.corner.fields())
        .map(|(name, corner)| {
            let radius = corner.radius(size);
            let value = format!("{} on {}", length(radius), length(size));
            labelled(tile(theme).rounded(radius), *name, value, theme)
        });
    section("Corners", theme).child(wrap(theme).children(tiles))
}

/// The five levels of depth (docs/04 §4.1): each level's shadow and edge.
pub fn elevations(theme: &Theme) -> Div {
    let levels = Elevation::ALL.iter().map(|elevation| {
        let edge = theme.edge(*elevation);
        let mut plate = div()
            .h(theme.size.rail_tile)
            .w_full()
            .rounded(theme.radius.md)
            .bg(theme.colors.bg_raised)
            .shadow(theme.elevation(*elevation).to_vec());
        if let Some(edge) = edge {
            plate = plate.border(theme.line.edge).border_color(edge);
        }
        let value = if edge.is_some() {
            "with its edge"
        } else {
            "no edge"
        };
        labelled(
            plate,
            format!("Level {} · {elevation:?}", elevation.level()),
            value,
            theme,
        )
    });
    section("Elevation", theme).child(
        div()
            .flex()
            .flex_wrap()
            .gap(theme.space.s8)
            .p(theme.space.s4)
            .rounded(theme.radius.lg)
            .bg(theme.colors.bg_sunken)
            .children(levels),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use kizuna_ui_kit::tokens::{Density, Identity, Variant};

    #[test]
    fn every_space_name_is_a_token() {
        let theme = Theme::new(Identity::Matsuri, Variant::Light, Density::Compact, 1.0);
        for name in SPACE {
            assert!(
                theme.space.length(name).is_some(),
                "{name} is a space token"
            );
        }
    }
}
