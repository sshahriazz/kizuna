//! Create channel / category modal (§6.3 "Overlays"): the content of the
//! "Create" dialog, with a tab for each. A channel has a name (lowercase
//! letters, digits and hyphens, at most 80, not taken), a type, a category
//! and whether it is private; a category has a name. The rules tick as you
//! type, and what is wrong shows under the field.
//!
//! Keys: the tabs (one tab stop: ← → switch), the name field (Enter
//! submits), then for a channel the type (one tab stop: arrows choose), the
//! category menu and the "Private channel" switch (Space).
//!
//! Kinds the server doesn't offer yet (Forum until 9.5, Announcement until
//! 10.4, private channels until 5.2) are shown **"Coming soon"**: dimmed,
//! announced as unavailable, never chosen; arrows and Tab pass over them
//! (owner decision 2026-12-04). Live, the server announces what it offers
//! (`ServerInfo.features`); the mock offers text channels only.

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::*, px,
};
use kizuna_client_core::mock::{self as core, ChannelKind};
use kizuna_ui_kit::badge::{self, Tone};
use kizuna_ui_kit::card::card;
use kizuna_ui_kit::choice::{radio_mark, select_button, switch, tab_panel, tabs};
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::menu::{ContextMenu, MenuEvent, MenuItem};
use kizuna_ui_kit::overlay::{Kind, Slot, TriggerBounds};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::text;
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{ActiveTheme, TextEditor, TextEditorEvent, form};

/// The longest channel name.
pub const NAME_MAX: usize = 80;
/// The longest category name.
pub const CATEGORY_MAX: usize = 50;

/// What is being created.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CreateKind {
    #[default]
    Channel,
    Category,
}

impl CreateKind {
    const ALL: [Self; 2] = [Self::Channel, Self::Category];

    fn label(self) -> &'static str {
        match self {
            Self::Channel => "Channel",
            Self::Category => "Category",
        }
    }
}

/// The channel types offered: name and one line about it.
pub const TYPES: [(ChannelKind, &str, &str); 3] = [
    (
        ChannelKind::Text,
        "Text",
        "Messages, threads and files. The usual kind.",
    ),
    (
        ChannelKind::Forum,
        "Forum",
        "One post per topic, shown as cards with tags.",
    ),
    (
        ChannelKind::Announcement,
        "Announcement",
        "Only admins post; everyone reads and reacts.",
    ),
];

/// Shown on a kind the server doesn't offer yet.
pub const COMING_SOON: &str = "Coming soon";

/// Whether channels of `kind` can be created yet (mock: text only; live: the
/// kinds in `ServerInfo.features`).
#[must_use]
pub fn type_available(kind: ChannelKind) -> bool {
    matches!(kind, ChannelKind::Text)
}

/// Whether private channels can be created yet (slice 5.2; mock: no).
pub const PRIVATE_AVAILABLE: bool = false;

/// The indexes into [`TYPES`] that can be chosen now, in order.
fn available_types() -> Vec<usize> {
    TYPES
        .iter()
        .enumerate()
        .filter(|(_, (kind, ..))| type_available(*kind))
        .map(|(i, _)| i)
        .collect()
}

/// What was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Created {
    pub kind: CreateKind,
    pub name: String,
    /// The channel's type (`Text` for a category).
    pub channel_type: ChannelKind,
    /// The channel's category (`None` for a category).
    pub category: Option<&'static str>,
    pub private: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateEvent {
    /// Enter in the name field: create (if valid).
    Submit,
}

/// A channel name's rules: (rule, met).
#[must_use]
pub fn channel_rules(name: &str) -> [(&'static str, bool); 3] {
    let filled = !name.is_empty();
    [
        (
            "Lowercase letters, digits and hyphens",
            filled
                && name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
        ),
        (
            "80 characters or fewer",
            filled && name.chars().count() <= NAME_MAX,
        ),
        (
            "Not used by another channel",
            filled && core::channels().all(|c| c.name != name),
        ),
    ]
}

/// What is wrong with a channel name (nothing while it is empty).
#[must_use]
pub fn channel_error(name: &str) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    let [chars, length, free] = channel_rules(name);
    if !chars.1 {
        Some("Use lowercase letters, digits and hyphens only (no spaces).".to_owned())
    } else if !length.1 {
        Some(format!("Keep the name to {NAME_MAX} characters or fewer."))
    } else if !free.1 {
        Some(format!("#{name} already exists. Choose another name."))
    } else {
        None
    }
}

