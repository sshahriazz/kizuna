//! The Foundation page: the press core's state order (docs/04 §10.1) and its states, shown on
//! every registered foundation component (the press specimen).

use std::sync::Arc;

use gpui::{AnyElement, App, IntoElement as _, ParentElement as _, Styled as _, Window, div};
use kizuna_ui_kit::registry::{COMPONENTS, Scope};
use kizuna_ui_kit::{ActiveTheme as _, TypographyExt as _};

use crate::chrome::{caption, muted, page_header, section};

/// The state order, as the press core paints it (`kizuna_ui_kit::press`).
const ORDER: [(&str, &str); 6] = [
    (
        "The style",
        "The component's own fill, edge, shadow and content: instance styles first.",
    ),
    (
        "The value state",
        "Selected, on, chosen, error or a tint: replaces what it sets.",
    ),
    (
        "The state layer",
        "Hover, or pressed (which replaces hover), laid over the two above. Instant.",
    ),
    (
        "The content",
        "Text and icons, in the colour the layers above set.",
    ),
    (
        "The focus ring",
        "ring-focus, inside the control, with keyboard focus only.",
    ),
    (
        "Disabled",
        "Its own colours, painted last: removes the state layer and the ring.",
    ),
];

pub fn page(window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = Arc::clone(cx.theme());
    let order = ORDER.iter().enumerate().map(|(i, (layer, rule))| {
        div()
            .flex()
            .items_baseline()
            .gap(theme.space.s3)
            .child(caption(format!("{}", i + 1), &theme))
            .child(
                div()
                    .flex_none()
                    .w(theme.size.label_column)
                    .type_style(&theme.text.label)
                    .text_color(theme.colors.text_primary)
                    .child(*layer),
            )
            .child(muted(*rule, &theme))
    });
    let mut specimens = Vec::new();
    for entry in COMPONENTS.iter().filter(|e| e.scope == Scope::Foundation) {
        specimens.push(
            section(entry.name, &theme)
                .child(muted(entry.description, &theme))
                .child(entry.preview(window, cx)),
        );
    }
    div()
        .flex()
        .flex_col()
        .gap(theme.space.s8)
        .child(page_header(
            "Foundation",
            "Every interactive component keeps its states in the press core: the same states, \
             painted in the same order, for the pointer and the keyboard alike (docs/04 §10). \
             Hover, pressed and focus are shown held still beside the live controls; hover, \
             press and Tab the live ones.",
            &theme,
        ))
        .child(
            section("The state order", &theme)
                .child(div().flex().flex_col().gap(theme.space.s2).children(order)),
        )
        .children(specimens)
        .into_any_element()
}
