//! Scroll areas (docs/04 §9.5 Scrollbar): GPUI draws no scrollbar, so a pane that scrolls gets
//! one from here. The thumb is `size-scrollbar` wide (wider while hovered or dragged),
//! `space-0-5` in from the edge on a `size-scrollbar` track, `border-strong` at rest and
//! `text-muted` while hot, and shows only while the content overflows, with no fade. Drag the
//! thumb, press the track to jump, or use the wheel over it (it goes through to the pane).
//!
//! Place [`scrollbar`] as the last child of a `relative()` box that holds the scrolling element
//! (which `track_scroll`s the same handle), or [`list_scrollbar`] over a GPUI `list`. A wide
//! table that scrolls sideways (docs/04 §5.1) takes [`sideways_scrollbar`] along its bottom
//! edge, the same thumb turned on its side. It is
//! drawn and handled at paint time from the current scroll state, so it never lags a frame
//! behind the content. Keyboard and screen-reader users scroll by moving focus, as everywhere
//! else: the bar is pointer-only and takes no focus.
//!
//! [`ScrollArea`] puts the two together: content that scrolls, with its bar, filling its
//! container or growing up to a height (K11). [`ContainScroll`] keeps the wheel inside a
//! scroller nested in another one. [`IntoView`] keeps the row the keyboard moves to in sight,
//! however deep in the scroller it is, and a dialog's body keeps the control with focus in
//! sight ([`in_sight`]). The thumb's maths ([`Track`]) is plain numbers, tested
//! without a window.

mod area;
mod bar;
pub(crate) mod in_sight;
mod into_view;
mod preview;
pub(crate) mod source;
mod thumb;

use gpui::{InteractiveElement, ScrollHandle};

pub use area::{ScrollArea, scroll_area};
pub(crate) use bar::sideways_bar_for;
pub use bar::{Scrollbar, list_scrollbar, scrollbar, sideways_scrollbar};
pub use into_view::IntoView;
pub(crate) use source::Source;
pub use thumb::{Thumb, Track};

/// Keeps the wheel inside a scroller that sits inside another one (a list in a dialog): GPUI
/// hands a wheel event to every scroller under the pointer, so without this the dialog scrolls
/// along with its list. Like CSS `overscroll-behavior: contain`, it holds the wheel even at the
/// list's ends; a list too short to scroll lets it through to the outer scroller. Pass the
/// handle the element `track_scroll`s.
pub trait ContainScroll: InteractiveElement + Sized {
    #[must_use]
    fn contain_scroll(self, handle: &ScrollHandle) -> Self {
        let handle = handle.clone();
        // GPUI runs the element's own scroll before this listener, so the pane still moves;
        // only its ancestors don't.
        self.on_scroll(move |_, _, cx| {
            let max = handle.max_offset();
            if max.y > gpui::Pixels::ZERO || max.x > gpui::Pixels::ZERO {
                cx.stop_propagation();
            }
        })
    }
}

impl<E: InteractiveElement> ContainScroll for E {}
