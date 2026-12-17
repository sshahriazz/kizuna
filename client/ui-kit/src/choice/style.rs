//! The choices' looks as press-core layers (docs/04 §9.2, §10.3): a checkbox's box and a
//! radio's circle, a switch's track and knob, a segmented option or a tab, and the row a label
//! sits in. Pure: tested without a window.

use gpui::{Hsla, Interpolate as _};

use crate::Theme;
use crate::press::{Layers, Look, Paint};
use crate::traits::ToggleState;

/// A checkbox's box or a radio's circle: `bg-sunken` with a `border-control` edge; checked,
/// mixed or chosen, `accent-solid`. Under the pointer, and pressed (as hover), an empty box's
/// fill is `bg-hover` laid on the surface in its `bg-sunken`'s place, as an off switch's track
/// (contrast decides, §10.3: `border-control` keeps 3:1 on it, and over `bg-sunken` the hover
/// and pressed layers drop it under 3:1 in light themes, K25); a filled one turns
/// `accent-solid-hover`. Disabled: `bg-control` with a `border-subtle` edge.
#[must_use]
pub fn mark_box(value: ToggleState, theme: &Theme) -> Layers {
    let c = &theme.colors;
    let filled = value != ToggleState::Off;
    let solid = |fill: Hsla| Paint::CLEAR.fill(fill).edge(fill);
    let hover = if filled {
        solid(c.accent_solid_hover)
    } else {
        Paint::CLEAR.fill(c.bg_hover).replacing()
    };
    Layers {
        style: Paint::CLEAR.fill(c.bg_sunken).edge(c.border_control),
        value: if filled {
            solid(c.accent_solid)
        } else {
            Paint::CLEAR
        },
        hover,
        pressed: hover,
        disabled: Paint::CLEAR.fill(c.bg_control).edge(c.border_subtle),
    }
}

/// A box in a cell that shows the pointer itself (the permission matrix's, whose cell takes
/// the `bg-hover` layer): an empty box keeps its `bg-sunken` under the pointer and pressed, as
/// a layer of its own on the cell's falls under 3:1 against `border-control` in light themes
/// (contrast decides, §10.3; K25). A filled one is as [`mark_box`].
#[must_use]
pub fn mark_in_cell(value: ToggleState, theme: &Theme) -> Layers {
    let layers = mark_box(value, theme);
    if value == ToggleState::Off {
        Layers {
            hover: Paint::CLEAR,
            pressed: Paint::CLEAR,
            ..layers
        }
    } else {
        layers
    }
}

/// A switch's track: off, `bg-sunken` with a `border-control` edge; on, `accent-solid`. Under
/// the pointer, and pressed (as hover), an off track's fill is `bg-hover` laid on the surface
/// in its `bg-sunken`'s place (contrast decides, §10.3); an on track turns
/// `accent-solid-hover`. Disabled: `bg-control` with a `border-subtle` edge.
#[must_use]
pub fn track(on: bool, theme: &Theme) -> Layers {
    let c = &theme.colors;
    let solid = |fill: Hsla| Paint::CLEAR.fill(fill).edge(fill);
    let hover = if on {
        solid(c.accent_solid_hover)
    } else {
        Paint::CLEAR.fill(c.bg_hover).replacing()
    };
    Layers {
        style: Paint::CLEAR.fill(c.bg_sunken).edge(c.border_control),
        value: if on {
            solid(c.accent_solid)
        } else {
            Paint::CLEAR
        },
        hover,
        pressed: hover,
        disabled: Paint::CLEAR.fill(c.bg_control).edge(c.border_subtle),
    }
}

/// A switch's knob: `border-control` off, `text-on-accent` on, `text-disabled` disabled.
/// `on` runs from 0 (off) to 1 (on) while the track's colour changes.
#[must_use]
pub fn knob(on: f32, disabled: bool, theme: &Theme) -> Hsla {
    let c = &theme.colors;
    if disabled {
        c.text_disabled
    } else {
        between(c.border_control, c.text_on_accent, on)
    }
}