/// A category name's rules.
#[must_use]
pub fn category_rules(name: &str) -> [(&'static str, bool); 2] {
    let name = name.trim();
    let filled = !name.is_empty();
    [
        (
            "50 characters or fewer",
            filled && name.chars().count() <= CATEGORY_MAX,
        ),
        (
            "Not used by another category",
            filled
                && core::CATEGORIES
                    .iter()
                    .all(|c| !c.name.eq_ignore_ascii_case(name)),
        ),
    ]
}

/// What is wrong with a category name.
#[must_use]
pub fn category_error(name: &str) -> Option<String> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let [length, free] = category_rules(name);
    if !length.1 {
        Some(format!(
            "Keep the name to {CATEGORY_MAX} characters or fewer."
        ))
    } else if !free.1 {
        Some(format!("There is already a {name} category."))
    } else {
        None
    }
}

pub struct CreateChannel {
    kind: CreateKind,
    tabs: RovingList,
    channel_name: Entity<TextEditor>,
    category_name: Entity<TextEditor>,
    channel_type: usize,
    /// Arrows move over the available types only: roving index → [`TYPES`] index.
    types: RovingList,
    type_ix: Vec<usize>,
    category: Option<&'static str>,
    category_button: FocusHandle,
    category_at: TriggerBounds,
    private: bool,
    private_switch: FocusHandle,
    menu: Slot<ContextMenu>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<CreateEvent> for CreateChannel {}

impl Focusable for CreateChannel {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.name_field().read(cx).focus_handle().clone()
    }
}

impl CreateChannel {
    pub fn new(kind: CreateKind, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let channel_name =
            cx.new(|cx| TextEditor::single_line("Channel name", cx).placeholder("e.g. plan-2027"));
        let category_name =
            cx.new(|cx| TextEditor::single_line("Category name", cx).placeholder("e.g. Projects"));
        let on_channel = cx.subscribe_in(
            &channel_name,
            window,
            |_, field, event: &TextEditorEvent, _, cx| match event {
                TextEditorEvent::Changed => {
                    let name = field.read(cx).editor().plain_text();
                    let error = channel_error(&name).map(SharedString::from);
                    field.update(cx, |f, cx| f.set_error(error, cx));
                    cx.notify();
                }
                TextEditorEvent::Submit => cx.emit(CreateEvent::Submit),
            },
        );
        let on_category = cx.subscribe_in(
            &category_name,
            window,
            |_, field, event: &TextEditorEvent, _, cx| match event {
                TextEditorEvent::Changed => {
                    let name = field.read(cx).editor().plain_text();
                    let error = category_error(&name).map(SharedString::from);
                    field.update(cx, |f, cx| f.set_error(error, cx));
                    cx.notify();
                }
                TextEditorEvent::Submit => cx.emit(CreateEvent::Submit),
            },
        );
        let mut tabs = RovingList::new(
            CreateKind::ALL
                .iter()
                .map(|k| SharedString::from(k.label()))
                .collect(),
            false,
            cx,
        );
        for (i, k) in CreateKind::ALL.iter().enumerate() {
            focus::name_with(&tabs.handle(i), || format!("tab:{}", k.label()), cx);
        }
        tabs.select(usize::from(kind == CreateKind::Category));
        let type_ix = available_types();
        let types = RovingList::new(
            type_ix
                .iter()
                .map(|&i| SharedString::from(TYPES[i].1))
                .collect(),
            true,
            cx,
        );
        for (pos, &i) in type_ix.iter().enumerate() {
            let label = TYPES[i].1;
            focus::name_with(&types.handle(pos), || format!("radio:{label}"), cx);
        }
        Self {
            kind,
            tabs,
            channel_name,
            category_name,
            channel_type: type_ix.first().copied().unwrap_or(0),
            types,
            type_ix,
            category: Some(core::CATEGORIES[0].name),
            category_button: cx.focus_handle().tab_stop(true),
            category_at: TriggerBounds::default(),
            private: false,
            private_switch: cx.focus_handle().tab_stop(true),
            menu: Slot::default(),
            _subscriptions: vec![on_channel, on_category],
        }
    }

    fn name_field(&self) -> &Entity<TextEditor> {
        match self.kind {
            CreateKind::Channel => &self.channel_name,
            CreateKind::Category => &self.category_name,
        }
    }

    #[must_use]
    pub fn kind(&self) -> CreateKind {
        self.kind
    }

    /// The name typed (for what is being created).
    #[must_use]
    pub fn name(&self, cx: &App) -> String {
        self.name_field().read(cx).editor().plain_text()
    }

