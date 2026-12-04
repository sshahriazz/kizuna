//! Connect agent (§6.3 "Agents"): choose an agent from the catalogue
//! (name, maker, what it does), or a custom one by name and endpoint URL;
//! **Continue** goes to the consent screen, where access is granted.
//!
//! The URL must be `https://` and name a host; problems show under the
//! field when **Continue** is pressed, and clear as you type.
//!
//! **Keys.** The agents: one tab stop, arrows choose. For a custom agent,
//! the name and URL fields. Then **Continue** (Enter in a field too).

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::*, px,
};
use kizuna_ui_kit::badge::{self, Tone};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::card::card;
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::layout::page_body;
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{
    ActiveTheme, TextEditor, TextEditorEvent, Theme, form, heading, layout, media, screen, text,
    typography,
};

use crate::model::{AgentInfo, Agents, CATALOGUE, catalogue};

/// What the screen asks of the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectEvent {
    /// Ask for consent to connect this agent.
    Continue(AgentInfo),
}

/// The card for a custom agent comes after the catalogue.
const CUSTOM: usize = CATALOGUE.len();

/// Why `url` can't be an agent's endpoint, if it can't.
#[must_use]
pub fn url_problem(url: &str) -> Option<&'static str> {
    let url = url.trim();
    if url.is_empty() {
        return Some("Enter the agent's endpoint URL.");
    }
    let Some(rest) = url.strip_prefix("https://") else {
        return Some("The URL must start with https://");
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if host.is_empty() || !host.contains('.') || url.contains(char::is_whitespace) {
        return Some("That doesn't look like a web address. Check the host name.");
    }
    None
}

pub struct ConnectAgent {
    model: Entity<Agents>,
    scroll: ScrollHandle,
    cards: RovingList,
    selected: usize,
    name: Entity<TextEditor>,
    url: Entity<TextEditor>,
    next: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ConnectEvent> for ConnectAgent {}

impl Focusable for ConnectAgent {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.cards.handle(self.cards.active())
    }
}

impl ConnectAgent {
    pub fn new(model: &Entity<Agents>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut labels: Vec<SharedString> = CATALOGUE.iter().map(|c| c.0.into()).collect();
        labels.push("Custom agent".into());
        let name = cx.new(|cx| TextEditor::single_line("Agent name", cx).placeholder("Build bot"));
        let url = cx.new(|cx| {
            TextEditor::single_line("Endpoint URL", cx)
                .placeholder("https://agents.example.com/hook")
        });
        let field_events = |v: &mut Self,
                            f: &Entity<TextEditor>,
                            e: &TextEditorEvent,
                            w: &mut Window,
                            cx: &mut Context<Self>| match e {
            TextEditorEvent::Changed => f.update(cx, |f, cx| f.set_error(None, cx)),
            TextEditorEvent::Submit => v.next(w, cx),
        };
        let subs = vec![
            cx.subscribe_in(&name, window, field_events),
            cx.subscribe_in(&url, window, field_events),
            cx.observe(model, |_, _, cx| cx.notify()),
        ];
        Self {
            model: model.clone(),
            scroll: ScrollHandle::new(),
            cards: RovingList::new(labels, true, cx),
            selected: 0,
            name,
            url,
            next: cx.focus_handle().tab_stop(true),
            _subscriptions: subs,
        }
    }

    /// The chosen card: a catalogue index, or the custom one after them.
    #[must_use]
    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn choose(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.selected = ix.min(CUSTOM);
        self.cards.select(self.selected);
        cx.notify();
    }

    /// The custom agent's fields' errors (name, URL).
    #[must_use]
    pub fn errors(&self, cx: &App) -> (Option<SharedString>, Option<SharedString>) {
        (
            self.name.read(cx).error().cloned(),
            self.url.read(cx).error().cloned(),
        )
    }

    fn text(field: &Entity<TextEditor>, cx: &App) -> String {
        field.read(cx).editor().plain_text().trim().to_owned()
    }

    /// The chosen agent, or what is wrong with the custom one.
    fn candidate(&mut self, cx: &mut Context<Self>) -> Option<AgentInfo> {
        if self.selected < CUSTOM {
            return Some(catalogue(self.selected));
        }
        let name = Self::text(&self.name, cx);
        let url = Self::text(&self.url, cx);
        let name_problem = if name.is_empty() {
            Some("Give the agent a name people will see.")
        } else if name.chars().count() > 40 {
            Some("Keep the name to 40 characters or fewer.")
        } else {
            None
        };
        let url_problem = url_problem(&url);
        self.name
            .update(cx, |f, cx| f.set_error(name_problem.map(Into::into), cx));
        self.url
            .update(cx, |f, cx| f.set_error(url_problem.map(Into::into), cx));
        (name_problem.is_none() && url_problem.is_none()).then(|| AgentInfo {
            name: name.into(),
            maker: "Custom".into(),
            description: format!("Runs at {url}").into(),
            home: "general",
            custom: true,
        })
    }

