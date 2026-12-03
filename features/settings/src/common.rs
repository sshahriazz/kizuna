//! What every settings page shares that the UI kit doesn't: a tab stop for
//! a control the view draws itself, and the column its groups sit in (the
//! settings page scrolls it, in a `layout::page_body`).

use gpui::{App, Div, FocusHandle, Styled, div, px};
use kizuna_ui_kit::tokens::space;

/// A tab stop for a control the view draws itself.
pub fn stop(cx: &mut App) -> FocusHandle {
    cx.focus_handle().tab_stop(true)
}

/// The page's groups, one under another (layout only: the settings page
/// scrolls and pads it).
pub fn body() -> Div {
    div().w_full().flex().flex_col().gap(px(space::S8))
}
