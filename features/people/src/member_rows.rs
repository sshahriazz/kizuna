//! The member list's rows (docs/04 §9.4 "List item", Line kind; §9.7 Presence; the sample's
//! member list): a group's heading in `caption` `text-muted` (heard as a heading, level 3), a
//! member as an avatar at `size-avatar-row` with their presence, their name (dimmed offline),
//! "(you)", an Owner tag and their status; "Loading more members…" at the end while more come.
//! Every row is `size-row-line` tall, so the list scrolls a fixed height a row.

use gpui::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, Styled as _, div,
};
use kizuna_client_view::people::{MemberItem, MemberRow, words as w};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::avatar::{AvatarSize, Ground, Person, avatar};
use kizuna_ui_kit::badge::tag;
use kizuna_ui_kit::list_item::{RowKind, RowRole, list_item};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::text::{caption, muted};

use crate::presence;

/// What pressing a member's row does.
pub type OnMember = std::rc::Rc<dyn Fn(usize, &ClickEvent, &mut gpui::Window, &mut App)>;

/// Row `index` of the list, drawn; `current` is the keyboard's (focus stays on the list).
pub fn row(
    index: usize,
    row: Option<&MemberRow>,
    current: bool,
    tracked: Option<AnyElement>,
    on_member: &OnMember,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let line = div()
        .h(theme.size.row_line)
        .w_full()
        .relative()
        .children(tracked);
    match row {
        Some(MemberRow::Heading { label, .. }) => line
            .id(("member-heading", index))
            .flex()
            .items_end()
            .px(theme.space.row_x)
            .pb(theme.space.s1)
            .role(Role::Heading)
            .aria_level(3)
            .aria_label(SharedString::from(label.clone()))
            .child(caption(label.clone()))
            .into_any_element(),
        Some(MemberRow::More) => line
            .id(("member-more", index))
            .flex()
            .items_center()
            .px(theme.space.row_x)
            .child(muted(w::LOADING_MORE).readable("member-more-text"))
            .into_any_element(),
        Some(MemberRow::Member(m)) => line
            .id(("member-line", index))
            .child(member(index, m, current, on_member))
            .into_any_element(),
        // Outside the model's window for a moment: blank, at the row's height.
        None => line.id(("member-blank", index)).into_any_element(),
    }
}

/// A member's row.
fn member(index: usize, m: &MemberItem, current: bool, on_member: &OnMember) -> impl IntoElement {
    let mut who = Person::new(&m.person.to_string(), m.name.clone());
    if m.you {
        who = who.you();
    }
    let picture = avatar(ElementId::Name("member-avatar".into()), &who)
        .avatar_size(AvatarSize::Row)
        .presence(presence(m.presence))
        .on(Ground::App)
        .in_row()
        .decorative();
    let label = if m.you {
        format!("{} ({})", m.name, w::YOU)
    } else {
        m.name.clone()
    };
    let on_member = on_member.clone();
    let mut item = list_item(("member", index), label)
        .kind(RowKind::Line)
        .role(RowRole::Item)
        .leading(picture)
        .dimmed(m.dimmed)
        .current(current)
        .accessible_name(m.a11y.clone())
        .on_click(move |event, window, cx| on_member(index, event, window, cx));
    if !m.status.is_empty() {
        item = item.detail(m.status.clone());
    }
    if m.owner {
        item = item.end(tag("member-owner", w::OWNER).decorative());
    }
    item
}
