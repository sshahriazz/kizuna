//! The sidebar's rows, drawn from its models: the Inbox, Threads and Saved shortcuts, the
//! channel tree (sections, categories and channels, docs/04 §9.5 "Sidebar" and §11.3 "Tree") with the Direct
//! messages section after them (its rows are the DM feature's), the list's note (loading, a
//! failure with Retry, empty). The head is `kizuna_feature_workspaces::SidebarHead` (S12); the
//! account strip is `kizuna_feature_people::AccountStrip` (S11).

use gpui::{Context, Entity, FocusHandle};
use kizuna_client_view::Glyph;
use kizuna_client_view::channel_list::{CategoryRow, ChannelRow, Group, Note};
use kizuna_client_view::workspaces::menu::CREATE_CHANNEL;
use kizuna_ui_kit::button::{ButtonStyle, button, icon_button};
use kizuna_ui_kit::icon::{Icon, IconMoment};
use kizuna_ui_kit::list_item::{ChannelKind, RowRole, nav_item, section_header};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::press::{Politeness, live};
use kizuna_ui_kit::text::{muted, toned};

use super::nav::Place;
use super::sidebar::Sidebar;
use super::tone;

/// The kit's glyph for a channel's.
const fn kind_of(glyph: Glyph) -> ChannelKind {
    match glyph {
        Glyph::ForumChannel => ChannelKind::Forum,
        _ => ChannelKind::Text,
    }
}

/// The Direct messages section's name (the DM models' region).
pub const DMS: &str = kizuna_client_view::dms::REGION;

/// A shortcut to a place that isn't a channel (Inbox, Threads, Saved, Browse channels), the
/// tree's first items, with its count when
/// there is one above zero (the Inbox's unread notifications, the followed threads with new
/// replies); `moment` is its icon where that moves by itself (the Inbox's tray).
pub fn shortcut(
    (place, glyph, moment): (Place, Icon, Option<Entity<IconMoment>>),
    selected: bool,
    count: Option<u32>,
    focus: &FocusHandle,
    cx: &mut Context<Sidebar>,
) -> AnyElement {
    let item = nav_item(
        SharedString::from(format!("shortcut-{}", place.title())),
        place.title(),
    );
    let item = match count {
        // Threads with new replies also take the unread weight (§9.5, G56).
        Some(n) if n > 0 => item.count(n).unread(place == Place::Threads),
        _ => item,
    };
    // A tree item at level 1, as in v1: the sidebar's rows are one virtual tree (G146).
    let item = match moment {
        Some(moment) => item.moment(moment),
        None => item.icon(glyph),
    };
    item.role(RowRole::TreeItem)
        .level(1)
        .selected(selected)
        .focusable(focus)
        .on_click(cx.listener(move |sidebar, _, _, cx| sidebar.open(place, cx)))
        .into_any_element()
}

/// A section's header in the tree: a category's collapses or expands when pressed (synced),
/// and its + (on hover and focus, when the person may create channels) starts Create channel
/// in it; the person's sections (Starred, their own) stay open.
pub fn category(
    row: &CategoryRow,
    index: usize,
    may_create: bool,
    focus: &FocusHandle,
    cx: &mut Context<Sidebar>,
) -> AnyElement {
    let header = section_header(("sidebar-category", index), row.label.clone())
        .tree_item(1)
        .collapsed(row.collapsed)
        .focusable(focus);
    match row.group {
        Group::Category(category) => {
            let header = if may_create {
                header.add_button(
                    icon_button(
                        ("sidebar-category-create", index),
                        Icon::Plus,
                        CREATE_CHANNEL,
                    )
                    .on_click(cx.listener(move |sidebar, _, window, cx| {
                        cx.stop_propagation();
                        sidebar.create_in(category, window, cx);
                    })),
                )
            } else {
                header
            };
            header
                .on_click(cx.listener(move |sidebar, _, _, cx| sidebar.fold(index, cx)))
                .into_any_element()
        }
        _ => header.into_any_element(),
    }
}

/// A channel in the tree, under its category (level 2) or on its own (level 1).
pub fn channel(
    row: &ChannelRow,
    index: usize,
    selected: bool,
    focus: &FocusHandle,
    cx: &mut Context<Sidebar>,
) -> AnyElement {
    let id = row.id;
    nav_item(("sidebar-channel", index), row.label.clone())
        .role(RowRole::TreeItem)
        .level(if row.indented { 2 } else { 1 })
        .channel(kind_of(row.glyph), row.private)
        .unread(row.unread)
        .mentions(row.mentions)
        .muted(row.muted)
        .selected(selected)
        .focusable(focus)
        .on_click(cx.listener(move |sidebar, _, _, cx| {
            sidebar.open(Place::Channel(id), cx);
        }))
        .into_any_element()
}

/// The Direct messages section's header, after the categories (§9.5 "Sections"): a tree item
/// in the sidebar's list, its + (on hover and focus) starting a new message (⌘N).
pub fn dm_header(focus: &FocusHandle) -> AnyElement {
    let new_message = kizuna_client_view::dms::NEW_MESSAGE;
    section_header("sidebar-dms", DMS)
        .tree_item(1)
        .focusable(focus)
        .add_button(
            icon_button("sidebar-new-message", Icon::Plus, new_message)
                .shortcut(kizuna_feature_dms::names::NEW_MESSAGE)
                .on_click(|_, window, cx| {
                    window.dispatch_action(Box::new(kizuna_feature_dms::NewMessage), cx);
                }),
        )
        .into_any_element()
}

/// Which list a note is about: the channels', or the DMs'.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteOf {
    Channels,
    Dms,
}

/// Loading, a failure (with Try again) or an empty list, where the rows would be. The DMs'
/// is said as it changes.
pub fn note(note: &Note, of: NoteOf, retry: &FocusHandle, cx: &mut Context<Sidebar>) -> AnyElement {
    let s = cx.theme().space;
    let words = match tone(note.tone) {
        Tone::Neutral => muted(note.text.clone()),
        toned_as => toned(toned_as, note.text.clone()),
    };
    let (id, button_id) = match of {
        NoteOf::Channels => ("sidebar-note", "sidebar-retry"),
        NoteOf::Dms => ("sidebar-dm-note", "sidebar-dm-retry"),
    };
    let shown = div()
        .id(id)
        .role(Role::Status)
        .aria_label(SharedString::from(note.text.clone()))
        .flex()
        .flex_col()
        .gap(s.s2)
        .px(s.sidebar_inset)
        .py(s.s2)
        .child(words)
        .children(note.detail.clone().map(muted))
        .children(note.retry.then(|| {
            button(button_id, "Try again")
                .variant(ButtonStyle::Secondary)
                .focusable(retry)
                .on_click(cx.listener(move |sidebar, _, _, cx| match of {
                    NoteOf::Channels => sidebar.retry(cx),
                    NoteOf::Dms => sidebar.retry_dms(cx),
                }))
        }));
    match of {
        NoteOf::Channels => shown.into_any_element(),
        NoteOf::Dms => live(shown, Politeness::Polite).into_any_element(),
    }
}
