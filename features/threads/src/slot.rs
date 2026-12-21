//! Under a thread's replies (the sample's thread pane; docs/04's "Also send to #channel"):
//! the composer the host mounts (S5's, writing to the thread's own channel), then "Also send
//! to #design", which sends each reply to the thread's channel too.

use std::rc::Rc;

use gpui::{AnyView, FocusHandle, StyleRefinement};
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::choice::checkbox;
use kizuna_ui_kit::layout::ReadingColumn as _;
use kizuna_ui_kit::prelude::*;

/// Turns "Also send to" on or off in the host's composer.
pub type AlsoSend = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// The composer, a cached region of the `height` it drew last (drawn uncached until it has
/// drawn), then its option saying `also_send` ("Also send to #design"; none in a forum post,
/// S16), on if `on`; pressing it asks `toggle` for the other value.
pub fn composer(
    (composer, height): (&AnyView, Pixels),
    also_send: Option<&str>,
    on: bool,
    focus: &FocusHandle,
    toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
    window: &Window,
    cx: &App,
) -> Stateful<Div> {
    let theme = cx.theme();
    let s = &theme.space;
    let option = also_send.map(|also_send| {
        let option = checkbox("thread-also-send", also_send.to_owned())
            .toggle_state(on)
            .focusable(focus)
            .on_toggle(move |state, window, cx| toggle(state.is_on(), window, cx));
        // In the reading column, under the composer's frame (its left edge).
        div().reading_column(theme).pb(s.s3).child(option)
    });
    div()
        .id("thread-composer")
        .flex_none()
        .w_full()
        .flex()
        .flex_col()
        .child(if height > Pixels::ZERO {
            a11y::cached(
                composer.clone(),
                StyleRefinement::default().flex_none().w_full().h(height),
                window,
            )
        } else {
            composer.clone().into_any_element()
        })
        .children(option)
}
