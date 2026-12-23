//! The chips' layers (docs/04 §9.6, §9.7, §10.3), as data, so the state order is tested
//! without a window.

use gpui::{Hsla, Interpolate as _};

use crate::Theme;
use crate::press::{Layers, Paint, Shadow};
use crate::theme::over;

/// What kind of chip is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// A filter chip: a toggle button.
    Filter,
    /// A filter whose value is picked from a menu or a list it opens.
    Picker,
    /// A chosen person or role: the chip removes it.
    Removable,
}

/// A filter, picker or removable chip's layers. Off and removable chips take the soft button's rule:
/// `bg-pressed` in place of their `bg-control` under the pointer, `bg-hover` over that pressed.
/// A chip that is on lays `bg-pressed` over its accent, hovered and pressed alike (a second
/// layer over `accent-subtle` drops `text-primary` under 7:1 in high-contrast dark).
pub(super) fn chip(kind: Kind, on: bool, theme: &Theme) -> Layers {
    let c = &theme.colors;
    let rest = match kind {
        Kind::Filter | Kind::Picker => c.text_secondary,
        Kind::Removable => c.text_primary,
    };
    let style = Paint::CLEAR
        .fill(c.bg_control)
        .edge(c.border_edge)
        .content(rest);
    let disabled = Paint::CLEAR.edge(c.border_subtle).content(c.text_disabled);
    if on && kind != Kind::Removable {
        let layer = Paint::CLEAR.fill(c.bg_pressed);
        return Layers {
            style,
            value: Paint::CLEAR
                .fill(c.accent_subtle)
                .edge(c.accent_border)
                .content(c.accent_text),
            hover: layer.edge(c.border_strong).content(c.text_primary),
            pressed: layer,
            disabled,
        };
    }
    Layers {
        style,
        value: Paint::CLEAR,
        hover: Paint::CLEAR
            .fill(c.bg_pressed)
            .edge(c.border_strong)
            .content(c.text_primary)
            .replacing(),
        pressed: Paint::CLEAR
            .fill(over(Some(c.bg_pressed), c.bg_hover))
            .replacing(),
        disabled,
    }
}

/// A reaction chip's layers: others' at rest on `bg-raised` with the sticker, yours on
/// `accent-subtle`; the edge turns `border-strong` (yours `accent-solid`) under the pointer;
/// pressed lays `bg-pressed` and flattens the sticker. The add chip's glyph is `text-muted` at
/// rest. Content turns `text-primary` under the pointer where the resting colour wouldn't hold
/// on the pressed layer (yours: `accent-text` over `bg-pressed` fails in several themes) and
/// on the add chip, as a quiet icon button's.
pub(super) fn reaction(yours: bool, add: bool, theme: &Theme) -> Layers {
    let c = &theme.colors;
    let rest = if add { c.text_muted } else { c.text_secondary };
    let hover = if yours {
        Paint::CLEAR.edge(c.accent_solid).content(c.text_primary)
    } else if add {
        Paint::CLEAR.edge(c.border_strong).content(c.text_primary)
    } else {
        Paint::CLEAR.edge(c.border_strong)
    };
    Layers {
        style: Paint::CLEAR
            .fill(c.bg_raised)
            .edge(c.border_edge)
            .content(rest)
            .shadow(Shadow::Sticker),
        value: if yours {
            Paint::CLEAR
                .fill(c.accent_subtle)
                .edge(c.accent_edge)
                .content(c.accent_text)
        } else {
            Paint::CLEAR
        },
        hover,
        pressed: Paint::CLEAR.fill(c.bg_pressed).shadow(Shadow::Pressed),
        disabled: Paint::CLEAR
            .edge(c.border_subtle)
            .content(c.text_disabled)
            .shadow(Shadow::None),
    }
}

