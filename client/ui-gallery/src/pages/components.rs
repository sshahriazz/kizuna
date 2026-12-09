//! The registry's pages: the list of every registered component, and one component's page.
//! Both draw from the registry alone, so a new component needs nothing here.

use std::sync::Arc;

use gpui::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement as _, ParentElement as _, Role,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use kizuna_ui_kit::registry::{COMPONENTS, Entry};
use kizuna_ui_kit::{ActiveTheme as _, Theme, TypographyExt as _};

use crate::chrome::{caption, muted, page_header};

/// An entry's name, scope, status and description.
fn about(entry: &Entry, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme.space.s1)
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(theme.space.s3)
                .child(
                    div()
                        .type_style(&theme.text.heading)
                        .text_color(theme.colors.text_primary)
                        .child(entry.name),
                )
                .child(caption(
                    format!("{} · {}", entry.scope.name(), entry.status.name()),
                    theme,
                )),
        )
        .child(muted(entry.description, theme))
}

/// The preview, on the page's surface, marked for the tests (`preview-<name>`). It is a
/// group named after the component, so a screen reader (and the accessibility snapshots,
/// T2) can tell one preview from the next.
fn preview(entry: &Entry, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let theme = Arc::clone(cx.theme());
    let id = preview_id(entry);
    let selector = id.clone();
    div()
        .id(id)
        .role(Role::Group)
        .aria_label(entry.name)
        .debug_selector(move || selector.to_string())
        .p(theme.space.s6)
        .rounded(theme.radius.lg)
        .border(theme.line.edge)
        .border_color(theme.colors.border_subtle)
        .child(entry.preview(window, cx))
}

/// The id of an entry's preview (`preview-Press specimen`), the tests' selector.
#[must_use]
pub fn preview_id(entry: &Entry) -> SharedString {
    format!("preview-{}", entry.name).into()
}

/// Every registered component: what it is, and its preview.
pub fn registry(window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = Arc::clone(cx.theme());
    let mut entries = Vec::with_capacity(COMPONENTS.len());
    for entry in COMPONENTS {
        entries.push(
            div()
                .flex()
                .flex_col()
                .gap(theme.space.s3)
                .child(about(entry, &theme))
                .child(preview(entry, window, cx)),
        );
    }
    div()
        .flex()
        .flex_col()
        .gap(theme.space.s8)
        .child(page_header(
            "Registry",
            format!(
                "Every kit component, {} so far, by scope. A component joins with its registry \
                 entry and preview (kizuna_ui_kit::registry); a test fails while one is missing.",
                COMPONENTS.len()
            ),
            &theme,
        ))
        .children(entries)
        .into_any_element()
}

/// One component: what it is, and its preview, every state.
pub fn page(entry: &Entry, window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = Arc::clone(cx.theme());
    div()
        .flex()
        .flex_col()
        .gap(theme.space.s6)
        .child(about(entry, &theme))
        .child(preview(entry, window, cx))
        .into_any_element()
}
