//! Forum channel grid (§6.3 "Threads & DMs"): a forum channel's posts as
//! cards, filtered by tags and sorted. Each post is a titled thread; Enter
//! (or a click) opens it in the right panel.
//!
//! Keys: the tag toggles (Tab between them, Enter or Space toggles), the
//! sort menu, then the grid (one tab stop: arrows move, Enter opens).

use std::collections::BTreeSet;

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled,
    Toggled, Window, div, prelude::*, px,
};
use kizuna_client_core::mock::{self, ForumPost};
use kizuna_ui_kit::avatar::avatar;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::menu::{ContextMenu, MenuEvent, MenuItem};
use kizuna_ui_kit::overlay::{Kind, Slot, TriggerBounds};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::tokens::{Elevation, radius, space};
use kizuna_ui_kit::{ActiveTheme, FocusGlow, Theme, TypographyExt, typography};

/// How the posts are ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    /// Most recent reply first.
    #[default]
    Activity,
    /// Most recently posted first.
    Newest,
    Replies,
    Votes,
}

impl Sort {
    pub const ALL: [Self; 4] = [Self::Activity, Self::Newest, Self::Replies, Self::Votes];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Activity => "Latest activity",
            Self::Newest => "Newest",
            Self::Replies => "Most replies",
            Self::Votes => "Most votes",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Activity => "activity",
            Self::Newest => "newest",
            Self::Replies => "replies",
            Self::Votes => "votes",
        }
    }
}

/// What the grid asks of the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForumEvent {
    /// Open the post with this id.
    Open(&'static str),
}

/// Width of a card.
const CARD: f32 = 300.0;

pub struct ForumGrid {
    /// Tags a post must have one of (none: every post).
    tags: BTreeSet<&'static str>,
    sort: Sort,
    posts: Vec<&'static ForumPost>,
    cards: RovingList,
    tag_buttons: Vec<FocusHandle>,
    sort_button: FocusHandle,
    sort_at: TriggerBounds,
    sort_menu: Slot<ContextMenu>,
    clear_button: FocusHandle,
}

impl EventEmitter<ForumEvent> for ForumGrid {}

impl Focusable for ForumGrid {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        if self.cards.is_empty() {
            self.sort_button.clone()
        } else {
            self.cards.handle(self.cards.active())
        }
    }
}

/// Minutes as "3m", "5h", "2d".
fn ago(minutes: u32) -> String {
    match minutes {
        0 => "now".to_owned(),
        m if m < 60 => format!("{m}m"),
        m if m < 60 * 24 => format!("{}h", m / 60),
        m => format!("{}d", m / 60 / 24),
    }
}

