//! Member list (§6.3 "People", the right panel): a channel's members,
//! grouped by role (Admins, Moderators, Members, Guests; each with its
//! count), those around first in each. The owner is a person, not a role:
//! marked "Owner" in their group.
//!
//! **Lazy.** Members arrive a page ([`PAGE`]) at a time, the next asked
//! for as the reader nears the end of those loaded ("Loading more
//! members…"); and only the rows on screen are drawn. A search looks
//! through everyone.
//!
//! **Keys.** The search field, then the list (one tab stop: ↑ ↓, Page Up /
//! Page Down, Home / End; Enter shows the profile). ↓ in the field goes to
//! the list.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, Bounds, ClickEvent, Context, Entity, EventEmitter, FocusHandle,
    Focusable, InteractiveElement, IntoElement, ParentElement, Pixels, Render, Role,
    ScrollStrategy, StatefulInteractiveElement, Styled, Subscription, UniformListScrollHandle,
    Window, canvas, div, prelude::*, px, uniform_list,
};
use kizuna_client_core::mock;
use kizuna_ui_kit::avatar::{Avatar, avatar};
use kizuna_ui_kit::badge::{self, Tone};
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::focus::{self, ROVING};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::list_item::{Density, list_item, row_heading};
use kizuna_ui_kit::text::{self, Emphasis};
use kizuna_ui_kit::text_editor::{MoveDown, MoveUp};
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{
    ActiveTheme, FocusGlow, SelectFirst, SelectLast, SelectNext, SelectPageDown, SelectPageUp,
    SelectPrev, TextEditor, TextEditorEvent, Theme,
};
use kizuna_ui_kit::{screen, status};

use crate::{presence_of, status_of};

/// Members loaded at a time.
pub const PAGE: usize = 100;
/// Within this many rows of the last loaded one, load the next page.
const LOAD_AHEAD: usize = 20;
/// Every row (headings too) is this tall, so only those on screen are laid out.
const ROW: f32 = 40.0;
/// Rows a Page Up / Page Down moves.
const PAGE_ROWS: usize = 10;

/// The roles, in order: as people have them, and as their group is called.
const ROLES: [(&str, &str); 4] = [
    ("Admin", "Admins"),
    ("Moderator", "Moderators"),
    ("Member", "Members"),
    ("Guest", "Guests"),
];

fn role_rank(role: &str) -> usize {
    // Anything else counts as a member.
    ROLES.iter().position(|(r, _)| *r == role).unwrap_or(2)
}