    /// The error under the name field, if any.
    #[must_use]
    pub fn error(&self, cx: &App) -> Option<SharedString> {
        self.name_field().read(cx).error().cloned()
    }

    #[must_use]
    pub fn channel_type(&self) -> ChannelKind {
        TYPES[self.channel_type].0
    }

    #[must_use]
    pub fn category(&self) -> Option<&'static str> {
        self.category
    }

    #[must_use]
    pub fn private(&self) -> bool {
        self.private
    }

    #[must_use]
    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    /// Whether the name meets every rule.
    #[must_use]
    pub fn valid(&self, cx: &App) -> bool {
        let name = self.name(cx);
        match self.kind {
            CreateKind::Channel => channel_rules(&name).iter().all(|(_, met)| *met),
            CreateKind::Category => category_rules(&name).iter().all(|(_, met)| *met),
        }
    }

    /// What to create, when valid.
    #[must_use]
    pub fn result(&self, cx: &App) -> Option<Created> {
        if !self.valid(cx) {
            return None;
        }
        let name = self.name(cx).trim().to_owned();
        Some(match self.kind {
            CreateKind::Channel => Created {
                kind: CreateKind::Channel,
                name,
                channel_type: self.channel_type(),
                category: self.category,
                private: self.private,
            },
            CreateKind::Category => Created {
                kind: CreateKind::Category,
                name,
                channel_type: ChannelKind::Text,
                category: None,
                private: false,
            },
        })
    }

    /// Shows the channel or the category tab.
    pub fn set_kind(&mut self, kind: CreateKind, cx: &mut Context<Self>) {
        self.kind = kind;
        self.tabs.select(usize::from(kind == CreateKind::Category));
        cx.notify();
    }

    /// Chooses `TYPES[ix]`; a kind that is coming soon can't be chosen.
    pub fn set_type(&mut self, ix: usize, cx: &mut Context<Self>) {
        if let Some(pos) = self.type_ix.iter().position(|&i| i == ix) {
            self.channel_type = ix;
            self.types.select(pos);
            cx.notify();
        }
    }

    /// Private on or off; nothing while private channels are coming soon.
    pub fn toggle_private(&mut self, cx: &mut Context<Self>) {
        if PRIVATE_AVAILABLE {
            self.private = !self.private;
            cx.notify();
        }
    }

    fn open_categories(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.category_at.get();
        let current = self.category;
        let mut items = vec![MenuItem::new("none", "No category").checked(current.is_none())];
        items.extend(
            core::CATEGORIES
                .iter()
                .map(|c| MenuItem::new(c.name, c.name).checked(current == Some(c.name))),
        );
        let menu = self.menu.open(
            Kind::Menu,
            |v: &mut Self| &mut v.menu,
            move |window, cx| ContextMenu::below("Category", items, at, window, cx),
            window,
            cx,
        );
        let picked = cx.subscribe_in(&menu, window, |v, _, e: &MenuEvent, window, cx| {
            let MenuEvent::Pick(id) = e;
            v.category = core::CATEGORIES
                .iter()
                .find(|c| c.name == id.as_ref())
                .map(|c| c.name);
            v.menu.close(window, cx);
            cx.notify();
        });
        self.menu.keep(picked);
    }

    fn channel_form(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let name = self.channel_name.read(cx).editor().plain_text();
        let rules = channel_rules(&name);
        let types: Vec<_> = TYPES
            .iter()
            .enumerate()
            .map(|(i, (_, label, about))| {
                let on = i == self.channel_type;
                let roving = self.type_ix.iter().position(|&t| t == i);
                let base = card(("channel-type", i), Role::RadioButton, *label)
                    .checked(on)
                    .debug_selector(move || format!("type-{i}"))
                    .aria_position_in_set(i + 1)
                    .aria_size_of_set(TYPES.len())
                    .flex_row()
                    .items_start();
                let base = match roving {
                    Some(pos) => base
                        .focusable(&self.types.handle(pos))
                        .aria_description(*about)
                        .on_click(cx.listener(move |v, _, _, cx| v.set_type(i, cx))),
                    // Coming soon: dimmed, out of the arrows and Tab, announced unavailable.
                    None => base
                        .disabled(true)
                        .aria_description(format!("{about} {COMING_SOON}.")),
                };
                base.child(radio_mark(on, &theme).mt(px(2.0))).child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(space::S1_5))
                                .child(text::strong(*label, &theme))
                                .when(roving.is_none(), |d| {
                                    d.child(badge::tag(COMING_SOON, Tone::Neutral, &theme))
                                }),
                        )
                        .child(text::secondary(*about, &theme)),
                )
            })
            .collect();
        let types = focus::roving(
            div()
                .id("channel-types")
                .role(Role::RadioGroup)
                .aria_label("Type")
                .flex()
                .flex_col()
                .gap(px(space::S1_5))
                .children(types),
            Axis::Both,
            |v: &mut Self| &mut v.types,
            |v, pos, _, cx| {
                let ix = v.type_ix.get(pos).copied().unwrap_or(0);
                v.set_type(ix, cx);
            },
            cx,
        );
        let preview = if name.is_empty() {
            "People will see it in the sidebar with a #.".to_owned()
        } else {
            format!("People will see it as #{name}.")
        };
        let category = self.category.unwrap_or("No category");
        div()
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S1_5))
                    .child(form::field(
                        "Channel name",
                        self.channel_name.clone(),
                        &theme,
                    ))
                    .child(form::rules("channel-rules", "Name rules", &rules, &theme))
                    .child(form::hint("channel-preview", preview, &theme)),
            )
            .child(form::field("Type", types, &theme))
            .child(form::field(
                "Category",
                div()
                    .relative()
                    .flex()
                    .child(
                        select_button(
                            "channel-category",
                            "Category",
                            category,
                            &self.category_button,
                            &theme,
                        )
                        .aria_expanded(self.menu.is_open())
                        .on_click(cx.listener(|v, _, w, cx| v.open_categories(w, cx))),
                    )
                    .child(self.category_at.track()),
                &theme,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(space::S1))
                    .child(
                        switch(
                            "channel-private",
                            "Private channel",
                            self.private,
                            &self.private_switch,
                        )
                        .disabled(!PRIVATE_AVAILABLE)
                        .on_click(cx.listener(|v, _, _, cx| v.toggle_private(cx))),
                    )
                    .child(form::hint(
                        "channel-private-hint",
                        if !PRIVATE_AVAILABLE {
                            "Private channels are coming soon. For now everyone in the workspace can find and join it."
                        } else if self.private {
                            "Only people you add can see it or find it."
                        } else {
                            "Everyone in the workspace can find and join it."
                        },
                        &theme,
                    )),
            )
    }

    fn category_form(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let name = self.category_name.read(cx).editor().plain_text();
        let rules = category_rules(&name);
        div()
            .flex()
            .flex_col()
            .gap(px(space::S1_5))
            .child(form::field(
                "Category name",
                self.category_name.clone(),
                &theme,
            ))
            .child(form::rules("category-rules", "Name rules", &rules, &theme))
            .child(form::hint(
                "category-hint",
                "Categories group channels in the sidebar. Add channels to it afterwards.",
                &theme,
            ))
    }
}

