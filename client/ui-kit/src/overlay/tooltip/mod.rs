//! Tooltips (docs/04 §9.9 *Tooltip*, §7.3 row 11): a control's name, its shortcut as key caps
//! (9.7) `space-2` after it, and, for a disabled control, why it is disabled on a second line
//! in `small` `text-secondary`. `small` `text-primary` on the overlay surface, `radius-xs`,
//! padded `space-1` × `space-2`, up to `layout-tooltip-max-width` wide (it wraps), `space-1`
//! below its control and centred (above it at the window's bottom). A control can ask for its
//! tooltip beside it ([`Tip::side`]): a rail tile's is to its right (§9.5), on its left at the
//! window's right edge.
//!
//! On pointer hover it shows after `delay-tooltip`; on keyboard focus at once. Moving to a
//! neighbour within `delay-tooltip-swap` of one showing or hiding swaps it at once, and only
//! one shows in the app at a time. The first Esc hides it and stops there, whether it came from
//! the pointer or from keyboard focus (WCAG 1.4.13: dismissible without moving either); the
//! next Esc does what Esc does there (closes the dialog, sheet or menu). A press on its control
//! hides it too; it comes back once the pointer and focus have both left and one returns. It
//! never takes the pointer (drawn over its control, it would unhover it and flicker) and never
//! holds controls.
//!
//! Screen readers don't hear the tooltip itself: its control already carries the same name,
//! keys (`aria-keyshortcuts`) and reason (its description), so a tooltip is not an
//! accessibility node and needs no live region. Every icon button has one
//! ([`crate::button::IconButton`]); a button has one for its keys or its reason; a label cut
//! short gets its full text ([`truncated`]; inside a row or header, also while it has keyboard
//! focus: [`truncated_in`]).

mod preview;
mod state;
mod view;

use gpui::{
    App, Div, ElementId, Entity, FocusHandle, InteractiveElement as _, IntoElement as _,
    ParentElement as _, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    Window, canvas, deferred,
};

pub use view::Tooltip;

use super::{Side, TOOLTIPS};
use state::TipState;

/// What a tooltip says: its text, its shortcut's keys and, for a disabled control, why; and
/// where it shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tip {
    text: SharedString,
    shortcut: Option<&'static str>,
    reason: Option<SharedString>,
    /// Beside its control instead of below it.
    side: Option<Side>,
}

/// A tooltip saying `text` (the control's name, or a label's full text).
#[must_use]
pub fn tip(text: impl Into<SharedString>) -> Tip {
    Tip {
        text: text.into(),
        shortcut: None,
        reason: None,
        side: None,
    }
}

impl Tip {
    /// The keys of shortcut `id` (from the shortcut registry), as key caps after the text.
    #[must_use]
    pub const fn shortcut(mut self, id: &'static str) -> Self {
        self.shortcut = Some(id);
        self
    }

    /// Why the control is disabled, on a second line.
    #[must_use]
    pub fn reason(mut self, reason: impl Into<SharedString>) -> Self {
        self.reason = Some(reason.into());
        self
    }

    /// Shows on `side` of its control (a rail tile's: [`Side::AfterCentred`], to its right),
    /// flipping across it when there is no room; below it by default.
    #[must_use]
    pub const fn side(mut self, side: Side) -> Self {
        self.side = Some(side);
        self
    }

    #[must_use]
    pub const fn text(&self) -> &SharedString {
        &self.text
    }

    /// The side of its control it shows on.
    #[must_use]
    pub fn placed(&self) -> Side {
        self.side.unwrap_or(Side::BelowCentred)
    }
}

/// Gives `trigger`, a control drawn with element id `id` and focused through `focus` (none: a
/// control without a Tab stop), the tooltip `tip`. Call it after the press core has wired the
/// control ([`crate::press::Press::wire`]): it takes the element's one hover listener, so the
/// control must not set its own ([`crate::press::Press::on_hover`]; a control that follows
/// the pointer itself uses [`tooltip_hovering`]). The control needs `relative()`.
pub fn tooltip(
    trigger: Stateful<Div>,
    id: &ElementId,
    focus: Option<&FocusHandle>,
    tip: Tip,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let state = state::of(id, window, cx);
    let focused = focus.is_some_and(|f| f.is_focused(window));
    let view = state::sync(&state, focused, true, tip, window, cx);
    wire(trigger, &state, view, None, cx)
}

