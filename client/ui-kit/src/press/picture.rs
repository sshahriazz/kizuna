//! Two things a component needs beside [`Press::wire`](super::Press::wire):
//!
//! - **Icons that follow the content colour.** GPUI paints an SVG in its *own* text colour,
//!   never one it inherits, so an icon inside a control can't pick up the hover colour the
//!   control's text takes. Every pressable joins the [`GROUP`], and [`follow`] gives an icon
//!   the resting content colour and, under the pointer, hover's (which pressed keeps: the
//!   pointer is still on it, and every layer the kit builds presses in hover's colour).
//! - **Pictures of a transient state** ([`Held`], [`picture`]): hover, pressed and keyboard
//!   focus shown still, painted from the same resolved [`Looks`], for the Gallery's previews.
//!   A picture takes no input and is an image to screen readers.

use gpui::{
    Div, Hsla, InteractiveElement as _, Refineable as _, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Svg,
};

use super::{Layers, Look, Looks, Status, wire};
use crate::Theme;

/// The group every pressable joins (GPUI's `group`), so what is inside can follow its hover.
/// Groups nest: an icon follows the nearest pressable around it.
pub const GROUP: &str = "kit-press";

/// `glyph` painted in each state's content colour: `looks.rest`'s at rest (or `inherited`, the
/// colour of the text around it, where the look sets none), and hover's while the pointer is on
/// its pressable. Held by the keyboard, the resting look already is the pressed one.
#[must_use]
pub fn follow(glyph: Svg, looks: &Looks, inherited: Hsla) -> Svg {
    let rest = looks.rest.content.unwrap_or(inherited);
    let glyph = glyph.text_color(rest);
    match looks.hover.and_then(|look| look.content) {
        Some(hover) if hover != rest => glyph.group_hover(GROUP, move |s| s.text_color(hover)),
        _ => glyph,
    }
}

/// A transient state shown still.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Held {
    /// The pointer over it.
    Hover,
    /// The pointer (or Space or Enter) down on it.
    Pressed,
    /// Keyboard focus: the focus ring.
    Focus,
}

impl Held {
    pub const ALL: [Self; 3] = [Self::Hover, Self::Pressed, Self::Focus];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Hover => "Hover",
            Self::Pressed => "Pressed",
            Self::Focus => "Focus",
        }
    }

    /// What a picture of a control labelled `label` in this state is heard as: "Save, Hover"
    /// (a control named after the state is heard once).
    #[must_use]
    pub fn label(self, label: &str) -> SharedString {
        if label == self.name() {
            label.to_owned().into()
        } else {
            format!("{label}, {}", self.name()).into()
        }
    }

    /// Its look among `looks`; the resting one where the state can't show (disabled).
    #[must_use]
    pub fn of(self, looks: &Looks) -> Look {
        match self {
            Self::Hover => looks.hover,
            Self::Pressed => looks.pressed,
            Self::Focus => looks.focus,
        }
        .unwrap_or(looks.rest)
    }
}

/// `el`, a control labelled `label`, as a still picture of `held`: painted from `layers` as the
/// press core would paint that state (disabled ones show their resting look), heard as an image
/// named after the control and the state ("Save, Hover"; a control named after the state is
/// heard once). Returns the look, for the icons inside.
#[must_use]
pub fn picture(
    el: Stateful<Div>,
    label: &str,
    layers: &Layers,
    held: Held,
    disabled: bool,
    theme: &Theme,
) -> (Stateful<Div>, Look) {
    let status = if disabled {
        Status::Disabled
    } else {
        Status::Ready
    };
    let look = held.of(&layers.resolve(status, theme));
    let mut el = el.role(Role::Image).aria_label(held.label(label));
    el.style().refine(&wire::rest_style(&look, theme));
    (el, look)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::press::{Paint, Shadow};
    use crate::tokens::{Density, Identity, Variant};

    #[test]
    fn a_held_state_is_its_look_and_disabled_shows_the_rest() {
        let theme = Theme::new(Identity::Matsuri, Variant::Light, Density::Comfortable, 1.0);
        let c = &theme.colors;
        let layers = Layers {
            style: Paint::CLEAR.fill(c.bg_raised).shadow(Shadow::Button),
            hover: Paint::CLEAR.fill(c.bg_hover),
            pressed: Paint::CLEAR.fill(c.bg_pressed).shadow(Shadow::Pressed),
            ..Layers::default()
        };
        let looks = layers.resolve(Status::Ready, &theme);
        assert_eq!(Held::Hover.of(&looks), looks.hover.unwrap_or_default());
        assert_eq!(Held::Pressed.of(&looks).shadow, Shadow::Pressed);
        assert!(Held::Focus.of(&looks).ring);
        let disabled = layers.resolve(Status::Disabled, &theme);
        for held in Held::ALL {
            assert_eq!(held.of(&disabled), disabled.rest, "{held:?}");
        }
    }
}
