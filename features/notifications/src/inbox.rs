//! The Inbox (§6.3 "Notifications", the main pane): mentions of you,
//! replies to you and in threads you're in, and reactions to your messages,
//! newest first. Each says who, what (their words; for a reaction, the
//! emoji and your message), where (a channel, a DM or a thread) and when,
//! with a dot while unread.
//!
//! **Keys.** "Preview a notification", "Mark all read", then the tabs (All,
//! Mentions, Replies, Reactions with their unread counts: one tab stop,
//! ← → Home End, the tab follows focus), then the list (one tab stop: ↑ ↓
//! Home End, typing a name jumps to it). Enter opens the item where it
//! happened and marks it read; M marks it read or unread.

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::avatar::{avatar, unread_dot};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::choice::{tab_panel, tabs};
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::screen::{self, ScreenState};
use kizuna_ui_kit::tokens::{layout, radius, space};
use kizuna_ui_kit::{ActiveTheme, FocusGlow, Theme, TypographyExt, typography};

use crate::{INBOX_LIST, ToggleRead};

/// Where a notification happened: what opening it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InboxTarget {
    /// A channel, at `message` if given.
    Channel {
        channel: &'static str,
        message: Option<u32>,
    },
    /// A direct conversation (its `mock::Dm` id).
    Dm(&'static str),
    /// The thread under message `root` of a channel.
    Thread { channel: &'static str, root: u32 },
}

impl InboxTarget {
    /// "#design", "Thread in #design", "Mei Chen".
    #[must_use]
    pub fn place(self) -> String {
        match self {
            Self::Channel { channel, .. } => format!("#{}", mock::channel_by_id(channel).name),
            Self::Thread { channel, .. } => {
                format!("Thread in #{}", mock::channel_by_id(channel).name)
            }
            Self::Dm(dm) => mock::dm_title(mock::dm_by_id(dm)),
        }
    }

    /// For screen readers: "in #design", "in a thread in #design", "in your
    /// DM with Mei Chen".
    #[must_use]
    pub fn where_label(self) -> String {
        match self {
            Self::Channel { channel, .. } => format!("in #{}", mock::channel_by_id(channel).name),
            Self::Thread { channel, .. } => {
                format!("in a thread in #{}", mock::channel_by_id(channel).name)
            }
            Self::Dm(dm) => format!("in your DM with {}", mock::dm_title(mock::dm_by_id(dm))),
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Channel { .. } => Icon::Hash,
            Self::Dm(_) => Icon::MessageSquare,
            Self::Thread { .. } => Icon::MessagesSquare,
        }
    }
}

/// What kind of notification it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InboxKind {
    /// Someone @mentioned you.
    Mention,
    /// Someone replied to you, or in a thread you're in.
    Reply,
    /// Someone reacted to your message with this emoji.
    Reaction(&'static str),
}

impl InboxKind {
    fn tab(self) -> InboxTab {
        match self {
            Self::Mention => InboxTab::Mentions,
            Self::Reply => InboxTab::Replies,
            Self::Reaction(_) => InboxTab::Reactions,
        }
    }

    /// "mentioned you", "replied", "reacted to your message".
    #[must_use]
    pub fn verb(self) -> &'static str {
        match self {
            Self::Mention => "mentioned you",
            Self::Reply => "replied",
            Self::Reaction(_) => "reacted to your message",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Mention => Icon::AtSign,
            Self::Reply => Icon::Reply,
            Self::Reaction(_) => Icon::SmilePlus,
        }
    }
}

/// One notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InboxItem {
    pub id: u32,
    pub kind: InboxKind,
    /// Who (a mock person's id).
    pub from: &'static str,
    /// Their words; for a reaction, your message.
    pub text: &'static str,
    pub target: InboxTarget,
    /// "4m", "Yesterday", "Mon".
    pub when: &'static str,
    pub unread: bool,
}

impl InboxItem {
    /// What a screen reader hears: "Mei Chen mentioned you in #design: @ada
    /// can you…, 4m, unread".
    #[must_use]
    pub fn label(&self) -> String {
        let who = mock::person_by_id(self.from).name;
        let what = match self.kind {
            InboxKind::Reaction(emoji) => format!("reacted {emoji} to your message"),
            other => other.verb().to_owned(),
        };
        let mut out = format!(
            "{who} {what} {}: {}, {}",
            self.target.where_label(),
            self.text,
            self.when
        );
        if self.unread {
            out.push_str(", unread");
        }
        out
    }
}

/// The Inbox's tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum InboxTab {
    #[default]
    All,
    Mentions,
    Replies,
    Reactions,
}