/// "1,284".
#[must_use]
pub fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Item {
    /// A role's heading: its index in `ROLES`, and how many have it.
    Group(usize, usize),
    Member(&'static mock::Person),
    /// The next page is on its way.
    More,
}

/// What the list asks of the shell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MemberListEvent {
    /// Show this person's profile card next to their row (window
    /// coordinates).
    Profile(&'static str, Bounds<Pixels>),
    /// Close the panel.
    Close,
}

pub struct MemberList {
    channel: &'static str,
    /// Everyone, in list order.
    all: Vec<&'static mock::Person>,
    /// Members per role (of everyone).
    counts: [usize; ROLES.len()],
    /// How many of `all` are loaded.
    loaded: usize,
    /// The next page was asked for.
    loading: bool,
    search: Entity<TextEditor>,
    items: Vec<Item>,
    /// The keyboard's place (an index into `items`, a member).
    active: usize,
    list: FocusHandle,
    close: FocusHandle,
    scroll: UniformListScrollHandle,
    /// Where each row was drawn last frame.
    drawn: Rc<RefCell<HashMap<usize, Bounds<Pixels>>>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<MemberListEvent> for MemberList {}

impl Focusable for MemberList {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.list.clone()
    }
}

impl MemberList {
    /// Channel `channel`'s members, the first page loaded.
    pub fn new(channel: &'static str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| {
            TextEditor::single_line("Find a member", cx)
                .placeholder("Find a member")
                .pass_arrows()
        });
        let changed = cx.subscribe_in(
            &search,
            window,
            |view, _, event: &TextEditorEvent, window, cx| match event {
                TextEditorEvent::Changed => view.rebuild(cx),
                // Enter: the first match's profile.
                TextEditorEvent::Submit => {
                    view.select_first_member();
                    view.open_active(window, cx);
                }
            },
        );
        let mut all = mock::channel_members(channel);
        let rank = |p: &mock::Person, cx: &App| {
            let presence = match presence_of(p, cx) {
                kizuna_ui_kit::avatar::Presence::Online => 0,
                kizuna_ui_kit::avatar::Presence::Idle => 1,
                kizuna_ui_kit::avatar::Presence::DoNotDisturb => 2,
                kizuna_ui_kit::avatar::Presence::Offline => 3,
            };
            (role_rank(p.role), presence)
        };
        all.sort_by(|a, b| {
            rank(a, cx)
                .cmp(&rank(b, cx))
                .then_with(|| a.name.cmp(b.name))
        });
        let mut counts = [0; ROLES.len()];
        for p in &all {
            counts[role_rank(p.role)] += 1;
        }
        let list = cx.focus_handle().tab_stop(true);
        focus::name(&list, "list:Members", cx);
        let close = cx.focus_handle().tab_stop(true);
        focus::name(&close, "button:Close members", cx);
        let mut view = Self {
            channel,
            loaded: PAGE.min(all.len()),
            all,
            counts,
            loading: false,
            search,
            items: Vec::new(),
            active: 0,
            list,
            close,
            scroll: UniformListScrollHandle::new(),
            drawn: Rc::default(),
            _subscriptions: vec![changed],
        };
        view.rebuild(cx);
        view
    }

    #[must_use]
    pub fn channel(&self) -> &'static str {
        self.channel
    }

    /// Members in the channel.
    #[must_use]
    pub fn total(&self) -> usize {
        self.all.len()
    }

    /// Members loaded so far.
    #[must_use]
    pub fn loaded(&self) -> usize {
        self.loaded
    }

    /// The members shown (loaded, or matching the search), in order.
    #[must_use]
    pub fn shown(&self) -> Vec<&'static str> {
        self.items
            .iter()
            .filter_map(|i| match i {
                Item::Member(p) => Some(p.id),
                _ => None,
            })
            .collect()
    }

    /// The headings shown: "Admins — 2"…
    #[must_use]
    pub fn groups(&self) -> Vec<String> {
        self.items
            .iter()
            .filter_map(|i| match i {
                Item::Group(r, n) => Some(format!("{} — {}", ROLES[*r].1, thousands(*n))),
                _ => None,
            })
            .collect()
    }

    /// The highlighted member.
    #[must_use]
    pub fn active(&self) -> Option<&'static str> {
        match self.items.get(self.active) {
            Some(Item::Member(p)) => Some(p.id),
            _ => None,
        }
    }

    fn query(&self, cx: &App) -> String {
        self.search
            .read(cx)
            .editor()
            .plain_text()
            .trim()
            .to_lowercase()
    }

    /// Lays out the rows again (after a page, or a search).
    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let keep = self.active();
        let query = self.query(cx);
        let (people, counts, more): (Vec<_>, [usize; ROLES.len()], bool) = if query.is_empty() {
            (
                self.all[..self.loaded].to_vec(),
                self.counts,
                self.loaded < self.all.len(),
            )
        } else {
            let found: Vec<_> = self
                .all
                .iter()
                .copied()
                .filter(|p| p.name.to_lowercase().contains(&query) || p.username.contains(&query))
                .collect();
            let mut counts = [0; ROLES.len()];
            for p in &found {
                counts[role_rank(p.role)] += 1;
            }
            (found, counts, false)
        };
        let mut items = Vec::with_capacity(people.len() + ROLES.len() + 1);
        let mut role = None;
        for p in people {
            let r = role_rank(p.role);
            if role != Some(r) {
                role = Some(r);
                items.push(Item::Group(r, counts[r]));
            }
            items.push(Item::Member(p));
        }
        if more {
            items.push(Item::More);
        }
        self.items = items;
        self.active = keep
            .and_then(|id| {
                self.items
                    .iter()
                    .position(|i| matches!(i, Item::Member(p) if p.id == id))
            })
            .unwrap_or_else(|| self.first_member());
        cx.notify();
    }

    fn first_member(&self) -> usize {
        self.items
            .iter()
            .position(|i| matches!(i, Item::Member(_)))
            .unwrap_or(0)
    }

    fn select_first_member(&mut self) {
        self.active = self.first_member();
    }

    /// Loads the next page (the mock answers at once).
    pub fn load_more(&mut self, cx: &mut Context<Self>) {
        self.loaded = (self.loaded + PAGE).min(self.all.len());
        self.loading = false;
        self.rebuild(cx);
    }

    /// Moves the highlight to the member nearest `to` (skipping headings),
    /// and shows it.
    fn go(&mut self, to: usize, forward: bool, cx: &mut Context<Self>) {
        let last = self.items.len().saturating_sub(1);
        let mut at = to.min(last);
        while !matches!(self.items.get(at), Some(Item::Member(_))) {
            match (forward, at) {
                (true, a) if a < last => at += 1,
                (false, a) if a > 0 => at -= 1,
                _ => {
                    // Nothing that way: turn round.
                    if let Some(found) = self.nearest_member(at, !forward) {
                        at = found;
                    }
                    break;
                }
            }
        }
        if matches!(self.items.get(at), Some(Item::Member(_))) {
            self.active = at;
            self.scroll.scroll_to_item(at, ScrollStrategy::Nearest);
            cx.notify();
        }
    }

    fn nearest_member(&self, from: usize, forward: bool) -> Option<usize> {
        if forward {
            (from..self.items.len()).find(|&i| matches!(self.items[i], Item::Member(_)))
        } else {
            (0..=from)
                .rev()
                .find(|&i| matches!(self.items[i], Item::Member(_)))
        }
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        let to = self.active.saturating_add_signed(by);
        self.go(to, by > 0, cx);
    }

    /// Shows the highlighted member's profile card.
    fn open_active(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.active() {
            let at = self
                .drawn
                .borrow()
                .get(&self.active)
                .copied()
                .unwrap_or_default();
            cx.emit(MemberListEvent::Profile(id, at));
        }
    }

    /// What a screen reader hears for a member.
    fn label(&self, p: &mock::Person, cx: &App) -> String {
        let mut label = Avatar::label(p.name, Some(presence_of(p, cx)));
        if p.id == mock::ME {
            label.push_str(", you");
        }
        if p.is_owner() {
            label.push_str(", owner");
        }
        if let Some((emoji, text, _)) = status_of(p, cx) {
            label.push_str(&format!(", {emoji} {text}"));
        }
        label
    }

    fn row(&mut self, ix: usize, theme: &Theme, cx: &mut Context<Self>) -> gpui::AnyElement {
        let c = theme.colors;
        let drawn = self.drawn.clone();
        let track = canvas(
            move |bounds, _, _| {
                drawn.borrow_mut().insert(ix, bounds);
            },
            |_, (), _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        // Every row is ROW tall (the list measures one), with the tracker
        // that remembers where it was drawn.
        let slot = div()
            .relative()
            .h(px(ROW))
            .w_full()
            .flex()
            .flex_col()
            .child(track);
        match self.items[ix] {
            Item::Group(r, n) => slot
                .justify_end()
                .child(
                    row_heading(
                        ("member-row", ix),
                        format!("{} — {}", ROLES[r].1, thousands(n)),
                        3,
                        Density::Line,
                        theme,
                    )
                    .aria_label(format!("{}, {}", ROLES[r].1, thousands(n))),
                )
                .into_any_element(),
            Item::More => slot
                .justify_center()
                .px(px(space::S2))
                .child(
                    status::live_line(
                        ("member-row", ix),
                        "Loading more members…",
                        Tone::Neutral,
                        theme,
                    )
                    .debug_selector(|| "members-more".into())
                    .aria_label("Loading more members"),
                )
                .into_any_element(),
            Item::Member(p) => {
                let active = ix == self.active;
                let presence = presence_of(p, cx);
                let away = presence == kizuna_ui_kit::avatar::Presence::Offline;
                let status = status_of(p, cx);
                let id = p.id;
                slot.justify_center()
                    .child(
                        list_item(("member-row", ix), Role::ListItem, self.label(p, cx))
                            .current(active)
                            .aria_selected(active)
                            .debug_selector(move || format!("member-{id}"))
                            .w_full()
                            .on_click(cx.listener(move |v, e: &ClickEvent, w, cx| {
                                if let ClickEvent::Mouse(_) = e {
                                    v.active = ix;
                                    v.open_active(w, cx);
                                }
                            }))
                            .child(
                                avatar(("member-avatar", ix), p.id, p.name, 28.0)
                                    .presence(presence)
                                    .on_surface(c.bg_raised)
                                    .decorative(),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .flex()
                                            .items_baseline()
                                            .gap(px(space::S1))
                                            .child(
                                                // Only as wide as the name, so
                                                // "(you)" follows it.
                                                text::name(
                                                    p.name,
                                                    if away {
                                                        Emphasis::Dimmed
                                                    } else {
                                                        Emphasis::Normal
                                                    },
                                                    theme,
                                                )
                                                .flex_initial(),
                                            )
                                            .when(id == mock::ME, |d| {
                                                d.child(text::muted("(you)", theme).flex_none())
                                            })
                                            .when(p.is_owner(), |d| {
                                                d.child(badge::label("Owner", theme).flex_none())
                                            }),
                                    )
                                    .children(status.map(|(emoji, line, _)| {
                                        text::caption(format!("{emoji} {line}"), theme).truncate()
                                    })),
                            ),
                    )
                    .into_any_element()
            }
        }
    }
}

