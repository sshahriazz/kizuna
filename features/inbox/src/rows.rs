//! An inbox row as the kit draws it (docs/04 §9.4 "List item", tall): the kind's glyph (`at`,
//! `reply`, `add-reaction`, the filter chips' own), who did what where, their words under it,
//! how long ago and the unread dot at the end; heard as the model's whole sentence, an item of
//! the inbox's list (one Tab stop, roving focus: docs/04 §11.2).

use gpui::{App, ElementId, FocusHandle, WeakEntity, Window};
use kizuna_client_core::backend::NotificationKind;
use kizuna_client_view::inbox::InboxRow;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{ListItem, RowKind, RowRole, list_item};
use kizuna_ui_kit::prelude::*;

use crate::screen::InboxScreen;

/// The glyph of a kind (and of its filter chip).
#[must_use]
pub(crate) const fn glyph(kind: Option<NotificationKind>) -> Option<Icon> {
    match kind {
        None => None,
        Some(NotificationKind::Mention) => Some(Icon::At),
        Some(NotificationKind::Reply) => Some(Icon::Reply),
        Some(NotificationKind::Reaction) => Some(Icon::AddReaction),
    }
}

/// Row `index` of the list, drawn from `row`, taking focus through `focus`; pressing it (or
/// Enter on it) opens it.
pub(crate) fn row(
    row: &InboxRow,
    index: usize,
    focus: &FocusHandle,
    screen: WeakEntity<InboxScreen>,
) -> ListItem {
    let id = ElementId::Name(format!("inbox-row-{}", row.id).into());
    let item = list_item(id, row.label.clone())
        .kind(RowKind::Tall)
        .role(RowRole::Item)
        .detail(row.detail.clone())
        .time(row.time.clone())
        .unread(row.unread)
        .accessible_name(row.a11y_label.clone())
        .focusable(focus)
        .on_click(move |_, _: &mut Window, cx: &mut App| {
            let _ = screen.update(cx, |screen, cx| screen.open(index, cx));
        });
    match glyph(Some(row.kind)) {
        Some(icon) => item.icon(icon),
        None => item,
    }
}
