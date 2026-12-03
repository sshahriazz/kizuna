//! Quick switcher (§6.3 "Overlays", ⌘K): the content of the "Go to" dialog.
//! Type part of a name to find a channel, a DM or a person; an empty field
//! shows where you were lately. `#` first looks only through channels, `@`
//! only through people.
//!
//! Keys: focus stays in the field; ↑ ↓ move through the results; Enter
//! goes to the highlighted one ([`QuickSwitcherEvent::Open`]).

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::avatar::{Presence, avatar, unread_dot, unread_pill};
use kizuna_ui_kit::focus::Step;
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::menu::{ListBox, MenuItem};
use kizuna_ui_kit::screen::{self, ScreenState};
use kizuna_ui_kit::text_editor::{MoveDown, MoveUp};
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{ActiveTheme, TextEditor, TextEditorEvent, Theme, TypographyExt, typography};

/// Where the switcher goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// A channel, by id.
    Channel(&'static str),
    /// A DM, by id.
    Dm(&'static str),
    /// Someone's DM or profile, by person id.
    Person(&'static str),
}

impl Target {
    fn id(self) -> String {
        match self {
            Self::Channel(id) => format!("channel:{id}"),
            Self::Dm(id) => format!("dm:{id}"),
            Self::Person(id) => format!("person:{id}"),
        }
    }

    fn parse(id: &str) -> Option<Self> {
        let (kind, rest) = id.split_once(':')?;
        match kind {
            "channel" => mock::channels()
                .find(|c| c.id == rest)
                .map(|c| Self::Channel(c.id)),
            "dm" => mock::dms()
                .into_iter()
                .find(|d| d.id == rest)
                .map(|d| Self::Dm(d.id)),
            "person" => mock::PEOPLE
                .iter()
                .find(|p| p.id == rest)
                .map(|p| Self::Person(p.id)),
            _ => None,
        }
    }
}

/// Where you were lately: what an empty field offers.
pub const RECENT: [Target; 5] = [
    Target::Channel("design"),
    Target::Dm("dm-mei"),
    Target::Channel("dev-ops"),
    Target::Dm("dm-launch"),
    Target::Person("priya"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickSwitcherEvent {
    /// Go there (the shell closes the dialog).
    Open(Target),
}

/// What the field limits the search to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    All,
    Channels,
    People,
}

pub struct QuickSwitcher {
    field: Entity<TextEditor>,
    results: ListBox,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<QuickSwitcherEvent> for QuickSwitcher {}

impl Focusable for QuickSwitcher {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.read(cx).focus_handle().clone()
    }
}

fn channel_item(c: &'static mock::Channel) -> MenuItem {
    let mut detail = c.topic.to_owned();
    if c.private {
        detail = format!("Private · {detail}");
    }
    MenuItem::new(Target::Channel(c.id).id(), format!("#{}", c.name))
        .detail(detail)
        .keywords(&[c.name])
        .group("Channels")
}

fn dm_item(d: &'static mock::Dm) -> MenuItem {
    let names: Vec<&'static str> = d.with.iter().map(|p| mock::person_by_id(p).name).collect();
    let mut item = MenuItem::new(Target::Dm(d.id).id(), mock::dm_title(d))
        .detail(if d.last.is_empty() {
            "No messages yet".to_owned()
        } else {
            d.last.to_owned()
        })
        .group("Direct messages");
    item.keywords = names.into_iter().map(SharedString::from).collect();
    item
}

fn person_item(p: &'static mock::Person) -> MenuItem {
    MenuItem::new(Target::Person(p.id).id(), p.name)
        .detail(format!("@{} · {}", p.username, p.title))
        .keywords(&[p.username])
        .group("People")
}

fn items(scope: Scope) -> Vec<MenuItem> {
    let mut out = Vec::new();
    if scope != Scope::People {
        out.extend(mock::channels().map(channel_item));
    }
    if scope == Scope::All {
        out.extend(mock::dms().into_iter().map(dm_item));
    }
    if scope != Scope::Channels {
        out.extend(
            mock::PEOPLE
                .iter()
                .filter(|p| p.id != mock::ME)
                .map(person_item),
        );
    }
    out
}

fn recent_items() -> Vec<MenuItem> {
    RECENT
        .iter()
        .map(|t| {
            let item = match *t {
                Target::Channel(id) => channel_item(mock::channel_by_id(id)),
                Target::Dm(id) => dm_item(mock::dm_by_id(id)),
                Target::Person(id) => person_item(mock::person_by_id(id)),
            };
            item.group("Recent")
        })
        .collect()
}

/// The scope and the words after its prefix.
fn parse(query: &str) -> (Scope, &str) {
    let q = query.trim_start();
    if let Some(rest) = q.strip_prefix('#') {
        (Scope::Channels, rest)
    } else if let Some(rest) = q.strip_prefix('@') {
        (Scope::People, rest)
    } else {
        (Scope::All, q)
    }
}

fn kit_presence(p: mock::Presence) -> Presence {
    match p {
        mock::Presence::Online => Presence::Online,
        mock::Presence::Idle => Presence::Idle,
        mock::Presence::DoNotDisturb => Presence::DoNotDisturb,
        mock::Presence::Offline => Presence::Offline,
    }
}

impl QuickSwitcher {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            TextEditor::single_line("Go to", cx)
                .placeholder("Find a channel, DM or person (# channels, @ people)")
                .pass_arrows()
        });
        let typed = cx.subscribe_in(
            &field,
            window,
            |view, field, event: &TextEditorEvent, _, cx| match event {
                TextEditorEvent::Changed => {
                    let query = field.read(cx).editor().plain_text();
                    view.set_query(&query);
                    cx.notify();
                }
                TextEditorEvent::Submit => view.open_active(cx),
            },
        );
        Self {
            field,
            results: ListBox::new(recent_items(), ""),
            _subscriptions: vec![typed],
        }
    }

    fn set_query(&mut self, query: &str) {
        if query.trim().is_empty() {
            self.results = ListBox::new(recent_items(), "");
            return;
        }
        let (scope, words) = parse(query);
        self.results = ListBox::new(items(scope), words.trim());
    }

    /// What the field holds.
    #[must_use]
    pub fn query(&self, cx: &App) -> String {
        self.field.read(cx).editor().plain_text()
    }

    /// Whether the empty field's "Recent" list shows.
    #[must_use]
    pub fn showing_recent(&self) -> bool {
        self.results
            .shown()
            .next()
            .is_some_and(|i| i.group.as_deref() == Some("Recent"))
    }

    /// The results shown, in order.
    #[must_use]
    pub fn shown(&self) -> Vec<Target> {
        self.results
            .shown()
            .filter_map(|i| Target::parse(&i.id))
            .collect()
    }

    /// The highlighted result.
    #[must_use]
    pub fn active(&self) -> Option<Target> {
        self.results.active().and_then(|i| Target::parse(&i.id))
    }

    /// Goes to result `pos` (a click).
    pub fn open(&mut self, pos: usize, cx: &mut Context<Self>) {
        self.results.select(pos);
        self.open_active(cx);
    }

    fn open_active(&mut self, cx: &mut Context<Self>) {
        if let Some(target) = self.active() {
            cx.emit(QuickSwitcherEvent::Open(target));
        }
    }

    /// The leading picture of a result.
    fn leading(target: Target, pos: usize, theme: &Theme) -> gpui::AnyElement {
        let c = theme.colors;
        let square = |ic: Icon| {
            div()
                .flex_none()
                .size(px(28.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(radius::MD))
                .bg(c.bg_hover)
                .child(icon::icon(ic, c.text_secondary))
                .into_any_element()
        };
        match target {
            Target::Channel(id) => {
                let ch = mock::channel_by_id(id);
                square(if ch.private {
                    Icon::Lock
                } else if ch.kind == mock::ChannelKind::Forum {
                    Icon::MessagesSquare
                } else {
                    Icon::Hash
                })
            }
            Target::Dm(id) => {
                let dm = mock::dm_by_id(id);
                match dm.with {
                    [one] => {
                        let p = mock::person_by_id(one);
                        avatar(("result-avatar", pos), p.id, p.name, 28.0)
                            .presence(kit_presence(p.presence))
                            .on_surface(c.bg_raised)
                            .decorative()
                            .into_any_element()
                    }
                    _ => square(Icon::Users),
                }
            }
            Target::Person(id) => {
                let p = mock::person_by_id(id);
                avatar(("result-avatar", pos), p.id, p.name, 28.0)
                    .presence(kit_presence(p.presence))
                    .on_surface(c.bg_raised)
                    .decorative()
                    .into_any_element()
            }
        }
    }

    /// Unread and mention hints: (bold name, mentions or unread count, dot).
    fn hints(target: Target) -> (bool, u32, bool) {
        match target {
            Target::Channel(id) => {
                let ch = mock::channel_by_id(id);
                let unread = ch.unread && !ch.muted;
                (unread, ch.mentions, unread && ch.mentions == 0)
            }
            Target::Dm(id) => {
                let dm = mock::dm_by_id(id);
                (dm.unread > 0, dm.unread, false)
            }
            Target::Person(_) => (false, 0, false),
        }
    }

    /// What a screen reader hears for a result.
    fn label(target: Target, item: &MenuItem) -> String {
        let mut out = item.label.to_string();
        match target {
            Target::Channel(id) => {
                let ch = mock::channel_by_id(id);
                out = format!("{}, channel", ch.name);
                if ch.private {
                    out.push_str(", private");
                }
                if ch.mentions > 0 {
                    out.push_str(&format!(", {} mentions", ch.mentions));
                } else if ch.unread && !ch.muted {
                    out.push_str(", unread");
                }
                if ch.muted {
                    out.push_str(", muted");
                }
            }
            Target::Dm(id) => {
                let dm = mock::dm_by_id(id);
                out.push_str(", direct message");
                if dm.unread > 0 {
                    out.push_str(&format!(", {} unread", dm.unread));
                }
            }
            Target::Person(id) => {
                let p = mock::person_by_id(id);
                out.push_str(&format!(", @{}", p.username));
            }
        }
        out
    }
}

impl Render for QuickSwitcher {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let active = self.results.active_pos();
        let total = self.results.len();
        let mut rows: Vec<gpui::AnyElement> = Vec::new();
        let mut group: Option<SharedString> = None;
        for (pos, item) in self.results.shown().enumerate() {
            let Some(target) = Target::parse(&item.id) else {
                continue;
            };
            if item.group.is_some() && item.group != group {
                group.clone_from(&item.group);
                let name = item.group.clone().unwrap_or_default();
                rows.push(
                    div()
                        .id(("group", pos))
                        .role(Role::Heading)
                        .aria_level(3)
                        .aria_label(name.clone())
                        .px(px(space::S3))
                        .pt(px(space::S2))
                        .pb(px(space::S1))
                        .type_style(&typography::CAPTION)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c.text_muted)
                        .child(name)
                        .into_any_element(),
                );
            }
            let (bold, count, dot) = Self::hints(target);
            let is_channel = matches!(target, Target::Channel(_));
            let selector = item.id.to_string();
            rows.push(
                div()
                    .id(("result", pos))
                    .debug_selector(move || format!("go-{selector}"))
                    .role(Role::ListBoxOption)
                    .aria_label(Self::label(target, item))
                    .aria_selected(pos == active)
                    .aria_position_in_set(pos + 1)
                    .aria_size_of_set(total)
                    .when(pos == active, |d| d.aria_active_descendant().bg(c.bg_hover))
                    .flex()
                    .items_center()
                    .gap(px(space::S3))
                    .px(px(space::S3))
                    .py(px(space::S1_5))
                    .rounded(px(radius::MD))
                    .cursor_pointer()
                    .hover(|s| s.bg(c.bg_hover))
                    .on_click(cx.listener(move |v, _, _, cx| v.open(pos, cx)))
                    .child(Self::leading(target, pos, &theme))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .truncate()
                                    .type_style(&typography::BODY)
                                    .font_weight(if bold {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(if bold || !is_channel {
                                        c.text_primary
                                    } else {
                                        c.text_secondary
                                    })
                                    .child(item.label.clone()),
                            )
                            .children(item.detail.clone().map(|d| {
                                div()
                                    .truncate()
                                    .type_style(&typography::CAPTION)
                                    .text_color(c.text_muted)
                                    .child(d)
                            })),
                    )
                    .when(count > 0, |d| {
                        d.child(unread_pill(("result-count", pos), count as usize, &theme))
                    })
                    .when(dot, |d| d.child(unread_dot(("result-dot", pos), &theme)))
                    .when(pos == active, |d| {
                        d.child(
                            div()
                                .type_style(&typography::CAPTION)
                                .text_color(c.text_muted)
                                .child("↵"),
                        )
                    })
                    .into_any_element(),
            );
        }
        let none = rows.is_empty();
        let query = self.query(cx);
        div()
            .id("quick-switcher")
            .debug_selector(|| "quick-switcher".into())
            .w(px(560.0))
            .max_w_full()
            .flex()
            .flex_col()
            .gap(px(space::S3))
            .on_action(cx.listener(|v, _: &MoveDown, _, cx| {
                v.results.step(Step::Next);
                cx.notify();
            }))
            .on_action(cx.listener(|v, _: &MoveUp, _, cx| {
                v.results.step(Step::Prev);
                cx.notify();
            }))
            .child(self.field.clone())
            .child(
                div().h(px(340.0)).flex().flex_col().child(
                    screen::frame("overlays.quick-switcher", "results", cx)
                        .empty(
                            Icon::Search,
                            "Nothing matches",
                            format!(
                                "Nothing is called \u{201c}{}\u{201d}. Start with # for channels or @ for people.",
                                query.trim()
                            ),
                        )
                        .when(none, |f| f.state(ScreenState::Empty))
                        .child(
                            div()
                                .id("go-results")
                                .role(Role::ListBox)
                                .aria_label("Results")
                                .size_full()
                                .overflow_y_scroll()
                                .track_scroll(self.results.scroll_handle())
                                .flex()
                                .flex_col()
                                .gap(px(space::S0_5))
                                .children(rows),
                        ),
                ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(space::S4))
                    .type_style(&typography::CAPTION)
                    .text_color(c.text_muted)
                    .child("↑ ↓ to move")
                    .child("↵ to go")
                    .child("Esc to close"),
            )
    }
}