/// `a` mixed toward `b` by `t`, exactly `a` at 0 (or under) and `b` at 1 (or over), so a
/// colour at rest is its token's, not a rounding of it.
fn between(a: Hsla, b: Hsla, t: f32) -> Hsla {
    if t <= 0.0 {
        a
    } else if t >= 1.0 {
        b
    } else {
        Hsla::interpolate(a, b, t)
    }
}

/// `to`'s resting look with its fill and edge mixed from `from`'s by `t` (0: `from`, 1:
/// `to`): a switch's track while its colour changes (§7.3 row 42).
#[must_use]
pub fn mix(from: &Look, to: &Look, t: f32) -> Look {
    let t = t.clamp(0.0, 1.0);
    let blend = |a: Option<Hsla>, b: Option<Hsla>| match (a, b) {
        (Some(a), Some(b)) => Some(between(a, b, t)),
        (a, b) => {
            if t < 1.0 {
                a
            } else {
                b
            }
        }
    };
    Look {
        fill: blend(from.fill, to.fill),
        edge: blend(from.edge, to.edge),
        ..*to
    }
}

/// A tab: an [`option`], but the selected tab keeps the `bg-hover` layer while pressed, as a
/// destructive menu row and the calendar's today do (contrast decides, §10.3): its bar
/// (`accent-solid`) keeps 3:1 against `bg-hover` on the page, and over `bg-pressed` falls under
/// it in one identity's light theme (K25).
#[must_use]
pub fn tab(selected: bool, theme: &Theme) -> Layers {
    let layers = option(selected, theme);
    if selected {
        Layers {
            pressed: Paint::CLEAR.fill(theme.colors.bg_hover),
            ..layers
        }
    } else {
        layers
    }
}

/// A segmented control's option or a tab: its label `text-secondary`, `text-primary` when
/// chosen or under the pointer, on the `bg-hover` layer (pressed: `bg-pressed`); disabled,
/// `text-disabled`. The segmented plate and the tab's bar are drawn beside it.
#[must_use]
pub fn option(chosen: bool, theme: &Theme) -> Layers {
    let c = &theme.colors;
    Layers {
        style: Paint::CLEAR.content(c.text_secondary),
        value: if chosen {
            Paint::CLEAR.content(c.text_primary)
        } else {
            Paint::CLEAR
        },
        hover: Paint::CLEAR.fill(c.bg_hover).content(c.text_primary),
        pressed: Paint::CLEAR.fill(c.bg_pressed),
        disabled: Paint::CLEAR.content(c.text_disabled),
    }
}