impl InboxTab {
    pub const ALL: [Self; 4] = [Self::All, Self::Mentions, Self::Replies, Self::Reactions];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Mentions => "Mentions",
            Self::Replies => "Replies",
            Self::Reactions => "Reactions",
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }

    fn holds(self, item: &InboxItem) -> bool {
        self == Self::All || item.kind.tab() == self
    }

    /// The empty state: icon, title, sentence.
    fn empty(self) -> (Icon, &'static str, &'static str) {
        match self {
            Self::All => (
                Icon::Inbox,
                "Nothing in your inbox",
                "Mentions, replies and reactions to your messages show here.",
            ),
            Self::Mentions => (
                Icon::AtSign,
                "No mentions yet",
                "When someone @mentions you, it shows here.",
            ),
            Self::Replies => (
                Icon::Reply,
                "No replies yet",
                "Replies to you and in threads you're in show here.",
            ),
            Self::Reactions => (
                Icon::SmilePlus,
                "No reactions yet",
                "When someone reacts to your message, it shows here.",
            ),
        }
    }
}

/// What the Inbox asks of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InboxEvent {
    /// Show where this happened (the item is read now).
    Open(InboxTarget),
    /// Show a sample OS notification ([`crate::OsNotification`]).
    PreviewNotification,
    /// The number of unread items changed (the sidebar's badge).
    Unread(u32),
}

pub struct Inbox {
    items: Vec<InboxItem>,
    tab: InboxTab,
    tabs: RovingList,
    /// Indexes into `items` under the tab, in order.
    shown: Vec<usize>,
    list: RovingList,
    scroll: ScrollHandle,
    preview: FocusHandle,
    mark_all: FocusHandle,
}

impl EventEmitter<InboxEvent> for Inbox {}

impl Focusable for Inbox {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        if self.list.is_empty() {
            self.tabs.handle(self.tabs.active())
        } else {
            self.list.handle(self.list.active())
        }
    }
}

