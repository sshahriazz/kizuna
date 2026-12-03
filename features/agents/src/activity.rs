//! Agent activity feed (§6.3 "Agents"): what agents did (posted, reacted,
//! read a channel, asked for approval…) and what people did to them,
//! newest first. Filter by agent; open a row for its details.
//!
//! **Keys.** The agent filter (a menu), then the feed: one tab stop; ↑ ↓
//! Home End move, typing jumps to an agent, → or Enter opens a row and ←
//! closes it.

use std::collections::HashSet;

use gpui::{
    App, Context, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Window, div, prelude::*, px,
};
use kizuna_ui_kit::choice::select_button;
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::menu::{ContextMenu, MenuEvent, MenuItem};
use kizuna_ui_kit::overlay::{Kind, Slot, TriggerBounds};
use kizuna_ui_kit::screen::{self, ScreenState};
use kizuna_ui_kit::tokens::{radius, space};
use kizuna_ui_kit::{ActiveTheme, FocusGlow, Theme, TypographyExt, typography};

use crate::model::{ActionKind, Activity, Agents, ago};

pub struct ActivityFeed {
    model: Entity<Agents>,
    /// Only this agent's entries.
    filter: Option<SharedString>,
    /// Ids of the entries shown, in order.
    shown: Vec<u32>,
    open: HashSet<u32>,
    rows: RovingList,
    filter_button: FocusHandle,
    filter_at: TriggerBounds,
    menu: Slot<ContextMenu>,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for ActivityFeed {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        if self.rows.is_empty() {
            self.filter_button.clone()
        } else {
            self.rows.handle(self.rows.active())
        }
    }
}

fn kind_icon(kind: ActionKind) -> Icon {
    match kind {
        ActionKind::Posted => Icon::MessageSquare,
        ActionKind::Reacted => Icon::SmilePlus,
        ActionKind::Read => Icon::Eye,
        ActionKind::CreatedThread => Icon::MessagesSquare,
        ActionKind::AskedApproval => Icon::Clock,
        ActionKind::Connected => Icon::Plus,
        ActionKind::Approved => Icon::CircleCheck,
        ActionKind::Denied => Icon::X,
        ActionKind::Paused => Icon::Minus,
        ActionKind::Stopped => Icon::CircleAlert,
    }
}

impl ActivityFeed {
    pub fn new(model: &Entity<Agents>, cx: &mut Context<Self>) -> Self {
        let observed = cx.observe(model, |v, _, cx| v.rebuild(cx));
        let mut view = Self {
            model: model.clone(),
            filter: None,
            shown: Vec::new(),
            open: HashSet::new(),
            rows: RovingList::new(Vec::new(), false, cx),
            filter_button: cx.focus_handle().tab_stop(true),
            filter_at: TriggerBounds::default(),
            menu: Slot::default(),
            _subscriptions: vec![observed],
        };
        view.rebuild(cx);
        view
    }

