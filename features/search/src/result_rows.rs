//! The search overlay's results as the kit draws them (docs/04 §9.9 "Search overlay"): one
//! list box; each channel's results in a group under its heading row (`hash`, `forum` or
//! `lock` and the channel in `label`, how many results and the day in `caption` `text-muted`;
//! a DM's with its name), each result a tall row: the author's face at `size-avatar-20` and name, the time at
//! the end, the excerpt under them with the matched words marked. The keyboard's place is the
//! current option, heard as the model's sentence.

use std::rc::Rc;

use gpui::{App, InteractiveElement as _, IntoElement, ParentElement as _, Role, Styled as _};
use kizuna_client_view::channel::Face;
use kizuna_client_view::search::{Place, ResultHeading, ResultRow, SearchModel, SearchRow, words};
use kizuna_ui_kit::avatar::{AvatarSize, Ground, Person, avatar};
use kizuna_ui_kit::heading::{SectionKind, section};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{ListItem, RowKind, RowRole, list_item};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::scroll::IntoView;

/// What opening result `index` does.
pub type OnOpen = Rc<dyn Fn(usize, &mut App)>;

/// The kit's person for a face.
fn person(face: &Face) -> Person {
    let person = Person::new(&face.id.to_string(), face.name.clone());
    if face.you { person.you() } else { person }
}

/// A channel's group: its glyph, its name and the day of its first result over its rows.
fn group(h: &ResultHeading, at: usize, rows: Vec<Div>) -> AnyElement {
    let glyph = match h.place {
        Place::Channel { forum: true, .. } => Icon::Forum,
        Place::Channel { private: true, .. } => Icon::Lock,
        Place::Channel { .. } => Icon::Hash,
        Place::Dm => Icon::At,
    };
    section(("search-group", at), h.label.clone())
        .kind(SectionKind::Place)
        .glyph(glyph)
        .about(format!("{} · {}", words::count(h.count), h.date))
        .accessible_name(h.a11y_label.clone())
        .over_rows()
        .children(rows)
        .into_any_element()
}

/// Result `index`, `current` if it is the keyboard's place.
fn result(r: &ResultRow, index: usize, current: bool, open: &OnOpen) -> ListItem {
    let open = Rc::clone(open);
    let face = avatar(("search-face", index), &person(&r.author))
        .avatar_size(AvatarSize::S20)
        .on(Ground::Overlay)
        .in_row()
        .decorative();
    list_item(("search-result", index), r.author.name.clone())
        .kind(RowKind::Tall)
        .role(RowRole::Option)
        .leading(face)
        .time(r.time.clone())
        .excerpt(r.snippet.clone(), r.marks.clone())
        .current(current)
        .accessible_name(r.a11y_label.clone())
        .on_click(move |_, _, cx| open(index, cx))
}

/// The results in one list box, each channel's in a group named by its heading; the one at
/// `current` is kept in sight through `into_view`.
pub fn results(
    model: &SearchModel,
    current: usize,
    into_view: &IntoView,
    open: impl Fn(usize, &mut App) + 'static,
) -> AnyElement {
    let open: OnOpen = Rc::new(open);
    let mut groups: Vec<AnyElement> = Vec::new();
    let mut group: Option<(&ResultHeading, usize, Vec<Div>)> = None;
    let mut index = 0;
    for (at, row) in model.rows.iter().enumerate() {
        match row {
            SearchRow::Heading(h) => {
                if let Some((h, at, rows)) = group.take() {
                    groups.push(self::group(h, at, rows));
                }
                group = Some((h, at, Vec::new()));
            }
            SearchRow::Result(r) => {
                let here = index == current;
                let item = into_view.row(here, result(r, index, here, &open));
                index += 1;
                match group.as_mut() {
                    Some((_, _, rows)) => rows.push(item),
                    None => groups.push(item.into_any_element()),
                }
            }
        }
    }
    if let Some((h, at, rows)) = group {
        groups.push(self::group(h, at, rows));
    }
    div()
        .id("search-results")
        .role(Role::ListBox)
        .aria_label(SharedString::new_static(words::RESULTS))
        .flex()
        .flex_col()
        .children(groups)
        .into_any_element()
}