impl Inbox {
    /// The Inbox with the mock notifications ([`crate::mock::ITEMS`]).
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with_items(crate::mock::ITEMS.to_vec(), window, cx)
    }

    /// The Inbox with these notifications (newest first).
    pub fn with_items(items: Vec<InboxItem>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let tab_labels = InboxTab::ALL
            .iter()
            .map(|t| SharedString::from(t.label()))
            .collect();
        let mut inbox = Self {
            items,
            tab: InboxTab::All,
            tabs: RovingList::new(tab_labels, false, cx),
            shown: Vec::new(),
            list: RovingList::new(Vec::new(), false, cx),
            scroll: ScrollHandle::new(),
            preview: cx.focus_handle().tab_stop(true),
            mark_all: cx.focus_handle().tab_stop(true),
        };
        inbox.rebuild(cx);
        inbox
    }

    /// Every notification, newest first.
    #[must_use]
    pub fn items(&self) -> &[InboxItem] {
        &self.items
    }

    /// The notifications under the current tab, in order.
    #[must_use]
    pub fn items_shown(&self) -> Vec<&InboxItem> {
        self.shown.iter().map(|&i| &self.items[i]).collect()
    }

    /// Unread notifications (all tabs).
    #[must_use]
    pub fn unread(&self) -> u32 {
        self.unread_in(InboxTab::All)
    }

    /// Unread notifications under `tab`.
    #[must_use]
    pub fn unread_in(&self, tab: InboxTab) -> u32 {
        let n = self
            .items
            .iter()
            .filter(|i| i.unread && tab.holds(i))
            .count();
        u32::try_from(n).unwrap_or(u32::MAX)
    }

    #[must_use]
    pub fn tab(&self) -> InboxTab {
        self.tab
    }

    /// The highlighted notification's id (the list's tab stop).
    #[must_use]
    pub fn active(&self) -> Option<u32> {
        self.shown
            .get(self.list.active())
            .map(|&i| self.items[i].id)
    }

    /// Shows `tab`'s notifications (from its first).
    pub fn select_tab(&mut self, tab: InboxTab, cx: &mut Context<Self>) {
        self.tabs.select(tab.index());
        if tab != self.tab {
            self.tab = tab;
            self.rebuild(cx);
        }
        cx.notify();
    }

    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let tab = self.tab;
        self.shown = (0..self.items.len())
            .filter(|&i| tab.holds(&self.items[i]))
            .collect();
        let labels = self
            .shown
            .iter()
            .map(|&i| SharedString::from(mock::person_by_id(self.items[i].from).name))
            .collect();
        self.list = RovingList::new(labels, false, cx);
        self.scroll.scroll_to_item(0);
    }

    fn set_unread(&mut self, ix: usize, unread: bool, cx: &mut Context<Self>) {
        if self.items[ix].unread != unread {
            self.items[ix].unread = unread;
            cx.emit(InboxEvent::Unread(self.unread()));
        }
        cx.notify();
    }

    /// Opens the `pos`th notification shown: where it happened, and it's
    /// read now.
    pub fn open(&mut self, pos: usize, cx: &mut Context<Self>) {
        let Some(&ix) = self.shown.get(pos) else {
            return;
        };
        self.list.select(pos);
        self.set_unread(ix, false, cx);
        cx.emit(InboxEvent::Open(self.items[ix].target));
    }

    /// Marks notification `id` read, or unread again.
    pub fn toggle_read(&mut self, id: u32, cx: &mut Context<Self>) {
        if let Some(ix) = self.items.iter().position(|i| i.id == id) {
            let unread = !self.items[ix].unread;
            self.set_unread(ix, unread, cx);
        }
    }

    /// Marks every notification about `target` read (its OS notification's
    /// "Mark as read").
    pub fn mark_read(&mut self, target: InboxTarget, cx: &mut Context<Self>) {
        for ix in 0..self.items.len() {
            if self.items[ix].target == target {
                self.set_unread(ix, false, cx);
            }
        }
    }

    pub fn mark_all_read(&mut self, cx: &mut Context<Self>) {
        for ix in 0..self.items.len() {
            self.set_unread(ix, false, cx);
        }
    }

    /// Focus to the list (or the tabs, with nothing listed).
    fn focus_content(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.list.is_empty() {
            let active = self.tabs.active();
            self.tabs.focus(active, window, cx);
        } else {
            let active = self.list.active();
            self.list.focus(active, window, cx);
        }
    }

    fn toggle_focused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.list.sync(window);
        if let Some(id) = self.active() {
            self.toggle_read(id, cx);
        }
    }

    fn row(
        &self,
        pos: usize,
        item: InboxItem,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let c = theme.colors;
        let who = mock::person_by_id(item.from);
        let id = item.id;
        let handle = self.list.handle(pos);
        focus::name(&handle, format!("inbox:{id}"), cx);
        let what = match item.kind {
            InboxKind::Reaction(emoji) => div()
                .flex()
                .items_center()
                .gap(px(space::S1_5))
                .min_w_0()
                .child(div().flex_none().text_size(px(16.0)).child(emoji))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(c.text_muted)
                        .child(format!("“{}”", item.text)),
                ),
            _ => div()
                .min_w_0()
                .truncate()
                .text_color(if item.unread {
                    c.text_primary
                } else {
                    c.text_secondary
                })
                .child(item.text),
        };
        div()
            .id(("inbox-item", id as usize))
            .debug_selector(move || format!("inbox-item-{id}"))
            .track_focus(&handle)
            .role(Role::ListItem)
            .aria_label(item.label())
            .aria_position_in_set(pos + 1)
            .aria_size_of_set(self.shown.len())
            .flex_none()
            .flex()
            .items_start()
            .gap(px(space::S3))
            .px(px(space::S3))
            .py(px(space::S2))
            .rounded(px(radius::LG))
            .cursor_pointer()
            .hover(|s| s.bg(c.bg_hover))
            .focus_glow(theme)
            .on_click(cx.listener(move |v, _, _, cx| v.open(pos, cx)))
            .child(
                div().flex_none().pt(px(space::S0_5)).child(
                    avatar(("inbox-avatar", id as usize), who.id, who.name, 32.0).decorative(),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(space::S0_5))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::S1_5))
                            .min_w_0()
                            .child(icon::icon(item.kind.icon(), c.accent_text))
                            .child(
                                div()
                                    .flex_none()
                                    .type_style(&typography::BODY_STRONG)
                                    .text_color(c.text_primary)
                                    .child(who.name),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .type_style(&typography::BODY)
                                    .text_color(c.text_secondary)
                                    .child(item.kind.verb()),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .type_style(&typography::CAPTION)
                                    .text_color(c.text_muted)
                                    .child(item.when),
                            )
                            .child(div().flex_none().size(px(8.0)).when(item.unread, |d| {
                                d.child(unread_dot(("inbox-unread", id as usize), theme))
                            })),
                    )
                    .child(
                        what.type_style(&typography::BODY)
                            .font_weight(if item.unread {
                                FontWeight::MEDIUM
                            } else {
                                FontWeight::NORMAL
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::S1))
                            .type_style(&typography::CAPTION)
                            .text_color(c.text_muted)
                            .child(icon::icon(item.target.icon(), c.text_muted))
                            .child(item.target.place()),
                    ),
            )
            .into_any_element()
    }
}

