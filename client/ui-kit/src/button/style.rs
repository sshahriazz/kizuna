//! The five button styles as press-core layers (docs/04 §9.1 "Button", §10.3): what each
//! paints at rest, on, under the pointer, pressed and disabled. Pure: tested without a window.

use crate::Theme;
use crate::icon::IconColor;
use crate::press::{Layers, Paint, Shadow};
use crate::theme::over;

/// How loud a button is (docs/04 §9.1).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ButtonStyle {
    /// The one main action of a screen, dialog or card: `accent-solid`, `text-on-accent`,
    /// `shadow-button`. At most one per view.
    Primary,
    /// Every other action beside a primary, and actions that stand alone in content: the
    /// quiet raised button (`bg-raised`, a `border-strong` edge, `shadow-button`).
    #[default]
    Secondary,
    /// Small actions inside a toned or raised surface (banners, toasts, cards, "Try again"
    /// under a failed message): `bg-control`, no edge, no shadow.
    Soft,
    /// Text actions in headers, toolbars and footers where a filled button would be loud: no
    /// fill, `text-secondary`.
    Ghost,
    /// Only the confirming button of an irreversible action ("Delete channel"):
    /// `danger-solid`, `text-on-danger`, `shadow-button`.
    Danger,
}

impl ButtonStyle {
    pub const ALL: [Self; 5] = [
        Self::Primary,
        Self::Secondary,
        Self::Soft,
        Self::Ghost,
        Self::Danger,
    ];

    /// Its name, as the Gallery shows it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Primary => "Primary",
            Self::Secondary => "Secondary",
            Self::Soft => "Soft",
            Self::Ghost => "Ghost",
            Self::Danger => "Danger",
        }
    }

    /// Whether it draws an edge at rest (primary, secondary and danger). The edge's width is
    /// `line-edge` in every style, so a style change never changes the size; a style without
    /// one leaves it clear.
    #[must_use]
    pub const fn has_edge(self) -> bool {
        matches!(self, Self::Primary | Self::Secondary | Self::Danger)
    }

    /// The colour tokens of its label, as an icon moment takes them: at rest and, where it
    /// changes, under the pointer. They are its layers' content colours (a test holds them
    /// together).
    #[must_use]
    pub const fn icon_colors(self, on: bool, disabled: bool) -> (IconColor, Option<IconColor>) {
        match self {
            _ if disabled => (IconColor::Disabled, None),
            Self::Primary => (IconColor::OnAccent, None),
            Self::Danger => (IconColor::OnDanger, None),
            _ if on => (IconColor::Accent, Some(IconColor::Primary)),
            Self::Secondary | Self::Soft => (IconColor::Primary, None),
            Self::Ghost => (IconColor::Secondary, Some(IconColor::Primary)),
        }
    }
}

/// A button's layers. `on` is a toggle button that is on (`aria-pressed`, a ghost or secondary
/// button): `bg-selected` with `accent-text`.
#[must_use]
pub fn layers(style: ButtonStyle, on: bool, theme: &Theme) -> Layers {
    let c = &theme.colors;
    match style {
        ButtonStyle::Primary => solid(
            c.accent_solid,
            c.accent_solid_hover,
            c.text_on_accent,
            theme,
        ),
        ButtonStyle::Danger => solid(
            c.danger_solid,
            c.danger_solid_hover,
            c.text_on_danger,
            theme,
        ),
        ButtonStyle::Secondary => Layers {
            style: Paint::CLEAR
                .fill(c.bg_raised)
                .edge(c.border_strong)
                .content(c.text_primary)
                .shadow(Shadow::Button),
            value: toggled(on, theme),
            hover: Paint::CLEAR.fill(c.bg_hover).content(c.text_primary),
            pressed: Paint::CLEAR.fill(c.bg_pressed).shadow(Shadow::Pressed),
            disabled: Paint::CLEAR
                .edge(c.border_subtle)
                .content(c.text_disabled)
                .shadow(Shadow::None),
        },
        // Hover is `bg-pressed` where its `bg-control` was; pressed lays `bg-hover` over that.
        ButtonStyle::Soft => Layers {
            style: Paint::CLEAR.fill(c.bg_control).content(c.text_primary),
            value: toggled(on, theme),
            hover: Paint::CLEAR
                .fill(c.bg_pressed)
                .content(c.text_primary)
                .replacing(),
            pressed: Paint::CLEAR
                .fill(over(Some(c.bg_pressed), c.bg_hover))
                .replacing(),
            disabled: Paint::CLEAR.content(c.text_disabled),
        },
        ButtonStyle::Ghost => quiet(c.text_secondary, on, theme),
    }
}

