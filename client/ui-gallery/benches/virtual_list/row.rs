//! The bench's message row: v1's §9 Message (what v1's bench drew, so the frames compare), from
//! v2's tokens. The first of a run by one author shows an avatar (`size-avatar-message`, the
//! author's hue, initials in the initials face), the name and the time, with
//! `space-message-group` above; the rest line their text up after the avatar's column.
//!
//! The text comes from the kit tests' made-up history (`list_support/history.rs`, v1's own),
//! so every position reads as it did in v1. The kit's tests draw that history without avatars;
//! v1's bench drew them, so this row does too. v2 has no avatar component yet: this stands in
//! for it with the same work (a rounded fill and shaped initials).

use gpui::{App, Div, Hsla, ParentElement as _, Styled as _, div};
use kizuna_ui_kit::virtual_list::Row;
use kizuna_ui_kit::{ActiveTheme as _, Theme, TypographyExt as _};

use crate::history;

/// The message at `position` (0 = oldest) as a list row.
pub fn message(position: usize, cx: &App) -> Row {
    let theme = cx.theme();
    let m = history::message(position);
    let label = format!("{}, {}, {}", m.author, m.time, m.text);
    let body = div()
        .type_style(&theme.text.body)
        .text_color(theme.colors.text_primary)
        .child(m.text);
    let element = div()
        .flex()
        .px(theme.space.message_x)
        .pb(theme.space.message_y);
    if !m.starts_group {
        let indent = theme.space.message_x + theme.size.avatar_message + theme.space.avatar_gap;
        return Row::new(
            label,
            element
                .pl(indent)
                .child(div().flex_1().min_w_0().child(body)),
        );
    }
    let header = div()
        .flex()
        .items_baseline()
        .gap(theme.space.s2)
        .child(
            div()
                .type_style(&theme.text.body_strong)
                .text_color(theme.colors.text_primary)
                .child(m.author),
        )
        .child(
            div()
                .type_style(&theme.text.caption)
                .text_color(theme.colors.text_muted)
                .child(m.time),
        );
    let element = element
        .pt(theme.space.message_y)
        .gap(theme.space.avatar_gap)
        .child(avatar(m.author, theme))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(header)
                .child(body),
        );
    Row::new(label, element).space_before(theme.space.message_group)
}

/// A message avatar: the author's hue, rounded by `corner-avatar`, with their initials.
fn avatar(name: &str, theme: &Theme) -> Div {
    let size = theme.size.avatar_message;
    div()
        .flex_none()
        .size(size)
        .rounded(theme.corner.avatar.radius(size))
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center()
        .bg(hue(name, theme))
        .text_color(theme.colors.text_on_avatar)
        .type_style(&theme.initials_style(size))
        .child(initials(name))
}

/// One of the six avatar hues, fixed per name.
fn hue(name: &str, theme: &Theme) -> Hsla {
    let c = &theme.colors;
    let hues = [
        c.avatar_1, c.avatar_2, c.avatar_3, c.avatar_4, c.avatar_5, c.avatar_6,
    ];
    let sum: usize = name.bytes().map(usize::from).sum();
    hues[sum % hues.len()]
}

/// The first letters of the first two words ("Mei Chen" → "MC").
fn initials(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .collect()
}
