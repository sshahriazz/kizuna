//! The quick switcher's rows as the kit draws them (docs/04 §9.9 "Quick switcher"): line rows
//! under their groups' labels, in one list box. A channel leads with its kind's glyph, a DM or
//! someone found with their face; the workspace (or "@mei", "3 people") is the detail; the
//! unread dot or the mention count at the end. Each is an option of the list box, heard as the
//! model's whole sentence; the keyboard's place is the current option.

use std::rc::Rc;

use gpui::{App, InteractiveElement as _, IntoElement, ParentElement as _, Role, Styled as _};
use kizuna_client_view::search::{Lead, SwitcherModel, SwitcherRow, words};
use kizuna_ui_kit::avatar::{AvatarSize, Ground, Person, avatar};
use kizuna_ui_kit::heading::{SectionKind, section};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{ChannelKind, ListItem, RowKind, RowRole, list_item};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::status::inline_empty;

/// What opening row `index` does.
pub type OnChoose = Rc<dyn Fn(usize, &mut App)>;

/// Row `index`, `current` if it is the keyboard's place.
fn row(r: &SwitcherRow, index: usize, current: bool, choose: &OnChoose) -> ListItem {
    let choose = Rc::clone(choose);
    let item = list_item(("switcher-row", index), r.label.clone())
        .kind(RowKind::Line)
        .role(RowRole::Option)
        .detail(r.detail.clone())
        .unread(r.unread)
        .mentions(r.mentions)
        .current(current)
        .accessible_name(r.a11y_label.clone())
        .on_click(move |_, _, cx| choose(index, cx));
    match &r.lead {
        Lead::Channel { forum, private } => {
            let kind = if *forum {
                ChannelKind::Forum
            } else {
                ChannelKind::Text
            };
            item.channel(kind, *private)
        }
        Lead::Face { person, name } => item.leading(face(index, &person.to_string(), name)),
        Lead::Group {
            person: Some(person),
            name,
        } => item.leading(face(index, &person.to_string(), name)),
        Lead::Group { person: None, .. } => item.icon(Icon::Users),
    }
}

/// A row's face at `size-avatar-20`, on the overlay's ground.
fn face(index: usize, id: &str, name: &str) -> impl IntoElement {
    let person = Person::new(id, name.to_owned());
    avatar(("switcher-face", index), &person)
        .avatar_size(AvatarSize::S20)
        .on(Ground::Overlay)
        .in_row()
        .decorative()
}

/// The results: each group under its label, in one list box; or the line saying nothing
/// matched.
pub fn rows(
    model: &SwitcherModel,
    current: usize,
    theme: &Theme,
    choose: impl Fn(usize, &mut App) + 'static,
) -> AnyElement {
    let choose: OnChoose = Rc::new(choose);
    let mut index = 0;
    let groups: Vec<AnyElement> = model
        .groups
        .iter()
        .enumerate()
        .map(|(g, group)| {
            let rows: Vec<ListItem> = group
                .rows
                .iter()
                .map(|r| {
                    let item = row(r, index, index == current, &choose);
                    index += 1;
                    item
                })
                .collect();
            section(("switcher-group", g), group.heading)
                .kind(SectionKind::Label)
                .over_rows()
                .children(rows)
                .into_any_element()
        })
        .collect();
    let list = div()
        .id("switcher-results")
        .role(Role::ListBox)
        .aria_label(SharedString::new_static(words::SWITCHER_RESULTS))
        .flex()
        .flex_col()
        .children(groups);
    match &model.empty {
        Some(empty) => div()
            .flex()
            .flex_col()
            .child(list)
            .child(inline_empty("switcher-empty", empty.clone(), theme))
            .into_any_element(),
        None => list.into_any_element(),
    }
}
