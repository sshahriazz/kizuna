//! Search overlay (§6.3 "Overlays"): the content of the "Search" dialog.
//! Words find messages (every word must appear); filters narrow them by
//! channel, author, what they hold and when. Results are grouped by channel;
//! each shows the message before and after it, the matched words
//! highlighted. An empty search offers recent searches.
//!
//! Keys: the field (↓ goes to the results; Enter jumps to the first one),
//! then In, From and Date (each a menu), the Has toggles (Enter or Space),
//! then the results (one tab stop: ↑ ↓, Enter jumps there).

use std::ops::Range;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, HighlightStyle, InteractiveElement, IntoElement, ParentElement, Render, Role,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, StyledText, Subscription,
    Toggled, Window, div, prelude::*, px,
};
use kizuna_client_core::mock as core;
use kizuna_ui_kit::avatar::avatar;
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::choice::select_button;
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::menu::{ContextMenu, MenuEvent, MenuItem};
use kizuna_ui_kit::overlay::{Kind, Slot, TriggerBounds};
use kizuna_ui_kit::screen::{self, ScreenState};
use kizuna_ui_kit::text_editor::MoveDown;
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{
    ActiveTheme, FocusGlow, TextEditor, TextEditorEvent, Theme, TypographyExt, typography,
};

use crate::mock::{self, Attachment, Message};

/// How far back results go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DateRange {
    #[default]
    Any,
    Today,
    /// The last 7 days.
    Week,
    /// The last 30 days.
    Month,
}

impl DateRange {
    pub const ALL: [Self; 4] = [Self::Any, Self::Today, Self::Week, Self::Month];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Any => "Any time",
            Self::Today => "Today",
            Self::Week => "This week",
            Self::Month => "This month",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::Today => "today",
            Self::Week => "week",
            Self::Month => "month",
        }
    }

    fn allows(self, days_ago: u32) -> bool {
        match self {
            Self::Any => true,
            Self::Today => days_ago == 0,
            Self::Week => days_ago < 7,
            Self::Month => days_ago < 30,
        }
    }
}

/// What a message must hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Has {
    Link,
    File,
    Image,
}

impl Has {
    pub const ALL: [Self; 3] = [Self::Link, Self::File, Self::Image];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Link => "Link",
            Self::File => "File",
            Self::Image => "Image",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Link => Icon::ExternalLink,
            Self::File => Icon::Paperclip,
            Self::Image => Icon::Image,
        }
    }

    fn holds(self, m: &Message) -> bool {
        match self {
            Self::Link => m.has_link(),
            Self::File => m.has_file(),
            Self::Image => m.has_image(),
        }
    }
}

/// The filters under the field.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Filters {
    /// In this channel only.
    pub channel: Option<&'static str>,
    /// By this person only.
    pub from: Option<&'static str>,
    /// Must hold all of these.
    pub has: Vec<Has>,
    pub date: DateRange,
}

impl Filters {
    /// Whether any filter is set.
    #[must_use]
    pub fn any(&self) -> bool {
        *self != Self::default()
    }

    fn allows(&self, m: &Message) -> bool {
        self.channel.is_none_or(|c| c == m.channel)
            && self.from.is_none_or(|p| p == m.author)
            && self.has.iter().all(|h| h.holds(m))
            && self.date.allows(m.days_ago)
    }
}

/// The words of a query, lowercase.
fn words(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .map(str::to_ascii_lowercase)
        .collect()
}

/// Where `words` appear in `text` (ASCII case ignored), sorted and merged.
#[must_use]
pub fn highlights(text: &str, words: &[String]) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    for word in words.iter().filter(|w| !w.is_empty()) {
        let n = word.len();
        let mut i = 0;
        while i + n <= text.len() {
            if text.is_char_boundary(i)
                && text.is_char_boundary(i + n)
                && text[i..i + n].eq_ignore_ascii_case(word)
            {
                found.push(i..i + n);
                i += n;
            } else {
                i += 1;
            }
        }
    }
    found.sort_by_key(|r| (r.start, r.end));
    let mut merged: Vec<Range<usize>> = Vec::new();
    for r in found {
        match merged.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => merged.push(r),
        }
    }
    merged
}