    /// **Continue**: on to consent, or show what to fix.
    pub fn next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.candidate(cx) {
            Some(agent) => cx.emit(ConnectEvent::Continue(agent)),
            None => {
                let (name_bad, _) = self.errors(cx);
                let field = if name_bad.is_some() {
                    &self.name
                } else {
                    &self.url
                };
                let h = field.read(cx).focus_handle().clone();
                window.focus(&h, cx);
            }
        }
        cx.notify();
    }

    fn card(&self, ix: usize, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme.colors;
        let on = ix == self.selected;
        let (name, maker, description): (SharedString, SharedString, SharedString) = if ix < CUSTOM
        {
            let a = catalogue(ix);
            (a.name, format!("by {}", a.maker).into(), a.description)
        } else {
            (
                "Custom agent".into(),
                "Your own".into(),
                "Connect an agent you run, by its endpoint URL.".into(),
            )
        };
        let connected = ix < CUSTOM && self.model.read(cx).is_connected(&name);
        let handle = self.cards.handle(ix);
        focus::name_with(&handle, || format!("agent:{name}"), cx);
        card(
            ("agent-card", ix),
            Role::RadioButton,
            format!(
                "{name}, {maker}{}. {description}",
                if connected { ", connected" } else { "" }
            ),
        )
        .checked(on)
        .debug_selector(move || format!("agent-card-{ix}"))
        .focusable(&handle)
        .aria_position_in_set(ix + 1)
        .aria_size_of_set(CUSTOM + 1)
        .w(px(260.0))
        .on_click(cx.listener(move |v, _, _, cx| v.choose(ix, cx)))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(space::S2))
                .child(media::icon_tile(
                    if ix < CUSTOM { Icon::User } else { Icon::Plus },
                    32.0,
                    Tone::Accent,
                    false,
                    theme,
                ))
                .child(text::two_lines(name, maker, theme))
                .when(on, |d| {
                    d.child(icon::icon(Icon::CircleCheck, c.accent_text))
                }),
        )
        .child(text::secondary(description, theme))
        .when(connected, |d| {
            // A definite width, so the line wraps inside the card.
            d.child(
                badge::status(
                    "Connected: continue to change its access",
                    Tone::Good,
                    theme,
                )
                .w_full()
                .min_w_0(),
            )
        })
    }
}

impl Render for ConnectAgent {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.cards.sync(window);
        let theme = cx.theme().clone();
        let cards: Vec<_> = (0..=CUSTOM)
            .map(|i| self.card(i, &theme, cx).into_any_element())
            .collect();
        let picker = focus::roving(
            layout::grid("agent-cards", "Agent")
                .role(Role::RadioGroup)
                .children(cards),
            Axis::Both,
            |v: &mut Self| &mut v.cards,
            |v, ix, _, cx| v.choose(ix, cx),
            cx,
        );
        let custom = self.selected == CUSTOM;
        let content = div()
            .flex()
            .flex_col()
            .gap(px(space::S6))
            .child(heading::title(
                "connect-heading",
                "Connect agent",
                2,
                &typography::TITLE_2,
                &theme,
            ))
            .child(
                screen::frame("agents.connect", "agents", cx)
                    .h_auto()
                    .denied("Connecting agents needs the Manage agents permission. Ask a workspace admin.")
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(space::S4))
                            .child(text::secondary(
                                "Agents act in the workspace with only the access you grant on the next screen. You can pause or stop them at any time.",
                                &theme,
                            ))
                            .child(picker)
                            .when(custom, |d| {
                                d.child(
                                    div()
                                        .id("custom-agent")
                                        .debug_selector(|| "custom-agent".into())
                                        .role(Role::Group)
                                        .aria_label("Custom agent")
                                        .max_w(px(440.0))
                                        .flex()
                                        .flex_col()
                                        .gap(px(space::S3))
                                        .child(form::field("Agent name", self.name.clone(), &theme))
                                        .child(form::field("Endpoint URL", self.url.clone(), &theme))
                                        .child(form::hint(
                                            "custom-url-hint",
                                            "Kizuna sends events to this address and signs each request. It must use https.",
                                            &theme,
                                        )),
                                )
                            })
                            .child(
                                div().flex().child(
                                    button("connect-continue", "Continue", ButtonStyle::Primary, &self.next, &theme)
                                        .on_click(cx.listener(|v, _, w, cx| v.next(w, cx))),
                                ),
                            ),
                    ),
            );
        div().size_full().flex().flex_col().child(page_body(
            "connect-scroll",
            &self.scroll,
            content,
        ))
    }
}