/// A reaction chip's layers while its colour turns to yours or back (§7.3 rows 51 and 56,
/// `duration-small`, `ease-move`): `to`'s layers with the resting fill, edge and content mixed
/// from `from`'s by `t` (0: exactly `from`, 1: exactly `to`). States under the pointer are
/// `to`'s.
pub(super) fn turning(from: &Layers, to: &Layers, t: f32) -> Layers {
    if t >= 1.0 {
        return *to;
    }
    let (a, b) = (from.style.then(from.value), to.style.then(to.value));
    let mix = |x: Option<Hsla>, y: Option<Hsla>| match (x, y) {
        (Some(x), Some(y)) if t > 0.0 => Some(Hsla::interpolate(x, y, t)),
        (x, _) => x,
    };
    Layers {
        style: Paint {
            fill: mix(a.fill, b.fill),
            edge: mix(a.edge, b.edge),
            content: mix(a.content, b.content),
            ..b
        },
        value: Paint::CLEAR,
        ..*to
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
    fn an_off_chip_takes_the_soft_buttons_rule() {
        for theme in themes() {
            let c = &theme.colors;
            let looks = chip(Kind::Filter, false, &theme).resolve(Status::Ready, &theme);
            assert_eq!(looks.rest.fill, Some(c.bg_control));
            assert_eq!(looks.rest.content, Some(c.text_secondary));
            let hover = looks.hover.unwrap_or_default();
            assert_eq!(hover.fill, Some(c.bg_pressed), "bg-pressed in its place");
            assert_eq!(hover.edge, Some(c.border_strong));
            assert_eq!(hover.content, Some(c.text_primary));
            let pressed = looks.pressed.unwrap_or_default();
            assert_eq!(pressed.fill, Some(over(Some(c.bg_pressed), c.bg_hover)));
            assert_eq!(pressed.content, Some(c.text_primary), "as hover");
            let picker = chip(Kind::Picker, false, &theme).resolve(Status::Ready, &theme);
            assert_eq!(picker, looks, "a picker chip looks as a filter chip");
            let removable = chip(Kind::Removable, false, &theme).resolve(Status::Ready, &theme);
            assert_eq!(removable.rest.content, Some(c.text_primary));
        }
    }

    #[test]
    fn an_on_chip_lays_one_layer_over_its_accent() {
        for theme in themes() {
            let c = &theme.colors;
            let looks = chip(Kind::Filter, true, &theme).resolve(Status::Ready, &theme);
            assert_eq!(looks.rest.fill, Some(c.accent_subtle));
            assert_eq!(looks.rest.edge, Some(c.accent_border));
            assert_eq!(looks.rest.content, Some(c.accent_text));
            let layered = Some(over(Some(c.accent_subtle), c.bg_pressed));
            let hover = looks.hover.unwrap_or_default();
            let pressed = looks.pressed.unwrap_or_default();
            assert_eq!(hover.fill, layered);
            assert_eq!(pressed.fill, layered, "pressed as hover: one layer only");
            assert_eq!(hover.content, Some(c.text_primary));
            assert_eq!(pressed.content, Some(c.text_primary));
            let off = chip(Kind::Filter, true, &theme).resolve(Status::Disabled, &theme);
            assert_eq!(off.rest.content, Some(c.text_disabled));
            assert_eq!(off.rest.edge, Some(c.border_subtle));
        }
    }

    #[test]
    fn a_reaction_chip_flattens_its_sticker_when_pressed() {
        for theme in themes() {
            let c = &theme.colors;
            let others = reaction(false, false, &theme).resolve(Status::Ready, &theme);
            assert_eq!(others.rest.fill, Some(c.bg_raised));
            assert_eq!(others.rest.content, Some(c.text_secondary));
            assert_eq!(others.rest.shadow, Shadow::Sticker);
            let hover = others.hover.unwrap_or_default();
            assert_eq!(hover.edge, Some(c.border_strong));
            assert_eq!(hover.fill, Some(c.bg_raised), "hover lays no layer");
            let pressed = others.pressed.unwrap_or_default();
            assert_eq!(pressed.shadow, Shadow::Pressed);
            assert_eq!(pressed.fill, Some(over(Some(c.bg_raised), c.bg_pressed)));
            let yours = reaction(true, false, &theme).resolve(Status::Ready, &theme);
            assert_eq!(yours.rest.fill, Some(c.accent_subtle));
            assert_eq!(yours.rest.edge, Some(c.accent_edge));
            assert_eq!(yours.rest.content, Some(c.accent_text));
            let hover = yours.hover.unwrap_or_default();
            assert_eq!(hover.edge, Some(c.accent_solid));
            assert_eq!(hover.content, Some(c.text_primary));
            let add = reaction(false, true, &theme).resolve(Status::Disabled, &theme);
            assert_eq!(add.rest.shadow, Shadow::None, "disabled drops the sticker");
            assert_eq!(add.rest.content, Some(c.text_disabled));
        }
    }
}