impl Render for Inbox {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.tabs.sync(window);
        self.list.sync(window);
        let theme = cx.theme().clone();
        let c = theme.colors;
        let unread = self.unread();
        focus::name(&self.preview, "button:Preview a notification", cx);
        focus::name(&self.mark_all, "button:Mark all read", cx);

        let tab_labels: Vec<SharedString> = InboxTab::ALL
            .iter()
            .map(|&t| match self.unread_in(t) {
                0 => SharedString::from(t.label()),
                n => format!("{} ({n})", t.label()).into(),
            })
            .collect();
        for (i, t) in InboxTab::ALL.iter().enumerate() {
            focus::name(&self.tabs.handle(i), format!("tab:{}", t.label()), cx);
        }
        let this = cx.entity().downgrade();
        let tab_list = focus::roving(
            tabs(
                "inbox-tabs",
                "Show",
                &tab_labels,
                self.tab.index(),
                &self.tabs,
                move |i, _, cx| {
                    this.update(cx, |v, cx| v.select_tab(InboxTab::ALL[i], cx))
                        .ok();
                },
                &theme,
            ),
            Axis::Horizontal,
            |v: &mut Self| &mut v.tabs,
            |v, i, _, cx| v.select_tab(InboxTab::ALL[i], cx),
            cx,
        );

        let rows: Vec<_> = self
            .shown
            .clone()
            .into_iter()
            .enumerate()
            .map(|(pos, ix)| self.row(pos, self.items[ix], &theme, cx))
            .collect();
        let tab = self.tab;
        let list = focus::roving(
            div()
                .id("inbox-list")
                .track_scroll(&self.scroll)
                .overflow_y_scroll()
                .role(Role::List)
                .aria_label(format!("{}, {} unread", tab.label(), self.unread_in(tab)))
                .size_full()
                .flex()
                .flex_col()
                .gap(px(space::S1))
                .p(px(space::S2))
                .children(rows),
            Axis::Vertical,
            |v: &mut Self| &mut v.list,
            |v, ix, _, _| v.scroll.scroll_to_item(ix),
            cx,
        );
        let (empty_icon, empty_title, empty_text) = tab.empty();

        div()
            .id("inbox")
            .size_full()
            .flex()
            .flex_col()
            .child(
                screen::header("inbox-title", "Inbox", 1, &theme)
                    .child(
                        div()
                            .flex_none()
                            .type_style(&typography::SMALL)
                            .text_color(c.text_muted)
                            .child(if unread == 0 {
                                "All caught up".to_owned()
                            } else {
                                format!("{unread} unread")
                            }),
                    )
                    .child(
                        button(
                            "inbox-preview",
                            "Preview a notification",
                            ButtonStyle::Ghost,
                            &self.preview,
                            &theme,
                        )
                        .compact()
                        .on_click(cx.listener(|_, _, _, cx| {
                            cx.emit(InboxEvent::PreviewNotification);
                        })),
                    )
                    .child(
                        button(
                            "inbox-mark-all",
                            "Mark all read",
                            ButtonStyle::Ghost,
                            &self.mark_all,
                            &theme,
                        )
                        .compact()
                        .disabled(unread == 0)
                        .on_click(cx.listener(|v, _, window, cx| {
                            v.mark_all_read(cx);
                            // The button is disabled now: focus moves on.
                            v.focus_content(window, cx);
                        })),
                    ),
            )
            .child(
                div().flex_1().min_h_0().flex().justify_center().child(
                    div()
                        .w_full()
                        .max_w(px(layout::READING_MAX))
                        .flex()
                        .flex_col()
                        .min_h_0()
                        .pt(px(space::S2))
                        .child(div().flex_none().px(px(space::S4)).child(tab_list))
                        .child(
                            screen::frame("notifications.inbox", "notifications", cx)
                                .flex_1()
                                .min_h_0()
                                .empty(empty_icon, empty_title, empty_text)
                                .when(self.shown.is_empty(), |f| f.state(ScreenState::Empty))
                                .child(
                                    tab_panel("inbox-panel", tab_labels[tab.index()].clone())
                                        .key_context(INBOX_LIST)
                                        .on_action(cx.listener(|v, _: &ToggleRead, window, cx| {
                                            v.toggle_focused(window, cx);
                                        }))
                                        .flex_1()
                                        .min_h_0()
                                        .px(px(space::S2))
                                        .child(list),
                                ),
                        ),
                ),
            )
    }
}
