//! The sidebar's rows, drawn from its models: the workspace's name, the Inbox and Threads
//! shortcuts, the channel tree (categories and channels, docs/04 §9.5 "Sidebar" and §11.3
//! "Tree") with the Direct messages section after them (its rows are the DM feature's), the
//! list's note (loading, a failure with Retry, empty), and the account strip.
//!
//! What the sample shows and the server can't do yet is shown, disabled, saying why (§9.8):
//! the workspace menu, your presence and status (S11).
//!
//! **Not in docs/04 yet**: the account strip's Sign out button (`logout`), so every platform
//! can sign out with a channel open until the presence picker (§9.9, S11) holds "Sign out".

use gpui::{Context, FocusHandle};
use kizuna_client_view::Glyph;
use kizuna_client_view::channel_list::{CategoryRow, ChannelRow, Note};
use kizuna_ui_kit::avatar::{AvatarSize, Person, Presence, avatar_button};
use kizuna_ui_kit::button::{ButtonStyle, Popup, button, icon_button};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{ChannelKind, RowRole, nav_item, section_header};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::press::{Politeness, live};
use kizuna_ui_kit::shell::pane_header;
use kizuna_ui_kit::text::{self, Emphasis, muted, toned};

use super::nav::Place;
use super::sidebar::Sidebar;
use super::tone;
use crate::menus::SignOut;

/// The kit's glyph for a channel's.
const fn kind_of(glyph: Glyph) -> ChannelKind {
    match glyph {
        Glyph::ForumChannel => ChannelKind::Forum,
        _ => ChannelKind::Text,
    }
}

/// The Direct messages section's name (the DM models' region).
pub const DMS: &str = kizuna_client_view::dms::REGION;
/// Why the workspace menu is disabled.
const MENU_SOON: &str = "The workspace menu is coming soon.";
/// Why your avatar (the presence picker) is disabled, and the status line until then.
const PRESENCE_SOON: &str = "Your presence and status are coming soon.";
const STATUS_SOON: &str = "Status coming soon";
/// The account strip's Sign out button's name.
const SIGN_OUT: &str = "Sign out";

/// The sidebar's head, as tall as the pane header (docs/04 §9.5 "Sidebar"): the workspace's
/// name as its heading, in `title`, then the chevron the workspace menu opens from (S12): a
/// menu button, disabled, saying why. Empty, it keeps its height.
pub fn head(name: Option<&str>, cx: &App) -> AnyElement {
    match name {
        Some(name) => pane_header("sidebar-workspace", name.to_owned(), 2)
            .child(
                icon_button("sidebar-workspace-menu", Icon::Chevron, "Workspace menu")
                    .popup(Popup::Menu)
                    .disabled(true)
                    .reason(MENU_SOON),
            )
            .into_any_element(),
        None => {
            let theme = cx.theme();
            div()
                .flex_none()
                .h(theme.layout.header)
                .border_b(theme.line.divider)
                .border_color(theme.colors.border_subtle)
                .into_any_element()
        }
    }
}

/// A shortcut to a place that isn't a channel (Inbox, Threads), with its count when there is
/// one above zero (the Inbox's unread notifications).
pub fn shortcut(
    place: Place,
    glyph: Icon,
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
        Some(n) if n > 0 => item.count(n),
        _ => item,
    };
    item.icon(glyph)
        .selected(selected)
        .focusable(focus)
        .on_click(cx.listener(move |sidebar, _, _, cx| sidebar.open(place, cx)))
        .into_any_element()
}

/// A category's header in the tree (shown expanded: collapsing comes with the preference).
pub fn category(row: &CategoryRow, index: usize, focus: &FocusHandle) -> AnyElement {
    section_header(("sidebar-category", index), row.label.clone())
        .tree_item(1)
        .focusable(focus)
        .into_any_element()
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

/// Who is signed in, at the sidebar's foot (§9.5 "Account strip"): your avatar with your
/// presence, which opens the presence picker (S11; until then disabled, saying why), your
/// name over your status line, and Sign out (the app menu's `SignOut`, which the main window
/// handles), reached through `sign_out`.
pub fn account(id: &str, name: &str, sign_out: &FocusHandle, cx: &App) -> Div {
    let theme = cx.theme();
    let (c, s) = (&theme.colors, &theme.space);
    let person = Person::new(id, name.to_owned());
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(s.s2_5)
        .px(s.s3_5)
        .py(s.s2_5)
        .border_t(theme.line.divider)
        .border_color(c.border_subtle)
        .child(
            avatar_button("sidebar-account", &person)
                .avatar_size(AvatarSize::Row)
                .presence(Presence::Online)
                .popup(Popup::Menu)
                .disabled(true)
                .reason(PRESENCE_SOON),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(text::name(name.to_owned(), Emphasis::Normal))
                .child(muted(STATUS_SOON).truncate()),
        )
        .child(
            icon_button("sidebar-sign-out", Icon::Logout, SIGN_OUT)
                .focusable(sign_out)
                .on_click(|_, window, cx| window.dispatch_action(Box::new(SignOut), cx)),
        )
}
