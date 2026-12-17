//! A thread's card in the inbox (the sample's; docs/04 §9.8 "Card": a thread in the threads
//! inbox is one): where it is, with the unread dot when it has new replies; who started it and
//! when; its first words on one line; who replied and "12 replies · last 3 min ago". A list
//! item at its place in the list, holding the card, a button named by the whole of it (the
//! dot is decoration: the name ends in "unread").

use gpui::{AnyElement, App, ClickEvent, FocusHandle, SharedString, Window};
use kizuna_client_view::channel::Face;
use kizuna_client_view::threads::ThreadCard;
use kizuna_ui_kit::avatar::{AvatarSize, Person, avatar, avatar_stack};
use kizuna_ui_kit::card::card;
use kizuna_ui_kit::list_item::unread_dot;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::text::{TextRole, caption, secondary, strong, text};

/// The kit's person for a face.
fn person(face: &Face) -> Person {
    let person = Person::new(&face.id.to_string(), face.name.clone());
    if face.you { person.you() } else { person }
}

/// Card `i` of `total` in the list, taking focus through `handle`; pressing it (a click,
/// Enter, Space) runs `on_open`.
pub fn item(
    i: usize,
    total: usize,
    thread: &ThreadCard,
    handle: &FocusHandle,
    on_open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let s = &theme.space;
    let id = |part: &str| SharedString::from(format!("thread-{i}-{part}"));

    let place = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(s.s2)
        .child(
            div()
                .min_w_0()
                .child(text(TextRole::Place, thread.place.clone()).truncate()),
        )
        .children(thread.unread.then(unread_dot));

    let author = thread.author.as_ref().map(|face| {
        div()
            .flex()
            .items_center()
            .gap(s.s2)
            .min_w_0()
            .child(
                avatar(id("avatar"), &person(face))
                    .avatar_size(AvatarSize::S24)
                    .decorative(),
            )
            .child(div().min_w_0().child(strong(face.name.clone()).truncate()))
            .child(div().flex_none().child(caption(thread.time.clone())))
    });

    let faces: Vec<Person> = thread.faces.iter().map(person).collect();
    let summary = div()
        .flex()
        .items_center()
        .gap(s.s2)
        .min_w_0()
        .children((!faces.is_empty()).then(|| avatar_stack(id("faces"), &faces, thread.repliers)))
        .child(
            div()
                .min_w_0()
                .child(text(TextRole::Thread, thread.summary.clone()).truncate()),
        );

    let pressable = card(id("card"), thread.a11y_label.clone())
        .focusable(handle)
        .on_click(on_open)
        .child(place)
        .children(author)
        .child(
            div()
                .min_w_0()
                .child(secondary(thread.text.clone()).truncate()),
        )
        .child(summary);

    div()
        .id(id("item"))
        .role(Role::ListItem)
        .aria_position_in_set(i + 1)
        .aria_size_of_set(total)
        .w_full()
        .max_w(theme.layout.reading_max)
        .child(pressable)
        .into_any_element()
}
