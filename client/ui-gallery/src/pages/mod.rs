//! The main pane's pages. Each reads `cx.theme()` as it draws, so a switch redraws it.

mod colors;
mod components;
mod foundation;
mod icons;
mod shape;
mod type_ramp;

use std::sync::Arc;

use gpui::{AnyElement, App, IntoElement as _, ParentElement as _, Styled as _, Window, div};
use kizuna_ui_kit::ActiveTheme as _;

use crate::Page;
use crate::chrome::page_header;

/// The page `page`, whole.
pub fn page(page: Page, window: &mut Window, cx: &mut App) -> AnyElement {
    match page {
        Page::Foundation => foundation::page(window, cx),
        Page::Theme => theme(cx),
        Page::Icons => icons::page(window, cx),
        Page::Registry => components::registry(window, cx),
        Page::Component(_) => page.entry().map_or_else(
            || div().into_any_element(),
            |entry| components::page(entry, window, cx),
        ),
    }
}

/// Every token of the active theme, as the theme resolved it.
fn theme(cx: &App) -> AnyElement {
    let theme = Arc::clone(cx.theme());
    div()
        .flex()
        .flex_col()
        .gap(theme.space.s8)
        .child(page_header(
            "Theme",
            "Every token of the identity, theme, density and text size above, read from the \
             theme the kit resolved (docs/04 §2–§6).",
            &theme,
        ))
        .child(colors::roles(&theme))
        .child(colors::tones(&theme))
        .child(type_ramp::ramp(&theme))
        .child(type_ramp::scripts(&theme))
        .child(shape::spacing(&theme))
        .child(shape::radii(&theme))
        .child(shape::corners(&theme))
        .child(shape::elevations(&theme))
        .into_any_element()
}