impl ForumGrid {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let mut grid = Self {
            tags: BTreeSet::new(),
            sort: Sort::default(),
            posts: Vec::new(),
            cards: RovingList::new(Vec::new(), false, cx),
            tag_buttons: mock::FORUM_TAGS.iter().map(|_| stop(cx)).collect(),
            sort_button: stop(cx),
            sort_at: TriggerBounds::default(),
            sort_menu: Slot::default(),
            clear_button: stop(cx),
        };
        grid.refresh(cx);
        grid
    }

    /// The posts shown, in order.
    #[must_use]
    pub fn posts(&self) -> &[&'static ForumPost] {
        &self.posts
    }

    #[must_use]
    pub fn sort(&self) -> Sort {
        self.sort
    }

    #[must_use]
    pub fn tags(&self) -> &BTreeSet<&'static str> {
        &self.tags
    }

    /// Whether the sort menu is open.
    #[must_use]
    pub fn menu_open(&self) -> bool {
        self.sort_menu.is_open()
    }

    /// The open sort menu (tests).
    #[must_use]
    pub fn sort_menu(&self) -> Option<&gpui::Entity<ContextMenu>> {
        self.sort_menu.view()
    }

    fn refresh(&mut self, cx: &mut App) {
        let mut posts: Vec<&'static ForumPost> = mock::FORUM_POSTS
            .iter()
            .filter(|p| self.tags.is_empty() || p.tags.iter().any(|t| self.tags.contains(t)))
            .collect();
        match self.sort {
            Sort::Activity => posts.sort_by_key(|p| p.active),
            Sort::Newest => posts.sort_by_key(|p| p.posted),
            Sort::Replies => posts.sort_by_key(|p| std::cmp::Reverse(p.replies)),
            Sort::Votes => posts.sort_by_key(|p| std::cmp::Reverse(p.votes)),
        }
        // Pinned posts stay on top.
        posts.sort_by_key(|p| !p.pinned);
        self.posts = posts;
        let labels = self
            .posts
            .iter()
            .map(|p| SharedString::from(p.title))
            .collect();
        self.cards = RovingList::new(labels, false, cx);
    }

    /// Shows posts with `tag` too, or not.
    pub fn toggle_tag(&mut self, tag: &'static str, cx: &mut Context<Self>) {
        if !self.tags.remove(tag) {
            self.tags.insert(tag);
        }
        self.refresh(cx);
        cx.notify();
    }

    pub fn clear_tags(&mut self, cx: &mut Context<Self>) {
        self.tags.clear();
        self.refresh(cx);
        cx.notify();
    }

    pub fn set_sort(&mut self, sort: Sort, cx: &mut Context<Self>) {
        self.sort = sort;
        self.refresh(cx);
        cx.notify();
    }

    fn open_sort(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let trigger = self.sort_at.get();
        let current = self.sort;
        let items = Sort::ALL
            .iter()
            .map(|s| MenuItem::new(s.id(), s.label()).checked(*s == current))
            .collect();
        let menu = self.sort_menu.open(
            Kind::Menu,
            |v: &mut Self| &mut v.sort_menu,
            move |window, cx| ContextMenu::below("Sort posts", items, trigger, window, cx),
            window,
            cx,
        );
        let picked = cx.subscribe_in(&menu, window, |v, _, e: &MenuEvent, window, cx| {
            let MenuEvent::Pick(id) = e;
            v.sort_menu.close(window, cx);
            if let Some(sort) = Sort::ALL.into_iter().find(|s| s.id() == id.as_ref()) {
                v.set_sort(sort, cx);
            }
        });
        self.sort_menu.keep(picked);
    }

    fn label(post: &ForumPost) -> String {
        let mut out = post.title.to_owned();
        if post.pinned {
            out.push_str(", pinned");
        }
        out.push_str(&format!(", by {}", mock::person_by_id(post.author).name));
        if !post.tags.is_empty() {
            out.push_str(&format!(", tags: {}", post.tags.join(", ")));
        }
        out.push_str(&format!(
            ", {} replies, {} votes, active {} ago",
            post.replies,
            post.votes,
            ago(post.active)
        ));
        out
    }

    fn card(
        &self,
        ix: usize,
        post: &'static ForumPost,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let c = theme.colors;
        let handle = self.cards.handle(ix);
        let who = mock::person_by_id(post.author);
        let id = post.id;
        focus::name(&handle, format!("post:{}", post.title), cx);
        let stat = |ic: Icon, text: String| {
            div()
                .flex()
                .items_center()
                .gap(px(space::S1))
                .child(icon::icon(ic, c.text_muted))
                .child(text)
        };
        div()
            .id(("post", ix))
            .debug_selector(move || format!("post-{id}"))
            .track_focus(&handle)
            .role(Role::ListItem)
            .aria_label(Self::label(post))
            .aria_position_in_set(ix + 1)
            .aria_size_of_set(self.posts.len())
            .w(px(CARD))
            .flex()
            .flex_col()
            .gap(px(space::S2))
            .p(px(space::S4))
            .rounded(px(radius::LG))
            .bg(c.bg_raised)
            .border_1()
            .border_color(c.border_subtle)
            .shadow(theme.shadow(Elevation::Raised))
            .cursor_pointer()
            .hover(|s| s.border_color(c.border_strong))
            .focus_glow(theme)
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(ForumEvent::Open(id))))
            .when(post.pinned, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(space::S1))
                        .type_style(&typography::CAPTION)
                        .text_color(c.text_muted)
                        .child(icon::icon(Icon::Pin, c.text_muted))
                        .child("Pinned"),
                )
            })
            .child(
                div()
                    .type_style(&typography::BODY_STRONG)
                    .text_color(c.text_primary)
                    .child(post.title),
            )
            .child(
                div()
                    .h(px(40.0))
                    .overflow_hidden()
                    .type_style(&typography::SMALL)
                    .text_color(c.text_secondary)
                    .child(post.preview),
            )
            .when(!post.tags.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(space::S1))
                        .children(post.tags.iter().map(|t| {
                            div()
                                .px(px(space::S2))
                                .rounded_full()
                                .bg(c.accent_subtle)
                                .type_style(&typography::CAPTION)
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(c.accent_text)
                                .child(*t)
                        })),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S3))
                    .pt(px(space::S1))
                    .type_style(&typography::CAPTION)
                    .text_color(c.text_secondary)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(space::S1_5))
                            .child(avatar(("post-author", ix), who.id, who.name, 20.0).decorative())
                            .child(div().truncate().child(who.name)),
                    )
                    .child(stat(Icon::MessageSquare, post.replies.to_string()))
                    .child(div().child(format!("👍 {}", post.votes)))
                    .child(stat(Icon::Clock, ago(post.active))),
            )
    }
}