/// A button's layers on a status fill (a toast's, a banner's): a soft button keeps its hover
/// fill (`bg-pressed`) while pressed, as a destructive menu row keeps its layer (docs/04
/// §10.3): `bg-hover` laid over `bg-pressed` on a status `-bg` misses its minimum in some
/// themes. Other styles are as anywhere.
#[must_use]
pub fn on_tone(style: ButtonStyle, on: bool, theme: &Theme) -> Layers {
    let mut layers = layers(style, on, theme);
    if style == ButtonStyle::Soft {
        layers.pressed = Paint::CLEAR.fill(theme.colors.bg_pressed).replacing();
    }
    layers
}

/// A quiet pressable with no fill or edge at rest, its content in `rest` (a ghost button
/// `text-secondary`; an icon button `text-secondary`, a toolbar's tool `text-muted`): the
/// `bg-hover` layer with `text-primary` under the pointer, `bg-pressed` pressed,
/// `text-disabled` and no layer disabled. On, `bg-selected` with `accent-text`.
#[must_use]
pub fn quiet(rest: gpui::Hsla, on: bool, theme: &Theme) -> Layers {
    let c = &theme.colors;
    Layers {
        style: Paint::CLEAR.content(rest),
        value: toggled(on, theme),
        hover: Paint::CLEAR.fill(c.bg_hover).content(c.text_primary),
        pressed: Paint::CLEAR.fill(c.bg_pressed),
        disabled: Paint::CLEAR.content(c.text_disabled),
    }
}

/// A destructive ghost button's layers ("Remove link"): `danger-text` on nothing at rest and
/// on `bg-hover` under the pointer, and it keeps `bg-hover` pressed, as a destructive menu row
/// does (`danger-text` on `bg-pressed` misses 7:1 in high-contrast dark, docs/04 §10.3);
/// `text-disabled` disabled.
#[must_use]
pub fn destructive_ghost(theme: &Theme) -> Layers {
    let c = &theme.colors;
    let hover = Paint::CLEAR
        .fill(c.bg_hover)
        .content(c.danger_text)
        .replacing();
    Layers {
        style: Paint::CLEAR.content(c.danger_text),
        value: Paint::CLEAR,
        hover,
        pressed: hover,
        disabled: Paint::CLEAR.content(c.text_disabled),
    }
}

/// A filled button (primary, danger, the send button): its `-hover` fill under the pointer and
/// pressed, the shadow flattened pressed; disabled falls back to `bg-control` with a
/// `border-subtle` edge and no shadow.
fn solid(fill: gpui::Hsla, hover: gpui::Hsla, content: gpui::Hsla, theme: &Theme) -> Layers {
    let c = &theme.colors;
    Layers {
        style: Paint::CLEAR
            .fill(fill)
            .edge(fill)
            .content(content)
            .shadow(Shadow::Button),
        value: Paint::CLEAR,
        hover: Paint::CLEAR.fill(hover).edge(hover),
        pressed: Paint::CLEAR.fill(hover).shadow(Shadow::Pressed),
        disabled: Paint::CLEAR
            .fill(c.bg_control)
            .edge(c.border_subtle)
            .content(c.text_disabled)
            .shadow(Shadow::None),
    }
}

