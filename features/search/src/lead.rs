//! What leads a row of the switcher or of a filter's picker: a channel's kind glyph, a person's
//! face, or a group's.

use gpui::IntoElement;
use kizuna_client_view::search::Lead;
use kizuna_ui_kit::avatar::{AvatarSize, Ground, Person, avatar};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{ChannelKind, ListItem};

/// `item` led by `lead`; its face's id is `id` and `index`.
pub(crate) fn on(item: ListItem, id: &'static str, index: usize, lead: &Lead) -> ListItem {
    match lead {
        Lead::Channel { forum, private } => {
            let kind = if *forum {
                ChannelKind::Forum
            } else {
                ChannelKind::Text
            };
            item.channel(kind, *private)
        }
        Lead::Face { person, name }
        | Lead::Group {
            person: Some(person),
            name,
        } => item.leading(face(id, index, &person.to_string(), name)),
        Lead::Group { person: None, .. } => item.icon(Icon::Users),
    }
}

/// A row's face at `size-avatar-20`, on the overlay's ground.
fn face(id: &'static str, index: usize, who: &str, name: &str) -> impl IntoElement {
    avatar((id, index), &Person::new(who, name.to_owned()))
        .avatar_size(AvatarSize::S20)
        .on(Ground::Overlay)
        .in_row()
        .decorative()
}