/// The messages matching `query` and `filters`, grouped by channel (in
/// sidebar order), newest first in each. Nothing when there is neither.
#[must_use]
pub fn search(query: &str, filters: &Filters) -> Vec<&'static Message> {
    let words = words(query);
    if words.is_empty() && !filters.any() {
        return Vec::new();
    }
    let text_matches = |m: &Message| {
        let text = m.text.to_ascii_lowercase();
        words.iter().all(|w| text.contains(w.as_str()))
    };
    core::channels()
        .flat_map(|c| {
            mock::MESSAGES
                .iter()
                .rev()
                .filter(move |m| m.channel == c.id)
        })
        .filter(|m| filters.allows(m) && text_matches(m))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchEvent {
    /// Show this message in its channel (the shell closes the dialog).
    Jump { channel: &'static str, message: u32 },
}

/// Which select's menu is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Select {
    In,
    From,
    Date,
}

pub struct SearchOverlay {
    field: Entity<TextEditor>,
    filters: Filters,
    results: Vec<&'static Message>,
    list: RovingList,
    /// The child of the result area each result is (headings come between).
    rows_at: Vec<usize>,
    scroll: ScrollHandle,
    in_button: FocusHandle,
    in_at: TriggerBounds,
    from_button: FocusHandle,
    from_at: TriggerBounds,
    date_button: FocusHandle,
    date_at: TriggerBounds,
    has_buttons: Vec<FocusHandle>,
    recent_buttons: Vec<FocusHandle>,
    clear_button: FocusHandle,
    menu: Slot<ContextMenu>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<SearchEvent> for SearchOverlay {}

impl Focusable for SearchOverlay {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.read(cx).focus_handle().clone()
    }
}

