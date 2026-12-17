//! A cached region that stays in the screen reader's tree.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, AnyView, IntoElement as _, ParentElement as _, Pixels, Refineable as _,
    StyleRefinement, Styled as _, Window, canvas, div,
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

/// Measures the box it fills (put it in a `relative` box around a view's content) into
/// `height` as it draws. When the height changes, the view drawing it is drawn again next
/// frame, so a host laying that view out as a cached region of `height` ([`cached`]) follows
/// it: the view's own height, without the host drawing it each frame.
#[must_use]
pub fn measure(height: &Rc<Cell<Pixels>>) -> AnyElement {
    let height = Rc::clone(height);
    canvas(
        move |bounds, window, _| {
            let was = height.replace(bounds.size.height);
            if was != bounds.size.height {
                window.request_animation_frame();
            }
        },
        |_, (), _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
    .into_any_element()
}