/// The primary button's layers (the send button is one).
#[must_use]
pub fn primary(theme: &Theme) -> Layers {
    layers(ButtonStyle::Primary, false, theme)
}

/// A toggle that is on: `bg-selected` with `accent-text` (§10.2). Hover's `text-primary`
/// replaces the accent under the pointer, as for every quiet button (§10.3).
fn toggled(on: bool, theme: &Theme) -> Paint {
    if on {
        Paint::CLEAR
            .fill(theme.colors.bg_selected)
            .content(theme.colors.accent_text)
    } else {
        Paint::CLEAR
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::press::Status;
    use crate::tokens::{Density, Identity, Variant};

    fn themes() -> impl Iterator<Item = Theme> {
        Identity::ALL.into_iter().flat_map(|identity| {
            Variant::ALL
                .into_iter()
                .map(move |v| Theme::new(identity, v, Density::Comfortable, 1.0))
        })
    }

    #[test]
    fn pressed_keeps_hovers_content_so_icons_can_follow_hover() {
        for theme in themes() {
            for style in ButtonStyle::ALL {
                for on in [false, true] {
                    let looks = layers(style, on, &theme).resolve(Status::Ready, &theme);
                    let (hover, pressed) = (looks.hover.unwrap_or_default(), looks.pressed);
                    assert_eq!(
                        pressed.map(|p| p.content),
                        Some(hover.content),
                        "{style:?}, on {on}"
                    );
                }
            }
        }
    }

    #[test]
    fn filled_buttons_deepen_and_flatten_and_fall_back_to_bg_control_disabled() {
        for theme in themes() {
            let c = &theme.colors;
            let looks = layers(ButtonStyle::Primary, false, &theme).resolve(Status::Ready, &theme);
            assert_eq!(looks.rest.fill, Some(c.accent_solid));
            assert_eq!(looks.rest.shadow, Shadow::Button);
            let hover = looks.hover.unwrap_or_default();
            assert_eq!(hover.fill, Some(c.accent_solid_hover));
            assert_eq!(hover.edge, Some(c.accent_solid_hover));
            let pressed = looks.pressed.unwrap_or_default();
            assert_eq!(pressed.fill, Some(c.accent_solid_hover), "keeps -hover");
            assert_eq!(pressed.shadow, Shadow::Pressed, "flattens, never sinks");
            let off = layers(ButtonStyle::Danger, false, &theme).resolve(Status::Disabled, &theme);
            assert_eq!(off.rest.fill, Some(c.bg_control));
            assert_eq!(off.rest.edge, Some(c.border_subtle));
            assert_eq!(off.rest.content, Some(c.text_disabled));
            assert_eq!(off.rest.shadow, Shadow::None);
            assert!(off.hover.is_none() && off.focus.is_none());
        }
    }

    #[test]
    fn soft_hover_stands_in_for_its_fill_and_pressed_lays_hover_over_it() {
        for theme in themes() {
            let c = &theme.colors;
            let looks = layers(ButtonStyle::Soft, false, &theme).resolve(Status::Ready, &theme);
            assert_eq!(looks.rest.fill, Some(c.bg_control));
            assert_eq!(looks.rest.edge, None, "no edge drawn");
            assert_eq!(looks.hover.and_then(|l| l.fill), Some(c.bg_pressed));
            assert_eq!(
                looks.pressed.and_then(|l| l.fill),
                Some(over(Some(c.bg_pressed), c.bg_hover))
            );
        }
    }

    #[test]
    fn a_soft_button_on_a_status_fill_keeps_its_hover_fill_pressed() {
        for theme in themes() {
            let c = &theme.colors;
            let looks = on_tone(ButtonStyle::Soft, false, &theme).resolve(Status::Ready, &theme);
            assert_eq!(looks.rest.fill, Some(c.bg_control));
            assert_eq!(looks.hover.and_then(|l| l.fill), Some(c.bg_pressed));
            let pressed = looks.pressed.unwrap_or_default();
            assert_eq!(pressed.fill, Some(c.bg_pressed), "no bg-hover over it");
            assert_eq!(pressed.content, Some(c.text_primary));
            let primary = on_tone(ButtonStyle::Primary, false, &theme);
            assert_eq!(
                primary.resolve(Status::Ready, &theme),
                layers(ButtonStyle::Primary, false, &theme).resolve(Status::Ready, &theme)
            );
        }
    }

    #[test]
    fn quiet_buttons_turn_primary_under_the_pointer_and_toggles_show_the_accent() {
        for theme in themes() {
            let c = &theme.colors;
            let ghost = layers(ButtonStyle::Ghost, false, &theme).resolve(Status::Ready, &theme);
            assert_eq!(ghost.rest.fill, None);
            assert_eq!(ghost.rest.content, Some(c.text_secondary));
            assert_eq!(ghost.hover.and_then(|l| l.content), Some(c.text_primary));
            let on = layers(ButtonStyle::Ghost, true, &theme).resolve(Status::Ready, &theme);
            assert_eq!(on.rest.fill, Some(c.bg_selected));
            assert_eq!(on.rest.content, Some(c.accent_text));
            assert_eq!(on.hover.and_then(|l| l.content), Some(c.text_primary));
            let secondary =
                layers(ButtonStyle::Secondary, true, &theme).resolve(Status::Ready, &theme);
            assert_eq!(secondary.rest.fill, Some(c.bg_selected));
            assert_eq!(secondary.rest.edge, Some(c.border_strong), "keeps its edge");
        }
    }

    #[test]
    fn an_icon_moments_colours_are_the_layers_content() {
        for theme in themes() {
            for style in ButtonStyle::ALL {
                for (on, disabled) in [(false, false), (true, false), (false, true)] {
                    let status = if disabled {
                        Status::Disabled
                    } else {
                        Status::Ready
                    };
                    let looks = layers(style, on, &theme).resolve(status, &theme);
                    let (rest, hover) = style.icon_colors(on, disabled);
                    let at = format!("{style:?}, on {on}, disabled {disabled}");
                    assert_eq!(looks.rest.content, Some(rest.of(&theme)), "{at}");
                    let hovered = looks.hover.and_then(|l| l.content);
                    match hover {
                        Some(hover) => assert_eq!(hovered, Some(hover.of(&theme)), "{at}"),
                        None => assert!(hovered.is_none_or(|c| c == rest.of(&theme)), "{at}"),
                    }
                }
            }
        }
    }

    #[test]
    fn a_destructive_ghost_stays_danger_text_and_keeps_its_hover_pressed() {
        for theme in themes() {
            let c = &theme.colors;
            let looks = destructive_ghost(&theme).resolve(Status::Ready, &theme);
            assert_eq!(looks.rest.fill, None);
            assert_eq!(looks.rest.content, Some(c.danger_text));
            let hover = looks.hover.unwrap_or_default();
            assert_eq!(hover.fill, Some(c.bg_hover));
            assert_eq!(hover.content, Some(c.danger_text));
            let pressed = looks.pressed.unwrap_or_default();
            assert_eq!(
                pressed.fill,
                Some(c.bg_hover),
                "no bg-pressed under danger-text"
            );
            assert_eq!(pressed.content, Some(c.danger_text));
            let off = destructive_ghost(&theme).resolve(Status::Disabled, &theme);
            assert_eq!(off.rest.content, Some(c.text_disabled));
        }
    }

    #[test]
    fn busy_keeps_hover_and_shows_nothing_pressed() {
        let theme = Theme::new(Identity::Sumi, Variant::Dark, Density::Compact, 1.0);
        for style in ButtonStyle::ALL {
            let looks = layers(style, false, &theme).resolve(Status::Busy, &theme);
            assert!(
                looks.hover.is_some() && looks.pressed.is_none(),
                "{style:?}"
            );
            assert!(looks.focus.is_some(), "{style:?} keeps focus");
        }
    }
}