impl SearchOverlay {
    /// The overlay, searching for `query` when given.
    pub fn new(query: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            TextEditor::single_line("Search messages", cx)
                .placeholder("Search messages")
                .pass_arrows()
        });
        if let Some(q) = query.filter(|q| !q.is_empty()) {
            field.update(cx, |f, cx| f.update_editor(cx, |e| e.insert_text(&q)));
        }
        let typed =
            cx.subscribe_in(
                &field,
                window,
                |view, _, event: &TextEditorEvent, _, cx| match event {
                    TextEditorEvent::Changed => view.refresh(cx),
                    TextEditorEvent::Submit => view.jump(0, cx),
                },
            );
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let mut view = Self {
            field,
            filters: Filters::default(),
            results: Vec::new(),
            list: RovingList::new(Vec::new(), false, cx),
            rows_at: Vec::new(),
            scroll: ScrollHandle::new(),
            in_button: stop(cx),
            in_at: TriggerBounds::default(),
            from_button: stop(cx),
            from_at: TriggerBounds::default(),
            date_button: stop(cx),
            date_at: TriggerBounds::default(),
            has_buttons: Has::ALL.iter().map(|_| stop(cx)).collect(),
            recent_buttons: mock::RECENT_SEARCHES.iter().map(|_| stop(cx)).collect(),
            clear_button: stop(cx),
            menu: Slot::default(),
            _subscriptions: vec![typed],
        };
        view.refresh(cx);
        view
    }

    /// The words searched for.
    #[must_use]
    pub fn query(&self, cx: &App) -> String {
        self.field.read(cx).editor().plain_text()
    }

    #[must_use]
    pub fn filters(&self) -> &Filters {
        &self.filters
    }

    /// The ids of the messages found, in order.
    #[must_use]
    pub fn results(&self) -> Vec<u32> {
        self.results.iter().map(|m| m.id).collect()
    }

    /// The highlighted result.
    #[must_use]
    pub fn active(&self) -> Option<u32> {
        self.results.get(self.list.active()).map(|m| m.id)
    }

    /// Whether a filter menu is open.
    #[must_use]
    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    /// Replaces the words searched for.
    pub fn set_query(&mut self, query: &str, cx: &mut Context<Self>) {
        let query = query.to_owned();
        self.field.update(cx, |f, cx| {
            f.update_editor(cx, |e| {
                e.clear();
                e.insert_text(&query);
            });
        });
        self.refresh(cx);
    }

    pub fn set_filters(&mut self, filters: Filters, cx: &mut Context<Self>) {
        self.filters = filters;
        self.refresh(cx);
    }

    /// Turns a Has filter on or off.
    pub fn toggle_has(&mut self, has: Has, cx: &mut Context<Self>) {
        if let Some(at) = self.filters.has.iter().position(|h| *h == has) {
            self.filters.has.remove(at);
        } else {
            self.filters.has.push(has);
        }
        self.refresh(cx);
    }

    pub fn clear_filters(&mut self, cx: &mut Context<Self>) {
        self.filters = Filters::default();
        self.refresh(cx);
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.results = search(&self.query(cx), &self.filters);
        let labels = self
            .results
            .iter()
            .map(|m| SharedString::from(core::person_by_id(m.author).name))
            .collect();
        self.list = RovingList::new(labels, false, cx);
        let mut rows_at = Vec::with_capacity(self.results.len());
        let mut child = 0;
        let mut channel = None;
        for m in &self.results {
            if channel != Some(m.channel) {
                channel = Some(m.channel);
                child += 1;
            }
            rows_at.push(child);
            child += 1;
        }
        self.rows_at = rows_at;
        self.scroll.scroll_to_item(0);
        cx.notify();
    }

    /// Jumps to result `ix`.
    fn jump(&mut self, ix: usize, cx: &mut Context<Self>) {
        if let Some(m) = self.results.get(ix) {
            cx.emit(SearchEvent::Jump {
                channel: m.channel,
                message: m.id,
            });
        }
    }

    fn enter_results(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.list.is_empty() {
            self.list.focus(0, window, cx);
            self.scroll.scroll_to_item(0);
            cx.notify();
        }
    }

    fn open_select(&mut self, which: Select, window: &mut Window, cx: &mut Context<Self>) {
        let (label, at, items) = match which {
            Select::In => {
                let current = self.filters.channel;
                let mut items =
                    vec![MenuItem::new("any", "Any channel").checked(current.is_none())];
                items.extend(core::channels().map(|c| {
                    MenuItem::new(c.id, format!("#{}", c.name)).checked(current == Some(c.id))
                }));
                ("In", self.in_at.get(), items)
            }
            Select::From => {
                let current = self.filters.from;
                let mut items = vec![MenuItem::new("anyone", "Anyone").checked(current.is_none())];
                items.extend(core::PEOPLE.iter().map(|p| {
                    MenuItem::new(p.id, p.name)
                        .detail(format!("@{}", p.username))
                        .keywords(&[p.username])
                        .checked(current == Some(p.id))
                }));
                ("From", self.from_at.get(), items)
            }
            Select::Date => {
                let current = self.filters.date;
                let items = DateRange::ALL
                    .iter()
                    .map(|d| MenuItem::new(d.id(), d.label()).checked(*d == current))
                    .collect();
                ("Date", self.date_at.get(), items)
            }
        };
        let menu = self.menu.open(
            Kind::Menu,
            |v: &mut Self| &mut v.menu,
            move |window, cx| ContextMenu::below(label, items, at, window, cx),
            window,
            cx,
        );
        let picked = cx.subscribe_in(&menu, window, move |v, _, e: &MenuEvent, window, cx| {
            let MenuEvent::Pick(id) = e;
            let id = id.as_ref();
            match which {
                Select::In => {
                    v.filters.channel = core::channels().find(|c| c.id == id).map(|c| c.id);
                }
                Select::From => {
                    v.filters.from = core::PEOPLE.iter().find(|p| p.id == id).map(|p| p.id);
                }
                Select::Date => {
                    v.filters.date = DateRange::ALL
                        .into_iter()
                        .find(|d| d.id() == id)
                        .unwrap_or_default();
                }
            }
            v.menu.close(window, cx);
            v.refresh(cx);
        });
        self.menu.keep(picked);
    }

    /// What a screen reader hears for a result.
    fn label(m: &Message) -> String {
        let mut out = format!(
            "{}, {}, in #{}: {}",
            core::person_by_id(m.author).name,
            m.when(),
            m.channel,
            m.text
        );
        match m.attachment {
            Some(Attachment::File(name)) => out.push_str(&format!(", file {name}")),
            Some(Attachment::Image(name)) => out.push_str(&format!(", image {name}")),
            None => {}
        }
        out
    }

    fn context_line(m: &Message, id: &'static str, theme: &Theme) -> impl IntoElement {
        let c = theme.colors;
        let who = core::person_by_id(m.author).name;
        div()
            .id(id)
            .flex()
            .gap(px(space::S1_5))
            .pl(px(32.0))
            .type_style(&typography::SMALL)
            .text_color(c.text_muted)
            .child(div().flex_none().font_weight(FontWeight::MEDIUM).child(who))
            .child(div().flex_1().min_w_0().truncate().child(m.text))
    }

    fn result(
        &self,
        ix: usize,
        m: &'static Message,
        words: &[String],
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = theme.colors;
        let handle = self.list.handle(ix);
        let id = m.id;
        focus::name(&handle, format!("result:{id}"), cx);
        let who = core::person_by_id(m.author);
        let (before, after) = mock::around(m.id);
        let marks = highlights(m.text, words).into_iter().map(|r| {
            (
                r,
                HighlightStyle {
                    color: Some(c.mention_text),
                    background_color: Some(c.mention_bg),
                    font_weight: Some(FontWeight::SEMIBOLD),
                    ..HighlightStyle::default()
                },
            )
        });
        let text = StyledText::new(m.text).with_highlights(marks);
        let attachment = m.attachment.map(|a| {
            let (ic, name) = match a {
                Attachment::File(n) => (Icon::Paperclip, n),
                Attachment::Image(n) => (Icon::Image, n),
            };
            div()
                .flex()
                .items_center()
                .gap(px(space::S1))
                .px(px(space::S2))
                .py(px(space::S0_5))
                .rounded(px(radius::SM))
                .border_1()
                .border_color(c.border_subtle)
                .type_style(&typography::CAPTION)
                .text_color(c.text_secondary)
                .child(icon::icon(ic, c.text_muted))
                .child(name)
        });
        div()
            .id(("result", ix))
            .debug_selector(move || format!("result-{id}"))
            .track_focus(&handle)
            .role(Role::ListItem)
            .aria_label(Self::label(m))
            .aria_position_in_set(ix + 1)
            .aria_size_of_set(self.results.len())
            .flex()
            .flex_col()
            .gap(px(space::S1))
            .p(px(space::S3))
            .rounded(px(radius::LG))
            .border_1()
            .border_color(c.border_subtle)
            .cursor_pointer()
            .hover(|s| s.bg(c.bg_hover))
            .focus_glow(theme)
            .on_click(cx.listener(move |v, _, _, cx| v.jump(ix, cx)))
            .children(before.map(|b| Self::context_line(b, "before", theme)))
            .child(
                div()
                    .flex()
                    .gap(px(space::S2))
                    .child(avatar(("result-avatar", ix), who.id, who.name, 24.0).decorative())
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
                                    .items_baseline()
                                    .gap(px(space::S2))
                                    .child(
                                        div()
                                            .type_style(&typography::BODY_STRONG)
                                            .text_color(c.text_primary)
                                            .child(who.name),
                                    )
                                    .child(
                                        div()
                                            .type_style(&typography::CAPTION)
                                            .text_color(c.text_muted)
                                            .child(m.when()),
                                    ),
                            )
                            .child(
                                div()
                                    .type_style(&typography::BODY)
                                    .text_color(c.text_primary)
                                    .child(text),
                            )
                            .children(attachment.map(|a| div().flex().child(a))),
                    ),
            )
            .children(after.map(|a| Self::context_line(a, "after", theme)))
            .into_any_element()
    }

    fn has_toggle(&self, i: usize, has: Has, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let c = theme.colors;
        let on = self.filters.has.contains(&has);
        let handle = self.has_buttons[i].clone();
        let label = has.label();
        focus::name(&handle, format!("toggle:{label}"), cx);
        div()
            .id(("has", i))
            .debug_selector(move || format!("has-{label}"))
            .track_focus(&handle)
            .role(Role::Button)
            .aria_label(label)
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
            .h(px(32.0))
            .px(px(space::S3))
            .flex()
            .items_center()
            .gap(px(space::S1_5))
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
            .focus_glow(theme)
            .on_click(cx.listener(move |v, _, _, cx| v.toggle_has(has, cx)))
            .child(icon::icon(
                has.icon(),
                if on { c.accent_text } else { c.text_muted },
            ))
            .child(label)
            .into_any_element()
    }

    fn start(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let c = theme.colors;
        let recent: Vec<_> = mock::RECENT_SEARCHES
            .iter()
            .enumerate()
            .map(|(i, q)| {
                button(
                    ("recent-search", i),
                    *q,
                    ButtonStyle::Secondary,
                    &self.recent_buttons[i],
                    theme,
                )
                .compact()
                .on_click(cx.listener(move |v, _, _, cx| v.set_query(q, cx)))
            })
            .collect();
        div()
            .id("search-start")
            .debug_selector(|| "search-start".into())
            .flex()
            .flex_col()
            .gap(px(space::S3))
            .py(px(space::S2))
            .child(
                div()
                    .id("recent-searches-heading")
                    .role(Role::Heading)
                    .aria_level(3)
                    .aria_label("Recent searches")
                    .type_style(&typography::CAPTION)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c.text_muted)
                    .child("Recent searches"),
            )
            .child(
                div()
                    .id("recent-searches")
                    .role(Role::Group)
                    .aria_label("Recent searches")
                    .flex()
                    .flex_wrap()
                    .gap(px(space::S2))
                    .children(recent),
            )
            .child(kizuna_ui_kit::form::hint(
                "search-tip",
                "Every word must appear. Use the filters to look in one channel, at one person's messages, or for links, files and images.",
                theme,
            ))
            .into_any_element()
    }
}

