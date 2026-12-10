//! A row's look as press-core layers (docs/04 §9.4 "List item", §10.3 "Rows"): what it paints
//! at rest, selected, current, under the pointer, pressed and disabled, and its label's weight.
//! Pure: tested without a window.

use gpui::Pixels;

use super::RowKind;
use crate::Theme;
use crate::icon::IconColor;
use crate::press::{Layers, Paint};
use crate::typography::TypeStyle;

/// Where a row stands, beside the pointer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct RowState {
    /// The current item of a set (the open channel): `bg-selected`, `text-primary`; a nav row
    /// at the selected weight with its ring where the identity has one.
    pub selected: bool,
    /// The keyboard's row while focus stays in a field (a list box, the quick switcher):
    /// `bg-hover`, never `bg-selected` (§10.2).
    pub current: bool,
    /// A nav row drawn unread ([`super::Marks::strong`]): `text-primary` at the unread weight.
    pub strong: bool,
    /// A nav row dimmed (a muted channel, someone offline): `text-muted`.
    pub dimmed: bool,
    pub disabled: bool,
}

/// The colour tokens of a row's text and icons at rest and under the pointer (§8.3: icons take
/// their text's colour). The layers' content colours are these, so an icon moment in the row
/// can be kept in step with them.
pub(crate) fn ink(kind: RowKind, s: RowState) -> (IconColor, Option<IconColor>) {
    if s.disabled {
        return (IconColor::Disabled, None);
    }
    let rest = match kind {
        _ if s.selected => IconColor::Primary,
        RowKind::Nav if s.strong => IconColor::Primary,
        RowKind::Nav if s.dimmed => IconColor::Muted,
        RowKind::Nav => IconColor::Secondary,
        RowKind::Menu | RowKind::Line | RowKind::Tall => IconColor::Primary,
    };
    (rest, Some(IconColor::Primary))
}

/// Whether `kind` draws the selected ring in this theme (`line-row-ring`, 0 where the identity
/// has none). Every nav row carries the ring's width, clear unless selected, so selecting a row
/// never moves its content (§10.1).
pub(crate) fn ringed(kind: RowKind, theme: &Theme) -> bool {
    kind == RowKind::Nav && theme.line.row_ring > Pixels::ZERO
}

/// A row's layers (§10.1): its text colour; selected or current as the value state; the
/// `bg-hover` and `bg-pressed` layers; `text-disabled` last.
///
/// A current row already shows `bg-hover`, so under the pointer it stays `bg-hover` and pressed
/// is `bg-pressed`, each standing in its place instead of doubling the layer (only the pairs
/// the palette checks are ever drawn).
pub(crate) fn layers(kind: RowKind, s: RowState, theme: &Theme) -> Layers {
    let c = &theme.colors;
    let (rest, _) = ink(kind, s);
    let value = if s.selected {
        let selected = Paint::CLEAR.fill(c.bg_selected).content(c.text_primary);
        if ringed(kind, theme) {
            selected.edge(c.accent_border)
        } else {
            selected
        }
    } else if s.current {
        Paint::CLEAR.fill(c.bg_hover)
    } else {
        Paint::CLEAR
    };
    let hover = Paint::CLEAR.fill(c.bg_hover).content(c.text_primary);
    let pressed = Paint::CLEAR.fill(c.bg_pressed);
    let in_place = s.current && !s.selected;
    Layers {
        style: Paint::CLEAR.content(rest.of(theme)),
        value,
        hover: if in_place { hover.replacing() } else { hover },
        pressed: if in_place {
            pressed.replacing()
        } else {
            pressed
        },
        disabled: Paint::CLEAR.content(c.text_disabled),
    }
}

