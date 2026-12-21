//! A DM's row, drawn from its model row: the sidebar's tree item (docs/04 §9.5 "DM rows": the
//! person's avatar at `size-avatar-row` with presence, its ring taking the row's fill; a group
//! shows a stack of two faces) and the DM list's line row (the same, with the newest message
//! as its detail, §9.4 "Line").
//!
//! Each row's name is the model's, composed already ("Mei Chen, away, 2 mentions"), so a row
//! composes nothing as it draws; the faces are decorative beside it.

use gpui::{AnyElement, ElementId, FocusHandle, IntoElement as _, div};
use kizuna_client_view::dms::{DmFace, DmPresence, DmRow};
use kizuna_ui_kit::avatar::{AvatarSize, Ground, Person, Presence, avatar, avatar_stack};
use kizuna_ui_kit::list_item::{ListItem, RowKind, RowRole, list_item, nav_item};
use kizuna_ui_kit::prelude::*;

/// The kit's presence for a DM's.
#[must_use]
pub const fn presence(presence: DmPresence) -> Presence {
    match presence {
        DmPresence::Online => Presence::Online,
        DmPresence::Idle => Presence::Idle,
        DmPresence::DoNotDisturb => Presence::DoNotDisturb,
        DmPresence::Offline => Presence::Offline,
    }
}

/// `face` as the kit draws people (their initials and hue, worked out from the id).
#[must_use]
pub fn person(face: &DmFace) -> Person {
    Person::new(&face.id.to_string(), face.name.clone())
}

/// What leads a DM's row, on `ground`: the person with their presence, or a stack of a group's
/// faces (only those the row shows: no "+N" beside it).
#[must_use]
pub fn faces(
    id: impl Into<ElementId>,
    faces: &[DmFace],
    group: bool,
    with: Option<DmPresence>,
    ground: Ground,
) -> AnyElement {
    if group {
        let people: Vec<Person> = faces.iter().map(person).collect();
        return avatar_stack(id, people.iter(), people.len())
            .avatar_size(AvatarSize::Row)
            .on(ground)
            .into_any_element();
    }
    let Some(face) = faces.first() else {
        // A DM with nobody left in it: keeps the avatar's room.
        return div().into_any_element();
    };
    let mut face = avatar(id, &person(face))
        .avatar_size(AvatarSize::Row)
        .on(ground)
        .in_row()
        .decorative();
    if let Some(with) = with {
        face = face.presence(presence(with));
    }
    face.into_any_element()
}

/// The element id `prefix` gives `row`'s DM, so it follows the DM as the rows reorder.
fn keyed(prefix: &str, row: &DmRow) -> ElementId {
    ElementId::Name(format!("{prefix}-{}", row.channel).into())
}

/// `row` as the sidebar's tree item (level 2, under "Direct messages"), with its roving
/// `focus`. The caller says what a press does.
#[must_use]
pub fn sidebar_row(row: &DmRow, selected: bool, focus: &FocusHandle) -> ListItem {
    let ground = if selected {
        Ground::Selected
    } else {
        Ground::Sidebar
    };
    nav_item(keyed("sidebar-dm", row), row.label.clone())
        .role(RowRole::TreeItem)
        .level(2)
        .leading(faces(
            keyed("sidebar-dm-face", row),
            &row.faces,
            row.group,
            row.presence,
            ground,
        ))
        .unread(row.unread)
        .mentions(row.mentions)
        .muted(row.muted)
        .dimmed(row.dimmed)
        .accessible_name(row.a11y_label.clone())
        .selected(selected)
        .focusable(focus)
}

/// `row` as the DM list's line row (an option of its list box), with its roving `focus`. The
/// caller says what a press does.
#[must_use]
pub fn line_row(row: &DmRow, focus: &FocusHandle) -> ListItem {
    let ground = if row.selected {
        Ground::Selected
    } else {
        Ground::App
    };
    let mut item = list_item(keyed("dm-row", row), row.label.clone())
        .kind(RowKind::Line)
        .role(RowRole::Option)
        .leading(faces(
            keyed("dm-row-face", row),
            &row.faces,
            row.group,
            row.presence,
            ground,
        ))
        .unread(row.unread)
        .mentions(row.mentions)
        .muted(row.muted)
        .dimmed(row.dimmed)
        .accessible_name(row.a11y_line.clone())
        .selected(row.selected)
        .focusable(focus);
    if !row.preview.is_empty() {
        item = item.detail(row.preview.clone());
    }
    item
}
