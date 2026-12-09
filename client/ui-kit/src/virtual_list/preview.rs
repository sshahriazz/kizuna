//! The virtual list's Gallery page: a thousand made-up rows of varied length, newest at the
//! bottom. The message rows themselves are built from kit parts later (K18, S4); these are
//! plain text, enough to scroll, page and see the plate.

use std::sync::Arc;

use gpui::{
    AnyElement, App, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window, div,
};

use super::{Row, VirtualList};
use crate::registry::{Component, Scope, Status};
use crate::{ActiveTheme as _, TypographyExt as _};

/// Rows in the preview, all loaded.
const ROWS: usize = 1_000;
/// Words the made-up rows are cut from.
const TEXT: &str = "The build is green again; can someone review the deploy notes before lunch? \
    I think we should ship it today, or tomorrow at the latest, once the flaky test on the \
    staging server is fixed and the design review doc is ready for everyone to read.";

/// A row's text: one in seven runs long enough to wrap.
fn text(position: usize) -> &'static str {
    let words = if position.is_multiple_of(7) {
        TEXT.split(' ').count()
    } else {
        3 + position % 9
    };
    let end = TEXT
        .match_indices(' ')
        .nth(words.saturating_sub(1))
        .map_or(TEXT.len(), |(at, _)| at);
    TEXT.get(..end).unwrap_or(TEXT)
}

fn row(position: usize, cx: &App) -> Row {
    let theme = Arc::clone(cx.theme());
    let label = SharedString::from(format!("Row {}", position + 1));
    let body = text(position);
    let element = div()
        .px(theme.space.message_x)
        .py(theme.space.message_y)
        .flex()
        .flex_col()
        .child(
            div()
                .type_style(&theme.text.body_strong)
                .text_color(theme.colors.text_primary)
                .child(label.clone()),
        )
        .child(
            div()
                .type_style(&theme.text.body)
                .text_color(theme.colors.text_secondary)
                .child(body),
        );
    Row::new(format!("{label}, {body}"), element)
}

impl Component for VirtualList {
    const NAME: &'static str = "Virtual list";
    const SCOPE: Scope = Scope::Messages;
    const STATUS: Status = Status::Fixture;
    const DESCRIPTION: &'static str = "The message list's engine (docs/04 §9.6): any number of \
        rows, only those on screen laid out, newest at the bottom, history loaded as the reader \
        nears it, one Tab stop with the arrows, Page Up and Down, Home and End. Shown with \
        made-up rows until the message rows arrive.";

    fn preview(window: &mut Window, cx: &mut App) -> AnyElement {
        let list = window.use_keyed_state("virtual-list-preview", cx, |_, cx| {
            VirtualList::new(
                "Preview rows",
                ROWS,
                ROWS,
                |position, _, cx| row(position, cx),
                cx,
            )
        });
        let theme = Arc::clone(cx.theme());
        div()
            .w_full()
            .max_w(theme.layout.reading_max)
            .h(theme.layout.panel)
            .rounded(theme.radius.md)
            .border(theme.line.edge)
            .border_color(theme.colors.border_subtle)
            .overflow_hidden()
            .child(list)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_vary_in_length_and_end_on_a_word() {
        assert_eq!(text(1), "The build is green");
        assert_eq!(text(0), TEXT, "the long ones are the whole text");
        assert!((1..50).map(text).any(|t| t.split(' ').count() > 10));
    }
}