/// The label's role: `label`, and for a nav row its selected or unread weight (§3.2: the only
/// weight changes a state makes).
pub(crate) fn label_style(kind: RowKind, s: RowState, theme: &Theme) -> &TypeStyle {
    match kind {
        RowKind::Nav if s.selected => &theme.text.label_selected,
        RowKind::Nav if s.strong => &theme.text.label_unread,
        _ => &theme.text.label,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::press::Status;
    use crate::theme::over;
    use crate::tokens::{Density, Identity, Variant};

    fn themes() -> impl Iterator<Item = Theme> {
        Identity::ALL.into_iter().flat_map(|identity| {
            Variant::ALL
                .into_iter()
                .map(move |v| Theme::new(identity, v, Density::Comfortable, 1.0))
        })
    }

    const KINDS: [RowKind; 4] = [RowKind::Nav, RowKind::Menu, RowKind::Line, RowKind::Tall];

    #[test]
    fn nav_rows_rest_secondary_and_unread_or_selected_turn_primary_and_bolder() {
        for theme in themes() {
            let c = &theme.colors;
            let rest = |s: RowState| {
                layers(RowKind::Nav, s, &theme)
                    .resolve(Status::Ready, &theme)
                    .rest
            };
            assert_eq!(rest(RowState::default()).content, Some(c.text_secondary));
            let strong = RowState {
                strong: true,
                ..RowState::default()
            };
            assert_eq!(rest(strong).content, Some(c.text_primary));
            assert_eq!(
                label_style(RowKind::Nav, strong, &theme),
                &theme.text.label_unread
            );
            let dimmed = RowState {
                dimmed: true,
                ..RowState::default()
            };
            assert_eq!(rest(dimmed).content, Some(c.text_muted));
            let selected = RowState {
                selected: true,
                dimmed: true,
                ..RowState::default()
            };
            let look = rest(selected);
            assert_eq!(look.fill, Some(c.bg_selected));
            assert_eq!(look.content, Some(c.text_primary), "selected wins");
            assert_eq!(
                label_style(RowKind::Nav, selected, &theme),
                &theme.text.label_selected
            );
            let ring = (theme.line.row_ring > Pixels::ZERO).then_some(c.accent_border);
            assert_eq!(look.edge, ring, "the ring only where the identity has one");
        }
    }

    #[test]
    fn other_rows_rest_primary_at_one_weight() {
        for theme in themes() {
            for kind in [RowKind::Menu, RowKind::Line, RowKind::Tall] {
                let s = RowState {
                    strong: true,
                    selected: true,
                    ..RowState::default()
                };
                let look = layers(kind, s, &theme).resolve(Status::Ready, &theme);
                assert_eq!(look.rest.content, Some(theme.colors.text_primary));
                assert_eq!(look.rest.edge, None, "{kind:?}: no ring");
                assert_eq!(label_style(kind, s, &theme), &theme.text.label, "{kind:?}");
            }
        }
    }

    #[test]
    fn selected_and_current_never_look_alike_and_current_never_doubles_its_layer() {
        for theme in themes() {
            let c = &theme.colors;
            for kind in KINDS {
                let look = |s: RowState| layers(kind, s, &theme).resolve(Status::Ready, &theme);
                let selected = look(RowState {
                    selected: true,
                    ..RowState::default()
                });
                let current = look(RowState {
                    current: true,
                    ..RowState::default()
                });
                assert_ne!(selected.rest.fill, current.rest.fill, "{kind:?}");
                assert_eq!(current.rest.fill, Some(c.bg_hover));
                assert_eq!(current.hover.and_then(|l| l.fill), Some(c.bg_hover));
                assert_eq!(current.pressed.and_then(|l| l.fill), Some(c.bg_pressed));
                assert_eq!(
                    selected.hover.and_then(|l| l.fill),
                    Some(over(Some(c.bg_selected), c.bg_hover)),
                    "{kind:?}: the layer over the selected fill"
                );
            }
        }
    }

    #[test]
    fn hover_turns_text_primary_and_disabled_drops_every_layer() {
        for theme in themes() {
            let c = &theme.colors;
            for kind in KINDS {
                let looks =
                    layers(kind, RowState::default(), &theme).resolve(Status::Ready, &theme);
                assert_eq!(looks.hover.and_then(|l| l.content), Some(c.text_primary));
                assert_eq!(looks.pressed.and_then(|l| l.content), Some(c.text_primary));
                let off = RowState {
                    disabled: true,
                    ..RowState::default()
                };
                assert_eq!(ink(kind, off), (IconColor::Disabled, None));
                let looks = layers(kind, off, &theme).resolve(Status::Disabled, &theme);
                assert_eq!(looks.rest.content, Some(c.text_disabled));
                assert!(looks.hover.is_none() && looks.focus.is_none());
            }
        }
    }

    #[test]
    fn the_ink_is_the_layers_content() {
        for theme in themes() {
            for kind in KINDS {
                for bits in 0_u8..16 {
                    let s = RowState {
                        selected: bits & 1 != 0,
                        current: bits & 2 != 0,
                        strong: bits & 4 != 0,
                        dimmed: bits & 8 != 0,
                        disabled: false,
                    };
                    let looks = layers(kind, s, &theme).resolve(Status::Ready, &theme);
                    let (rest, hover) = ink(kind, s);
                    assert_eq!(looks.rest.content, Some(rest.of(&theme)), "{kind:?} {s:?}");
                    assert_eq!(
                        looks.hover.and_then(|l| l.content),
                        hover.map(|h| h.of(&theme))
                    );
                }
            }
        }
    }
}