impl Render for MemberList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        self.drawn.borrow_mut().clear();
        let count = self.items.len();
        let rows = uniform_list(
            "members",
            count,
            cx.processor(
                move |view: &mut Self, range: std::ops::Range<usize>, window, cx| {
                    // Nearing the end of what is loaded: ask for the next page.
                    if !view.loading
                        && view.items.last() == Some(&Item::More)
                        && range.end + LOAD_AHEAD >= view.items.len()
                    {
                        view.loading = true;
                        cx.defer_in(window, |view, _, cx| view.load_more(cx));
                    }
                    let theme = cx.theme().clone();
                    range.map(|ix| view.row(ix, &theme, cx)).collect::<Vec<_>>()
                },
            ),
        )
        .track_scroll(&self.scroll)
        .size_full();
        let total = thousands(self.all.len());
        let none = self.shown().is_empty();
        div()
            .id("members-panel")
            .size_full()
            .flex()
            .flex_col()
            .child(
                // The heading says the count too ("Members, 14").
                screen::header("members-heading", "Members", 2, &theme)
                    .count(self.all.len())
                    .child(
                        icon_button(
                            "close-members",
                            Icon::X,
                            "Close members",
                            &self.close,
                            &theme,
                        )
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(MemberListEvent::Close))),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .px(px(space::S3))
                    .py(px(space::S2))
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .on_action(cx.listener(|v, _: &MoveDown, w, cx| {
                        if v.active().is_some() {
                            w.focus(&v.list, cx);
                        }
                    }))
                    .on_action(cx.listener(|_, _: &MoveUp, _, _| {}))
                    .child(icon::icon(Icon::Search, c.text_muted))
                    .child(div().flex_1().child(self.search.clone())),
            )
            .child(
                screen::frame("people.members", "members", cx)
                    .flex_1()
                    .min_h_0()
                    .empty(
                        Icon::Users,
                        "Nobody by that name",
                        "Try a username, or part of a name.",
                    )
                    .when(none, |f| f.state(screen::ScreenState::Empty))
                    .child(
                        div()
                            .id("member-list")
                            .track_focus(&self.list)
                            .key_context(ROVING)
                            .role(Role::List)
                            .aria_label(format!("Members, {total}"))
                            .size_full()
                            .px(px(space::S2))
                            .focus_glow(&theme)
                            .on_action(cx.listener(|v, _: &SelectNext, _, cx| v.step(1, cx)))
                            .on_action(cx.listener(|v, _: &SelectPrev, _, cx| v.step(-1, cx)))
                            .on_action(cx.listener(|v, _: &SelectPageDown, _, cx| {
                                v.step(PAGE_ROWS as isize, cx);
                            }))
                            .on_action(cx.listener(|v, _: &SelectPageUp, _, cx| {
                                v.step(-(PAGE_ROWS as isize), cx);
                            }))
                            .on_action(cx.listener(|v, _: &SelectFirst, _, cx| v.go(0, true, cx)))
                            .on_action(cx.listener(|v, _: &SelectLast, _, cx| {
                                let last = v.items.len().saturating_sub(1);
                                v.go(last, false, cx);
                            }))
                            // raw-ok: keyboard-only (Enter on the list); rows carry their own states
                            .on_click(cx.listener(|v, e: &ClickEvent, w, cx| {
                                if let ClickEvent::Keyboard(_) = e {
                                    v.open_active(w, cx);
                                }
                            }))
                            .child(rows),
                    ),
            )
    }
}