impl Render for SearchOverlay {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.list.sync(window);
        let theme = cx.theme().clone();
        let c = theme.colors;
        let query = self.query(cx);
        let words = words(&query);
        let started = !words.is_empty() || self.filters.any();

        let in_value = self
            .filters
            .channel
            .map_or_else(|| "Any channel".to_owned(), |ch| format!("#{ch}"));
        let from_value = self.filters.from.map_or_else(
            || "Anyone".to_owned(),
            |p| core::person_by_id(p).name.to_owned(),
        );
        let select = |id: &'static str,
                      label: &'static str,
                      value: String,
                      handle: &FocusHandle,
                      at: &TriggerBounds,
                      which: Select,
                      cx: &mut Context<Self>| {
            div()
                .relative()
                .flex()
                .items_center()
                .gap(px(space::S1_5))
                .child(
                    div()
                        .type_style(&typography::SMALL)
                        .text_color(c.text_muted)
                        .child(label),
                )
                .child(
                    select_button(id, label, value, handle, &theme)
                        .compact()
                        .on_click(cx.listener(move |v, _, w, cx| v.open_select(which, w, cx))),
                )
                .child(at.track())
        };
        let selects = vec![
            select(
                "search-in",
                "In",
                in_value,
                &self.in_button.clone(),
                &self.in_at.clone(),
                Select::In,
                cx,
            ),
            select(
                "search-from",
                "From",
                from_value,
                &self.from_button.clone(),
                &self.from_at.clone(),
                Select::From,
                cx,
            ),
            select(
                "search-date",
                "Date",
                self.filters.date.label().to_owned(),
                &self.date_button.clone(),
                &self.date_at.clone(),
                Select::Date,
                cx,
            ),
        ];
        let toggles: Vec<_> = Has::ALL
            .iter()
            .enumerate()
            .map(|(i, h)| self.has_toggle(i, *h, &theme, cx))
            .collect();

