//! The icon tile and the monogram (docs/04 §9.7 "Icon tile and monogram"): an icon centred on
//! a tone's rounded square (a file's kind, an inbox row's source), or letters on a colour (an
//! integration or an agent with no picture).

use gpui::{
    App, Div, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use crate::avatar::{AvatarSize, Person};
use crate::icon::{Icon, IconSize, glyph};
use crate::motion::icon::Pose;
use crate::theme::Tone;
use crate::{ActiveTheme as _, Theme, TypographyExt as _};

/// How big a tile is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum TileSize {
    /// `size-control-sm`: an attachment's preview in the composer.
    Small,
    /// `size-control`.
    #[default]
    Default,
    /// An avatar's size, where the tile stands in for one (a tall row's 32, a profile's 64).
    Avatar(AvatarSize),
}

impl TileSize {
    /// Its side in `theme`.
    #[must_use]
    pub const fn of(self, theme: &Theme) -> Pixels {
        match self {
            Self::Small => theme.size.control_sm,
            Self::Default => theme.size.control,
            Self::Avatar(size) => size.of(theme),
        }
    }
}

/// A tile's corner and icon size at `side`: from 40 px, `radius-md` and `size-icon-lg` (§4).
/// A tile takes a control or an avatar size, and the largest of those under 40 px is
/// `size-avatar-38`, so the tile turns large past it.
fn shape(side: Pixels, theme: &Theme) -> (Pixels, IconSize) {
    if side > theme.size.avatar_38 {
        (theme.radius.md, IconSize::Lg)
    } else {
        (theme.radius.sm, IconSize::Md)
    }
}

/// What a tile shows.
#[derive(Debug, Clone)]
enum Face {
    Icon(Icon, Tone),
    Monogram(Person),
}

/// An icon tile or a monogram. Build it with [`icon_tile`] or [`monogram`].
#[derive(IntoElement)]
pub struct IconTile {
    face: Face,
    size: TileSize,
    label: Option<(ElementId, SharedString)>,
}

/// `icon` on a neutral tile (`text-secondary` on `bg-control`) at `size-control`, decorative:
/// the text beside it says what it is.
#[must_use]
pub const fn icon_tile(icon: Icon) -> IconTile {
    IconTile {
        face: Face::Icon(icon, Tone::Neutral),
        size: TileSize::Default,
        label: None,
    }
}

/// `who`'s initials on their hue, `radius-md`, at `size-control`, decorative (their name is
/// beside it). Two initials from 28 px, as an avatar's.
#[must_use]
pub fn monogram(who: &Person) -> IconTile {
    IconTile {
        face: Face::Monogram(who.clone()),
        size: TileSize::Default,
        label: None,
    }
}

impl IconTile {
    /// In `tone`'s colours: its `-text` on its `-bg` (an icon tile only; a monogram keeps its
    /// hue).
    #[must_use]
    pub fn tone(mut self, tone: Tone) -> Self {
        if let Face::Icon(icon, _) = self.face {
            self.face = Face::Icon(icon, tone);
        }
        self
    }

    #[must_use]
    pub const fn tile_size(mut self, size: TileSize) -> Self {
        self.size = size;
        self
    }

    /// On its own: an image named `label` ("PDF", "GitHub"), with element `id`.
    #[must_use]
    pub fn label(mut self, id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        self.label = Some((id.into(), label.into()));
        self
    }
}

/// A box `side` across with `radius` and `fill`, its content centred.
fn plate(side: Pixels, radius: Pixels, fill: Hsla) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(side)
        .rounded(radius)
        .bg(fill)
}

impl RenderOnce for IconTile {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let side = self.size.of(theme);
        let (radius, icon_size) = shape(side, theme);
        let el = match &self.face {
            Face::Icon(icon, tone) => {
                let tone = theme.tone(*tone);
                let svg = glyph(
                    *icon,
                    false,
                    icon_size.of(theme),
                    tone.text,
                    Pose::REST,
                    theme,
                );
                plate(side, radius, tone.bg).child(svg)
            }
            Face::Monogram(who) => {
                let two = side >= theme.size.avatar_28;
                plate(side, theme.radius.md, who.hue().fill(theme))
                    .type_style(&theme.initials_style(side))
                    .text_color(theme.colors.text_on_avatar)
                    .whitespace_nowrap()
                    .child(who.initials(two).clone())
            }
        };
        match self.label {
            Some((id, label)) => el
                .id(id)
                .role(Role::Image)
                .aria_label(label)
                .into_any_element(),
            None => el.into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::*;
    use crate::tokens::{Density, Identity, Variant};

    #[test]
    fn a_tile_turns_large_from_40_px() {
        for identity in Identity::ALL {
            let theme = Theme::new(identity, Variant::Light, Density::Comfortable, 1.0);
            assert_eq!(shape(theme.size.control_sm, &theme).1, IconSize::Md);
            let (under, from) = (theme.size.avatar_38, theme.size.avatar_44);
            assert_eq!(shape(under, &theme), (theme.radius.sm, IconSize::Md));
            assert_eq!(shape(from, &theme), (theme.radius.md, IconSize::Lg));
            assert_eq!(
                shape(px(40.), &theme),
                (theme.radius.md, IconSize::Lg),
                "40 px"
            );
            let big = TileSize::Avatar(AvatarSize::S64).of(&theme);
            assert_eq!(shape(big, &theme).1, IconSize::Lg);
        }
    }

    #[test]
    fn a_monogram_keeps_its_hue_whatever_the_tone() {
        let who = Person::new("bot", "Deploy Bot");
        let tile = monogram(&who).tone(Tone::Danger);
        assert!(matches!(tile.face, Face::Monogram(_)), "still a monogram");
        let tile = icon_tile(Icon::File).tone(Tone::Info);
        assert!(matches!(tile.face, Face::Icon(Icon::File, Tone::Info)));
    }
}