/// The row a checkbox's, radio's or switch's label sits in: `text-primary`, `text-disabled`
/// disabled. It paints no fill: its states show on its box or track
/// ([`crate::press::part`]).
#[must_use]
pub fn row(theme: &Theme) -> Layers {
    let c = &theme.colors;
    Layers {
        style: Paint::CLEAR.content(c.text_primary),
        disabled: Paint::CLEAR.content(c.text_disabled),
        ..Layers::default()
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
    fn a_box_fills_with_the_accent_when_checked_or_mixed_and_greys_out_disabled() {
        for theme in themes() {
            let c = &theme.colors;
            let off = mark_box(ToggleState::Off, &theme).resolve(Status::Ready, &theme);
            assert_eq!(off.rest.fill, Some(c.bg_sunken));
            assert_eq!(off.rest.edge, Some(c.border_control));
            assert_eq!(
                off.hover.and_then(|l| l.fill),
                Some(c.bg_hover),
                "bg-hover in bg-sunken's place, laid on the surface"
            );
            assert_eq!(
                off.pressed.and_then(|l| l.fill),
                Some(c.bg_hover),
                "as hover"
            );
            for value in [ToggleState::On, ToggleState::Indeterminate] {
                let on = mark_box(value, &theme).resolve(Status::Ready, &theme);
                assert_eq!(on.rest.fill, Some(c.accent_solid));
                assert_eq!(on.hover.and_then(|l| l.fill), Some(c.accent_solid_hover));
                assert_eq!(on.pressed.and_then(|l| l.edge), Some(c.accent_solid_hover));
                let off = mark_box(value, &theme).resolve(Status::Disabled, &theme);
                assert_eq!(off.rest.fill, Some(c.bg_control));
                assert_eq!(off.rest.edge, Some(c.border_subtle));
                assert!(off.hover.is_none() && off.focus.is_none());
            }
            let cell = mark_in_cell(ToggleState::Off, &theme).resolve(Status::Ready, &theme);
            for look in [cell.hover, cell.pressed] {
                assert_eq!(
                    look.and_then(|l| l.fill),
                    Some(c.bg_sunken),
                    "the cell shows it"
                );
            }
            let ticked = mark_in_cell(ToggleState::On, &theme).resolve(Status::Ready, &theme);
            assert_eq!(
                ticked.hover.and_then(|l| l.fill),
                Some(c.accent_solid_hover)
            );
            let focused = off.focus.unwrap_or_default();
            assert!(focused.ring);
            assert_eq!(focused.edge, Some(c.focus_ring), "the box's edge rings");
        }
    }

    #[test]
    fn an_off_switch_hovers_on_the_surface_and_pressed_is_as_hover() {
        for theme in themes() {
            let c = &theme.colors;
            let off = track(false, &theme).resolve(Status::Ready, &theme);
            assert_eq!(off.rest.fill, Some(c.bg_sunken));
            assert_eq!(
                off.hover.and_then(|l| l.fill),
                Some(c.bg_hover),
                "bg-hover in bg-sunken's place, laid on the surface"
            );
            assert_eq!(off.pressed.and_then(|l| l.fill), Some(c.bg_hover));
            let on = track(true, &theme).resolve(Status::Ready, &theme);
            assert_eq!(on.rest.fill, Some(c.accent_solid));
            assert_eq!(on.hover.and_then(|l| l.edge), Some(c.accent_solid_hover));
            assert_eq!(knob(0.0, false, &theme), c.border_control);
            assert_eq!(knob(1.0, false, &theme), c.text_on_accent);
            assert_eq!(knob(1.0, true, &theme), c.text_disabled);
        }
    }

    #[test]
    fn a_track_mixes_its_colour_from_off_to_on() {
        let theme = Theme::new(Identity::Washi, Variant::Light, Density::Comfortable, 1.0);
        let off = track(false, &theme).resolve(Status::Ready, &theme).rest;
        let on = track(true, &theme).resolve(Status::Ready, &theme).rest;
        assert_eq!(mix(&off, &on, 0.0).fill, off.fill);
        assert_eq!(mix(&off, &on, 1.0), on);
        let half = mix(&off, &on, 0.5).fill.unwrap_or_default();
        assert!(Some(half) != off.fill && Some(half) != on.fill, "between");
    }

    #[test]
    fn options_turn_primary_when_chosen_or_hovered() {
        for theme in themes() {
            let c = &theme.colors;
            let rest = option(false, &theme).resolve(Status::Ready, &theme);
            assert_eq!(rest.rest.content, Some(c.text_secondary));
            assert_eq!(rest.rest.fill, None, "the plate or the page shows through");
            assert_eq!(rest.hover.and_then(|l| l.content), Some(c.text_primary));
            let chosen = option(true, &theme).resolve(Status::Ready, &theme);
            assert_eq!(chosen.rest.content, Some(c.text_primary));
            let off = option(true, &theme).resolve(Status::Disabled, &theme);
            assert_eq!(off.rest.content, Some(c.text_disabled));
            let pressed = |l: &Layers| l.resolve(Status::Ready, &theme).pressed;
            let fill = |p: Option<Look>| p.and_then(|l| l.fill);
            let selected = tab(true, &theme);
            assert_eq!(
                fill(pressed(&selected)),
                fill(selected.resolve(Status::Ready, &theme).hover),
                "a selected tab keeps bg-hover pressed"
            );
            let other = tab(false, &theme);
            assert_eq!(fill(pressed(&other)), fill(pressed(&option(false, &theme))));
            assert_ne!(
                fill(pressed(&other)),
                fill(other.resolve(Status::Ready, &theme).hover)
            );
            let row = row(&theme).resolve(Status::Ready, &theme);
            assert_eq!((row.rest.fill, row.rest.edge), (None, None));
        }
    }
}
