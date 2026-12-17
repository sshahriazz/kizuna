//! A cached region that stays in the screen reader's tree.

use gpui::{
    AnyElement, AnyView, IntoElement as _, ParentElement as _, Refineable as _, StyleRefinement,
    Styled as _, Window, div,
};

/// `view` as a cached region (GPUI's `AnyView::cached`): drawn again only when it notifies, or
/// when its box changes, and laid out from `style` alone.
///
/// While the accessibility tree is on ([`Window::is_a11y_active`]) the view is drawn uncached,
/// in a box styled the same. GPUI adds a view's accessibility nodes when it lays the view out;
/// a reused cached view skips that step, and the tree is rebuilt every frame, so on a partial
/// redraw every reused region would drop out of what a screen reader has. Turning the tree on
/// redraws the whole window, so the switch is seamless.
#[must_use]
pub fn cached(view: impl Into<AnyView>, style: StyleRefinement, window: &Window) -> AnyElement {
    let view = view.into();
    if window.is_a11y_active() {
        let mut slot = div();
        slot.style().refine(&style);
        slot.child(view).into_any_element()
    } else {
        view.cached(style).into_any_element()
    }
}