        let mut rows: Vec<AnyElement> = Vec::new();
        let mut channel: Option<&str> = None;
        for (ix, m) in self.results.clone().into_iter().enumerate() {
            if channel != Some(m.channel) {
                channel = Some(m.channel);
                let n = self
                    .results
                    .iter()
                    .filter(|r| r.channel == m.channel)
                    .count();
                let name = m.channel;
                rows.push(
                    div()
                        .id(("channel-heading", ix))
                        .role(Role::Heading)
                        .aria_level(3)
                        .aria_label(format!("#{name}, {n} results"))
                        .flex()
                        .items_center()
                        .gap(px(space::S1))
                        .pt(px(if ix == 0 { 0.0 } else { space::S2 }))
                        .type_style(&typography::SMALL)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c.text_secondary)
                        .child(icon::icon(Icon::Hash, c.text_muted))
                        .child(name)
                        .child(
                            div()
                                .font_weight(FontWeight::NORMAL)
                                .text_color(c.text_muted)
                                .child(format!("· {n}")),
                        )
                        .into_any_element(),
                );
            }
            rows.push(self.result(ix, m, &words, &theme, cx));
        }
        let channels = {
            let mut seen: Vec<&str> = self.results.iter().map(|m| m.channel).collect();
            seen.dedup();
            seen.len()
        };
        let summary = match (self.results.len(), channels) {
            (0, _) => String::new(),
            (1, _) => "1 result".to_owned(),
            (n, 1) => format!("{n} results in 1 channel"),
            (n, k) => format!("{n} results in {k} channels"),
        };
        let no_results = started && self.results.is_empty();
        let empty_text = if words.is_empty() {
            "No messages match these filters. Try fewer of them.".to_owned()
        } else {
            format!(
                "Nothing matches \u{201c}{}\u{201d}. Try fewer words or other filters.",
                query.trim()
            )
        };
        let filters_on = self.filters.any();

        let list = focus::roving(
            div()
                .id("search-results")
                .role(Role::List)
                .aria_label("Results")
                .max_h(px(420.0))
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .flex()
                .flex_col()
                .gap(px(space::S2))
                .children(rows),
            Axis::Vertical,
            |v: &mut Self| &mut v.list,
            |v, ix, _, cx| {
                if let Some(child) = v.rows_at.get(ix) {
                    v.scroll.scroll_to_item(*child);
                }
                cx.notify();
            },
            cx,
        );

        div()
            .id("search-overlay")
            .debug_selector(|| "search-overlay".into())
            .w(px(680.0))
            .max_w_full()
            .flex()
            .flex_col()
            .gap(px(space::S3))
            .on_action(cx.listener(|v, _: &MoveDown, w, cx| v.enter_results(w, cx)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .child(icon::icon(Icon::Search, c.text_muted))
                    .child(div().flex_1().child(self.field.clone())),
            )
            .child(
                div()
                    .id("search-filters")
                    .role(Role::Group)
                    .aria_label("Filters")
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(space::S3))
                    .children(selects)
                    .child(
                        div()
                            .id("search-has")
                            .role(Role::Group)
                            .aria_label("Has")
                            .flex()
                            .items_center()
                            .gap(px(space::S1_5))
                            .child(
                                div()
                                    .type_style(&typography::SMALL)
                                    .text_color(c.text_muted)
                                    .child("Has"),
                            )
                            .children(toggles),
                    ),
            )
            .when(!summary.is_empty(), |d| {
                d.child(
                    div()
                        .id("search-summary")
                        .role(Role::Status)
                        .aria_label(summary.clone())
                        .type_style(&typography::CAPTION)
                        .text_color(c.text_muted)
                        .child(summary.clone()),
                )
            })
            .child(
                screen::frame("overlays.search", "results", cx)
                    .h_auto()
                    .empty(Icon::Search, "No results", empty_text)
                    .when(filters_on, |f| {
                        f.empty_action(
                            button(
                                "search-clear",
                                "Clear filters",
                                ButtonStyle::Primary,
                                &self.clear_button,
                                &theme,
                            )
                            .on_click(cx.listener(|v, _, _, cx| v.clear_filters(cx))),
                        )
                    })
                    .when(no_results, |f| f.state(ScreenState::Empty))
                    .map(|f| {
                        if started {
                            f.child(list)
                        } else {
                            f.child(self.start(&theme, cx))
                        }
                    }),
            )
            .children(self.menu.render())
    }
}
