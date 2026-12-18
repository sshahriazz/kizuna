//! A post's card in the grid (docs/04 §9.8 "A forum post card"; the sample's grid): `pin` and
//! "Pinned" when pinned, the title, the first words clamped to two lines, the tags, then who
//! started it and "👍 14 · 12 replies · 3 h ago". A list item at its place in the list, holding
//! the card, a button named by the whole of it.

use gpui::{AnyElement, App, ClickEvent, FocusHandle, SharedString, Window, relative};
use kizuna_client_view::channel::Face;
use kizuna_client_view::forum::{PostCard, words};
use kizuna_ui_kit::avatar::{AvatarSize, Person, avatar};
use kizuna_ui_kit::badge::tag;
use kizuna_ui_kit::card::card;
use kizuna_ui_kit::icon::{Icon, IconColor, IconSize, icon};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::text::{caption, secondary, strong};

/// The kit's person for a face.
fn person(face: &Face) -> Person {
    let person = Person::new(&face.id.to_string(), face.name.clone());
    if face.you { person.you() } else { person }
}

/// Card `i` of `total`, `columns` to a row, taking focus through `handle`; pressing it (a
/// click, Enter, Space) runs `on_open`.
pub fn item(
    i: usize,
    total: usize,
    columns: usize,
    post: &PostCard,
    handle: &FocusHandle,
    on_open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let s = &theme.space;
    let id = |part: &str| SharedString::from(format!("post-{i}-{part}"));

    let pinned = post.pinned.then(|| {
        div()
            .flex()
            .items_center()
            .gap(s.s1)
            .child(
                icon(Icon::Pin)
                    .active(true)
                    .icon_size(IconSize::Sm)
                    .color(IconColor::Muted),
            )
            .child(caption(words::PINNED))
    });

    let tags = (!post.tags.is_empty()).then(|| {
        div()
            .flex()
            .flex_wrap()
            .gap(s.s1)
            .children(post.tags.iter().enumerate().map(|(t, chip)| {
                let mark = tag(id(&format!("tag-{t}")), chip.name.clone());
                if chip.emoji.is_empty() {
                    mark
                } else {
                    mark.emoji(chip.emoji.clone())
                }
            }))
    });

    let author = post.author.as_ref().map(|face| {
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(s.s1_5)
            .child(
                avatar(id("avatar"), &person(face))
                    .avatar_size(AvatarSize::S20)
                    .decorative(),
            )
            .child(div().min_w_0().child(caption(face.name.clone()).truncate()))
    });
    let footer = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(s.s3)
        .children(author)
        .child(div().flex_none().child(caption(post.meta.clone())));

    let pressable = card(id("card"), post.a11y_label.clone())
        .focusable(handle)
        .on_click(on_open)
        .children(pinned)
        .child(div().min_w_0().child(strong(post.title.clone()).clamp(2)))
        .child(
            div()
                .min_w_0()
                .child(secondary(post.excerpt.clone()).clamp(2)),
        )
        .children(tags)
        .child(footer);

    // Its share of the row, at most its share of the reading width (the rows are centred),
    // its gutter half the gap on each side.
    let columns = f32::from(u16::try_from(columns.max(1)).unwrap_or(1));
    div()
        .id(id("item"))
        .role(Role::ListItem)
        .aria_position_in_set(i + 1)
        .aria_size_of_set(total)
        .w(relative(1.0 / columns))
        .max_w(theme.layout.reading_max / columns)
        .p(s.s1)
        .flex()
        .child(div().w_full().child(pressable))
        .into_any_element()
}