impl Render for CreateChannel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.tabs.sync(window);
        self.types.sync(window);
        let theme = cx.theme().clone();
        let labels: Vec<SharedString> = CreateKind::ALL
            .iter()
            .map(|k| SharedString::from(k.label()))
            .collect();
        let this = cx.entity().downgrade();
        let tab_list = focus::roving(
            tabs(
                "create-tabs",
                "Create",
                &labels,
                usize::from(self.kind == CreateKind::Category),
                &self.tabs,
                move |ix, _, cx| {
                    this.update(cx, |v, cx| {
                        v.set_kind(CreateKind::ALL[ix.min(1)], cx);
                    })
                    .ok();
                },
                &theme,
                window,
                cx,
            ),
            Axis::Horizontal,
            |v: &mut Self| &mut v.tabs,
            |v, ix, _, cx| v.set_kind(CreateKind::ALL[ix.min(1)], cx),
            cx,
        );
        let panel = tab_panel("create-panel", self.kind.label())
            .pt(px(space::S4))
            .map(|p| match self.kind {
                CreateKind::Channel => p.child(self.channel_form(cx).into_any_element()),
                CreateKind::Category => p.child(self.category_form(cx).into_any_element()),
            });
        screen::frame("overlays.create-channel", "the form", cx)
            .h_auto()
            .denied(
                "Creating channels needs the Manage channels permission. Ask a workspace admin.",
            )
            .child(
                div()
                    .id("create-channel")
                    .debug_selector(|| "create-channel".into())
                    .w(px(440.0))
                    .max_w_full()
                    .flex()
                    .flex_col()
                    .child(tab_list)
                    .child(panel),
            )
            .children(self.menu.render())
    }
}
