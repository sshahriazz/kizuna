//! A control whose states show on a part inside it (docs/04 §10.3): a checkbox's box or a
//! radio's circle ("layer on the box", "ring round the box"), a switch's track. The control
//! (the whole row, its label included) is wired with [`Press::ring_on_part`](super::Press):
//! it holds the role, the name, the focus and the clicks, and paints nothing. The part takes
//! the looks the control's status resolves to:
//!
//! - at rest, its resting look; with keyboard focus, the focused look (the ring and a
//!   bordered part's `focus-ring` edge);
//! - under the pointer and pressed, through the control's press group ([`GROUP`]), so
//!   hovering or pressing the label shows on the box too.
//!
//! Hover and focus-visible don't show together (`press/mod.rs`); GPUI redraws the window when
//! the input modality changes, so the ring read while drawing ([`ring_shown`]) stays in step.
//! While rings are always shown ([`crate::focus::rings_always`]) the ring stays under the
//! pointer and while pressed too.

use gpui::{
    App, Div, FocusHandle, InteractiveElement as _, Refineable as _, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window,
};

use super::wire::{rest_style, state_style};
use super::{GROUP, Look, Looks};
use crate::Theme;

/// Whether the control holding `focus` shows its ring: it has focus, and its focus shows
/// ([`crate::focus::rings_shown`]: from the keyboard, or always when the person asked).
#[must_use]
pub fn ring_shown(focus: Option<&FocusHandle>, window: &Window, cx: &App) -> bool {
    focus.is_some_and(|focus| focus.is_focused(window)) && crate::focus::rings_shown(window, cx)
}

/// `el`, a part of a control wired with [`Press::ring_on_part`](super::Press::ring_on_part),
/// painted from `looks` (resolved from the control's status): the focused look while `ring`
/// ([`ring_shown`]), else the resting one, and hover and pressed through the control's group
/// (ringed too while `ring`).
/// `el` brings its layout and its edge width, never its fill or shadow.
#[must_use]
pub fn part(el: Stateful<Div>, looks: &Looks, ring: bool, theme: &Theme) -> Stateful<Div> {
    let rest = match (ring, looks.focus) {
        (true, Some(focused)) => focused,
        _ => looks.rest,
    };
    let mut looks = *looks;
    if ring && looks.focus.is_some() {
        // Hover and pressed show only while rings are always shown (the keyboard turns hover
        // off): the ring stays with them.
        looks.ringed(theme);
    }
    let mut el = still(el, &rest, theme);
    if let Some(hover) = looks.hover {
        el = el.group_hover(GROUP, |s| state_style(s, &hover, theme));
    }
    if let Some(pressed) = looks.pressed {
        el = el.group_active(GROUP, |s| state_style(s, &pressed, theme));
    }
    el
}

/// `el`, a part, painted in `look` and nothing else: a state held still for the Gallery
/// ([`Held::of`](super::Held::of)), or a part of a control that takes no input.
#[must_use]
pub fn still(el: Stateful<Div>, look: &Look, theme: &Theme) -> Stateful<Div> {
    let mut el = el;
    el.style().refine(&rest_style(look, theme));
    el
}