/// What a control does itself when the pointer comes onto it (`true`) or leaves.
pub type Hovering = Box<dyn Fn(bool, &mut Window, &mut App)>;

/// [`tooltip`] for a control that also follows the pointer itself (a reaction chip's emoji
/// loops while the pointer rests on it, §7.3 row 61): the element's one hover listener drives
/// both the tooltip and `hovering`.
pub fn tooltip_hovering(
    trigger: Stateful<Div>,
    id: &ElementId,
    focus: Option<&FocusHandle>,
    tip: Tip,
    hovering: Hovering,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let state = state::of(id, window, cx);
    let focused = focus.is_some_and(|f| f.is_focused(window));
    let view = state::sync(&state, focused, true, tip, window, cx);
    wire(trigger, &state, view, Some(hovering), cx)
}

/// Gives `label`, text drawn with element id `id` that is cut short with an ellipsis when it
/// doesn't fit (`truncate()`), a tooltip of its full `text`, shown only while it is cut short
/// (docs/04 §9.9: every truncated label's tooltip is its full text). On pointer hover only: a
/// label is not a Tab stop. The label needs `relative()` or no padding of its own.
pub fn truncated(
    label: Stateful<Div>,
    id: &ElementId,
    text: SharedString,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    cut_short(label, id, text, None, window, cx)
}

/// [`truncated`] for a label inside a control that takes focus through `focus` (a row of a
/// list, a section header): its full text shows on hover over the label, and at once while the
/// control has keyboard focus (§3.5: on hover or keyboard focus), when it is cut short.
pub fn truncated_in(
    label: Stateful<Div>,
    id: &ElementId,
    text: SharedString,
    focus: &FocusHandle,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    cut_short(label, id, text, Some(focus), window, cx)
}

fn cut_short(
    label: Stateful<Div>,
    id: &ElementId,
    text: SharedString,
    focus: Option<&FocusHandle>,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let state = state::of(id, window, cx);
    let cut = state.read(cx).cut();
    let focused = focus.is_some_and(|f| f.is_focused(window));
    let view = state::sync(&state, focused, cut.get(), tip(text.clone()), window, cx);
    // Measured as laid out: the full text's width against the label's.
    let measure = canvas(
        move |bounds, window, _| {
            let style = window.text_style();
            let size = style.font_size.to_pixels(window.rem_size());
            let line = SharedString::from(text.replace('\n', " "));
            let run = style.to_run(line.len());
            let shaped = window.text_system().shape_line(line, size, &[run], None);
            cut.set(shaped.width() > bounds.size.width);
        },
        |_, (), _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full();
    wire(label, &state, view, None, cx).child(measure)
}

/// The trigger's side of it: the pointer coming and going (heard by `hovering` too), a press
/// hiding it, its bounds, and the tooltip drawn above everything else.
fn wire(
    trigger: Stateful<Div>,
    state: &Entity<TipState>,
    view: Option<Entity<Tooltip>>,
    hovering: Option<Hovering>,
    cx: &App,
) -> Stateful<Div> {
    let bounds = state.read(cx).bounds().track();
    let (hover, press) = (state.downgrade(), state.downgrade());
    trigger
        .on_hover(move |on, window, cx| {
            hover.update(cx, |s, cx| s.hover(*on, cx)).ok();
            if let Some(hovering) = &hovering {
                hovering(*on, window, cx);
            }
        })
        .on_any_mouse_down(move |_, _, cx| {
            press.update(cx, |s, cx| s.hush(cx)).ok();
        })
        .child(bounds)
        .children(view.map(|v| deferred(v).with_priority(TOOLTIPS).into_any_element()))
}