    /// The entries shown, newest first.
    #[must_use]
    pub fn shown<'a>(&self, cx: &'a App) -> Vec<&'a Activity> {
        let all = self.model.read(cx).activity();
        self.shown
            .iter()
            .filter_map(|id| all.iter().find(|a| a.id == *id))
            .collect()
    }

    #[must_use]
    pub fn filter(&self) -> Option<&SharedString> {
        self.filter.as_ref()
    }

    #[must_use]
    pub fn is_open(&self, id: u32) -> bool {
        self.open.contains(&id)
    }

    #[must_use]
    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    /// Shows only `agent`'s entries (`None`: everyone's).
    pub fn set_filter(&mut self, agent: Option<SharedString>, cx: &mut Context<Self>) {
        self.filter = agent;
        self.rebuild(cx);
    }

    /// Everyone's entries, the newest one active (after something
    /// happened).
    pub fn show_newest(&mut self, cx: &mut Context<Self>) {
        self.filter = None;
        self.rebuild(cx);
        self.rows.select(0);
    }

    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let keep = self.shown.get(self.rows.active()).copied();
        let model = self.model.read(cx);
        let entries: Vec<&Activity> = model
            .activity()
            .iter()
            .filter(|a| self.filter.as_ref().is_none_or(|f| *f == a.agent))
            .collect();
        self.shown = entries.iter().map(|a| a.id).collect();
        let labels = entries.iter().map(|a| a.agent.clone()).collect();
        self.rows = RovingList::new(labels, false, cx);
        if let Some(at) = keep.and_then(|id| self.shown.iter().position(|s| *s == id)) {
            self.rows.select(at);
        }
        cx.notify();
    }

    /// Opens or closes entry `id`'s details.
    pub fn set_open(&mut self, id: u32, open: bool, cx: &mut Context<Self>) {
        if open {
            self.open.insert(id);
        } else {
            self.open.remove(&id);
        }
        cx.notify();
    }

    fn on_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if e.keystroke.modifiers.modified() {
            return;
        }
        let Some(ix) = self.rows.focused(window) else {
            return;
        };
        let id = self.shown[ix];
        match e.keystroke.key.as_str() {
            "right" => self.set_open(id, true, cx),
            "left" => self.set_open(id, false, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn agents(&self, cx: &App) -> Vec<SharedString> {
        let mut names: Vec<SharedString> = Vec::new();
        for a in self.model.read(cx).activity() {
            if !names.contains(&a.agent) {
                names.push(a.agent.clone());
            }
        }
        names.sort();
        names
    }

    fn open_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.filter.clone();
        let mut items = vec![MenuItem::new("", "All agents").checked(current.is_none())];
        items.extend(self.agents(cx).into_iter().map(|n| {
            let on = current.as_ref() == Some(&n);
            MenuItem::new(n.clone(), n).checked(on)
        }));
        let at = self.filter_at.get();
        let menu = self.menu.open(
            Kind::Menu,
            |v: &mut Self| &mut v.menu,
            move |window, cx| ContextMenu::below("Agent", items, at, window, cx),
            window,
            cx,
        );
        let picked = cx.subscribe_in(&menu, window, |v, _, e: &MenuEvent, window, cx| {
            let MenuEvent::Pick(id) = e;
            v.menu.close(window, cx);
            v.set_filter((!id.is_empty()).then(|| id.clone()), cx);
        });
        self.menu.keep(picked);
    }

    fn row(
        &self,
        ix: usize,
        a: &Activity,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let c = theme.colors;
        let open = self.open.contains(&a.id);
        let handle = self.rows.handle(ix);
        focus::name(&handle, format!("activity:{} {}", a.agent, a.summary), cx);
        let id = a.id;
        let tone = match a.kind {
            ActionKind::Denied | ActionKind::Stopped => c.danger,
            ActionKind::AskedApproval | ActionKind::Paused => c.warning,
            _ => c.accent_text,
        };
        div()
            .id(("activity", ix))
            .debug_selector(move || format!("activity-{id}"))
            .track_focus(&handle)
            .role(Role::ListItem)
            .aria_label(format!("{} {}, {}", a.agent, a.summary, ago(a.minutes_ago)))
            .aria_expanded(open)
            .aria_position_in_set(ix + 1)
            .aria_size_of_set(self.shown.len())
            .flex()
            .flex_col()
            .gap(px(space::S1))
            .px(px(space::S3))
            .py(px(space::S2))
            .rounded(px(radius::MD))
            .cursor_pointer()
            .hover(|s| s.bg(c.bg_hover))
            .focus_glow(theme)
            .on_click(cx.listener(move |v, _, _, cx| {
                let open = v.open.contains(&id);
                v.set_open(id, !open, cx);
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .child(icon::icon(
                        if open {
                            Icon::ChevronDown
                        } else {
                            Icon::ChevronRight
                        },
                        c.text_muted,
                    ))
                    .child(icon::icon(kind_icon(a.kind), tone))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .gap(px(space::S1))
                            .type_style(&typography::BODY)
                            .child(
                                div()
                                    .flex_none()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(a.agent.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_color(c.text_secondary)
                                    .child(a.summary.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex_none()
                            .type_style(&typography::CAPTION)
                            .text_color(c.text_muted)
                            .child(ago(a.minutes_ago)),
                    ),
            )
            .when(open, |d| {
                d.child(
                    div()
                        .id(("activity-details", ix))
                        .debug_selector(move || format!("activity-details-{id}"))
                        .flex()
                        .flex_col()
                        .gap(px(space::S1))
                        .pl(px(space::S10))
                        .type_style(&typography::SMALL)
                        .text_color(c.text_secondary)
                        .children(a.details.iter().cloned()),
                )
            })
    }
}

impl Render for ActivityFeed {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.rows.sync(window);
        let theme = cx.theme().clone();
        let model = self.model.clone();
        let entries: Vec<Activity> = self
            .shown
            .iter()
            .filter_map(|id| {
                model
                    .read(cx)
                    .activity()
                    .iter()
                    .find(|a| a.id == *id)
                    .cloned()
            })
            .collect();
        let rows: Vec<_> = entries
            .iter()
            .enumerate()
            .map(|(i, a)| self.row(i, a, &theme, cx).into_any_element())
            .collect();
        let list = focus::roving(
            div()
                .id("activity-list")
                .role(Role::List)
                .aria_label("Agent activity")
                .flex()
                .flex_col()
                .gap(px(space::S0_5))
                .on_key_down(cx.listener(|v, e: &KeyDownEvent, w, cx| v.on_key(e, w, cx)))
                .children(rows),
            Axis::Vertical,
            |v: &mut Self| &mut v.rows,
            |_, _, _, _| {},
            cx,
        );
        let filter_label = self
            .filter
            .clone()
            .unwrap_or_else(|| SharedString::from("All agents"));
        let none = self.shown.is_empty();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                screen::header("activity-heading", "Agent activity", 2, &theme).child(
                    div()
                        .relative()
                        .child(
                            select_button(
                                "activity-filter",
                                "Agent",
                                filter_label,
                                &self.filter_button,
                                &theme,
                            )
                            .compact()
                            .aria_expanded(self.menu.is_open())
                            .on_click(cx.listener(|v, _, w, cx| v.open_filter(w, cx))),
                        )
                        .child(self.filter_at.track()),
                ),
            )
            .child(
                screen::frame("agents.activity", "agent activity", cx)
                    .flex_1()
                    .min_h_0()
                    .empty(
                        Icon::Inbox,
                        "Nothing yet",
                        "When agents post, react or read, it shows here.",
                    )
                    .denied("Agent activity is for workspace admins. Ask a workspace admin.")
                    .when(none, |f| f.state(ScreenState::Empty))
                    .child(
                        div()
                            .id("activity-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .p(px(space::S3))
                            .child(list),
                    ),
            )
            .children(self.menu.render())
    }
}