impl Render for ForumGrid {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.cards.sync(window);
        let theme = cx.theme().clone();
        let c = theme.colors;
        let tags: Vec<_> = mock::FORUM_TAGS
            .iter()
            .enumerate()
            .map(|(i, tag)| {
                let on = self.tags.contains(tag);
                let handle = self.tag_buttons[i].clone();
                focus::name(&handle, format!("tag:{tag}"), cx);
                div()
                    .id(("tag", i))
                    .debug_selector(move || format!("tag-{tag}"))
                    .track_focus(&handle)
                    .role(Role::Button)
                    .aria_label(*tag)
                    .aria_toggled(if on { Toggled::True } else { Toggled::False })
                    .h(px(28.0))
                    .px(px(space::S3))
                    .flex()
                    .items_center()
                    .rounded_full()
                    .border_1()
                    .cursor_pointer()
                    .type_style(&typography::SMALL)
                    .map(|d| {
                        if on {
                            d.bg(c.accent_subtle)
                                .border_color(c.accent_solid)
                                .text_color(c.accent_text)
                        } else {
                            d.border_color(c.border_subtle).text_color(c.text_secondary)
                        }
                    })
                    .hover(|s| s.bg(c.bg_hover))
                    .focus_glow(&theme)
                    .on_click(cx.listener(move |v, _, _, cx| v.toggle_tag(tag, cx)))
                    .child(*tag)
            })
            .collect();
        let cards: Vec<_> = self
            .posts
            .clone()
            .into_iter()
            .enumerate()
            .map(|(i, p)| self.card(i, p, &theme, cx).into_any_element())
            .collect();
        let grid = focus::roving(
            div()
                .id("forum-grid")
                .role(Role::List)
                .aria_label("Posts")
                .flex()
                .flex_wrap()
                .gap(px(space::S3))
                .children(cards),
            Axis::Both,
            |v: &mut Self| &mut v.cards,
            |_, _, _, _| {},
            cx,
        );
        let sort_label = format!("Sort: {}", self.sort.label());
        let none = self.posts.is_empty();
        div()
            .id("forum")
            .debug_selector(|| "forum".into())
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(space::S2))
                    .px(px(space::S4))
                    .py(px(space::S3))
                    .border_b_1()
                    .border_color(c.border_subtle)
                    .child(
                        div()
                            .id("forum-tags")
                            .role(Role::Group)
                            .aria_label("Filter by tag")
                            .flex()
                            .flex_wrap()
                            .gap(px(space::S1_5))
                            .children(tags),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .relative()
                            .child(
                                button(
                                    "forum-sort",
                                    sort_label,
                                    ButtonStyle::Secondary,
                                    &self.sort_button,
                                    &theme,
                                )
                                .compact()
                                .aria_expanded(self.sort_menu.is_open())
                                .on_click(cx.listener(|v, _, w, cx| v.open_sort(w, cx))),
                            )
                            .child(self.sort_at.track()),
                    ),
            )
            .child(
                div()
                    .id("forum-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(px(space::S4))
                    .child(
                        screen::frame("conversations.forum", "posts", cx)
                            .h_auto()
                            .empty(
                                Icon::MessagesSquare,
                                "No posts with these tags",
                                "Choose other tags, or show every post.",
                            )
                            .empty_action(
                                button(
                                    "forum-clear",
                                    "Show every post",
                                    ButtonStyle::Primary,
                                    &self.clear_button,
                                    &theme,
                                )
                                .on_click(cx.listener(|v, _, _, cx| v.clear_tags(cx))),
                            )
                            .when(none, |f| f.state(screen::ScreenState::Empty))
                            .child(grid),
                    ),
            )
            // Deferred: drawn over everything.
            .children(self.sort_menu.render())
    }
}
