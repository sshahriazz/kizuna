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
//! (owner decision 2026-12-04). Live, the contract says what the server
//! offers ([`kizuna_session::ChannelKind::is_offered`]); the mock offers
//! text channels only.
//!
//! **A real workspace** ([`CreateChannel::for_workspace`], slice 5.1): the
//! server makes it. Names are checked as the server checks them (the
//! contract's rules and words), and against the workspace's real channels
//! and categories; the category menu lists its real categories. A channel
//! may have a topic. Who may create comes from the server: in a team every
//! member may create channels, in a community only Admins; categories are
//! Admins' in both. Someone who may not sees why instead of a form that
//! would be refused. The dialog's Create ([`CreateChannel::create_action`],
//! kept up to date by the shell) is unavailable until the name is right,
//! then says "Creating…" until the server answers (no second create
//! meanwhile) and keeps the dialog open: what the server says when it
//! refuses shows under the form and is read out at once; offline, it says
//! the channel is created when you're back. Made, the form says
//! [`CreateEvent::Done`] and the shell closes the dialog (the sidebar opens
//! the new channel).

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::*, px,
};
use kizuna_client_core::mock::{self as core, ChannelKind};
use kizuna_session::{
    BackendError, CommandId, Reply, Session, SessionEvent, Workspace, WorkspaceChannels, channels,
};
use kizuna_ui_kit::badge::{self, Tone};
use kizuna_ui_kit::button::ButtonStyle;
use kizuna_ui_kit::card::card;
use kizuna_ui_kit::choice::{radio_mark, select_button, switch, tab_panel, tabs};
use kizuna_ui_kit::focus::{self, Axis, RovingList};
use kizuna_ui_kit::menu::{ContextMenu, MenuEvent, MenuItem};
use kizuna_ui_kit::overlay::{DialogAction, Kind, Slot, TriggerBounds};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::status;
use kizuna_ui_kit::text;
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{ActiveTheme, TextEditor, TextEditorEvent, Theme, form};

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

/// Whether channels of `kind` can be created yet (mock: text only; live:
/// [`offered`]).
#[must_use]
pub fn type_available(kind: ChannelKind) -> bool {
    matches!(kind, ChannelKind::Text)
}

/// Whether a real server creates channels of `kind` now (the contract's,
/// through [`kizuna_session::ChannelKind::is_offered`]).
#[must_use]
pub fn offered(kind: ChannelKind) -> bool {
    use kizuna_session::ChannelKind as Live;
    match kind {
        ChannelKind::Text => Live::Text,
        ChannelKind::Forum => Live::Forum,
        ChannelKind::Announcement => Live::Announcement,
    }
    .is_offered()
}

/// Whether private channels can be created yet (slice 5.2; mock and live:
/// no).
pub const PRIVATE_AVAILABLE: bool = false;

/// The indexes into [`TYPES`] that can be chosen now, in order.
fn available_types(live: bool) -> Vec<usize> {
    TYPES
        .iter()
        .enumerate()
        .filter(|(_, (kind, ..))| {
            if live {
                offered(*kind)
            } else {
                type_available(*kind)
            }
        })
        .map(|(i, _)| i)
        .collect()
}

/// What was asked for (the sample's form).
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
    /// Enter in the name field: create (if valid). The sample's form.
    Submit,
    /// A real workspace's form: the server made it; close the dialog.
    Done,
}

/// The id of the dialog action that creates ([`CreateChannel::create_action`]).
pub const CREATE: &str = "create";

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

/// A real workspace's channel name's rules, against its channels (`None`:
/// not loaded yet, so not known to be taken).
fn live_channel_rules(name: &str, list: Option<&WorkspaceChannels>) -> [(&'static str, bool); 3] {
    let name = name.trim();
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
            filled && name.chars().count() <= channels::CHANNEL_NAME_MAX,
        ),
        (
            "Not used by another channel",
            filled && list.is_none_or(|l| l.channel_named(name).is_none()),
        ),
    ]
}

/// A real workspace's channel name as the server keeps it, or what is
/// wrong, in the contract's words.
fn live_channel_name(raw: &str, list: Option<&WorkspaceChannels>) -> Result<String, String> {
    let name = channels::channel_name(raw).map_err(str::to_owned)?;
    if list.is_some_and(|l| l.channel_named(&name).is_some()) {
        return Err(channels::channel_taken(&name));
    }
    Ok(name)
}

/// The category of `list` named `name`, case aside.
fn category_named<'a>(
    name: &str,
    list: Option<&'a WorkspaceChannels>,
) -> Option<&'a kizuna_session::Category> {
    let folded = name.to_lowercase();
    list?
        .categories
        .iter()
        .find(|c| c.name.to_lowercase() == folded)
}

/// A real workspace's category name's rules, against its categories.
fn live_category_rules(name: &str, list: Option<&WorkspaceChannels>) -> [(&'static str, bool); 2] {
    let name = name.trim();
    let filled = !name.is_empty();
    [
        (
            "50 characters or fewer",
            filled && name.chars().count() <= channels::CATEGORY_NAME_MAX,
        ),
        (
            "Not used by another category",
            filled && category_named(name, list).is_none(),
        ),
    ]
}

/// A real workspace's category name as the server keeps it, or what is
/// wrong, in the contract's words.
fn live_category_name(raw: &str, list: Option<&WorkspaceChannels>) -> Result<String, String> {
    let name = channels::category_name(raw).map_err(str::to_owned)?;
    if let Some(have) = category_named(&name, list) {
        return Err(channels::category_taken(&have.name));
    }
    Ok(name)
}

/// A real workspace's form: where it goes and how the create is doing.
struct Live {
    session: Option<Entity<Session>>,
    workspace_id: String,
    /// The chosen category's id (`None`: no category).
    category: Option<String>,
    /// The create waiting for the server.
    asking: Option<CommandId>,
    /// That create waits for the connection.
    queued: bool,
    /// Made: the dialog is closing.
    done: bool,
    /// What the server said when it refused.
    error: Option<SharedString>,
}

pub struct CreateChannel {
    kind: CreateKind,
    tabs: RovingList,
    channel_name: Entity<TextEditor>,
    category_name: Entity<TextEditor>,
    /// A real workspace's channel topic (optional).
    topic: Entity<TextEditor>,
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
    /// A real workspace's (`None`: the sample's).
    live: Option<Live>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<CreateEvent> for CreateChannel {}

impl Focusable for CreateChannel {
    /// The name field; the tab, when this person may not create what it
    /// is for (there is no field then).
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        if self.denied(cx).is_some() {
            return self.tabs.handle(self.tab_ix());
        }
        self.name_field().read(cx).focus_handle().clone()
    }
}

impl CreateChannel {
    /// The sample's form (samples and the simulation).
    pub fn new(kind: CreateKind, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::build(kind, None, window, cx)
    }

    /// The form for real `workspace` (see the module's notes): the server
    /// makes it. `category` (an id) is chosen for a channel, if the
    /// workspace has it.
    pub fn for_workspace(
        workspace: &Workspace,
        kind: CreateKind,
        category: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let session = kizuna_session::session(cx);
        if let Some(session) = &session {
            let id = workspace.id.clone();
            session.update(cx, |s, cx| {
                // The sidebar usually has them; otherwise ask.
                if !s.channels().loaded(&id) && !s.channels().fetching(&id) {
                    s.fetch_channels(id, cx);
                }
            });
        }
        let live = Live {
            session,
            workspace_id: workspace.id.clone(),
            category,
            asking: None,
            queued: false,
            done: false,
            error: None,
        };
        let mut this = Self::build(kind, Some(live), window, cx);
        this.forget_lost_category(cx);
        if let Some(session) = this.live.as_ref().and_then(|l| l.session.clone()) {
            let heard = cx.subscribe_in(
                &session,
                window,
                |view, _, event: &SessionEvent, window, cx| {
                    view.heard(event, window, cx);
                },
            );
            this._subscriptions.push(heard);
        }
        this
    }

    fn build(
        kind: CreateKind,
        live: Option<Live>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let channel_name =
            cx.new(|cx| TextEditor::single_line("Channel name", cx).placeholder("e.g. plan-2027"));
        let category_name =
            cx.new(|cx| TextEditor::single_line("Category name", cx).placeholder("e.g. Projects"));
        let topic = cx
            .new(|cx| TextEditor::single_line("Topic", cx).placeholder("What it's for (optional)"));
        let on_name = |kind: CreateKind| {
            move |view: &mut Self,
                  field: &Entity<TextEditor>,
                  event: &TextEditorEvent,
                  _: &mut Window,
                  cx: &mut Context<Self>| match event {
                TextEditorEvent::Changed => {
                    if let Some(live) = &mut view.live {
                        live.error = None;
                    }
                    let name = field.read(cx).editor().plain_text();
                    let error = view.name_error(kind, &name, cx).map(SharedString::from);
                    field.update(cx, |f, cx| f.set_error(error, cx));
                    cx.notify();
                }
                TextEditorEvent::Submit => view.submit(cx),
            }
        };
        let on_channel = cx.subscribe_in(&channel_name, window, on_name(CreateKind::Channel));
        let on_category = cx.subscribe_in(&category_name, window, on_name(CreateKind::Category));
        let on_topic = cx.subscribe_in(
            &topic,
            window,
            |view, field, event: &TextEditorEvent, _, cx| match event {
                TextEditorEvent::Changed => {
                    if let Some(live) = &mut view.live {
                        live.error = None;
                    }
                    let long =
                        field.read(cx).editor().plain_text().chars().count() > channels::TOPIC_MAX;
                    let error = long.then_some(SharedString::from(channels::TOPIC_TOO_LONG));
                    field.update(cx, |f, cx| f.set_error(error, cx));
                    cx.notify();
                }
                TextEditorEvent::Submit => view.submit(cx),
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
        let type_ix = available_types(live.is_some());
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
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        Self {
            kind,
            tabs,
            channel_name,
            category_name,
            topic,
            channel_type: type_ix.first().copied().unwrap_or(0),
            types,
            type_ix,
            category: live.is_none().then(|| core::CATEGORIES[0].name),
            category_button: stop(cx),
            category_at: TriggerBounds::default(),
            private: false,
            private_switch: stop(cx),
            menu: Slot::default(),
            live,
            _subscriptions: vec![on_channel, on_category, on_topic],
        }
    }

    fn name_field(&self) -> &Entity<TextEditor> {
        match self.kind {
            CreateKind::Channel => &self.channel_name,
            CreateKind::Category => &self.category_name,
        }
    }

    fn tab_ix(&self) -> usize {
        usize::from(self.kind == CreateKind::Category)
    }

    /// What is wrong with `name` for `kind` (nothing while it is empty).
    fn name_error(&self, kind: CreateKind, name: &str, cx: &App) -> Option<String> {
        if self.live.is_none() {
            return match kind {
                CreateKind::Channel => channel_error(name),
                CreateKind::Category => category_error(name),
            };
        }
        if name.trim().is_empty() {
            return None;
        }
        let list = self.list(cx);
        match kind {
            CreateKind::Channel => live_channel_name(name, list).err(),
            CreateKind::Category => live_category_name(name, list).err(),
        }
    }

    /// A real workspace's channels and categories, once the server has
    /// said.
    fn list<'a>(&self, cx: &'a App) -> Option<&'a WorkspaceChannels> {
        let live = self.live.as_ref()?;
        live.session
            .as_ref()?
            .read(cx)
            .channels()
            .get(&live.workspace_id)
    }

    /// Whether this is a real workspace's form.
    #[must_use]
    pub fn is_live(&self) -> bool {
        self.live.is_some()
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

    /// A real workspace's: what the server said when it refused.
    #[must_use]
    pub fn server_error(&self) -> Option<&SharedString> {
        self.live.as_ref().and_then(|l| l.error.as_ref())
    }

    /// A real workspace's: why this person may not create what the tab is
    /// for, in the server's words (nothing until the server has said, or
    /// when they may).
    #[must_use]
    pub fn denied(&self, cx: &App) -> Option<&'static str> {
        self.live.as_ref()?;
        let list = self.list(cx)?;
        match self.kind {
            CreateKind::Channel if !list.may_create_channels => Some(channels::NO_CHANNELS),
            CreateKind::Category if !list.may_create_categories => Some(channels::NO_CATEGORIES),
            _ => None,
        }
    }

    /// A create is waiting for the server.
    #[must_use]
    pub fn creating(&self) -> bool {
        self.live.as_ref().is_some_and(|l| l.asking.is_some())
    }

    #[must_use]
    pub fn channel_type(&self) -> ChannelKind {
        TYPES[self.channel_type].0
    }

    /// The sample's chosen category.
    #[must_use]
    pub fn category(&self) -> Option<&'static str> {
        self.category
    }

    /// A real workspace's chosen category (its id).
    #[must_use]
    pub fn category_id(&self) -> Option<&str> {
        self.live.as_ref().and_then(|l| l.category.as_deref())
    }

    /// The topic typed (a real workspace's channel).
    #[must_use]
    pub fn topic(&self, cx: &App) -> String {
        self.topic.read(cx).editor().plain_text()
    }

    #[must_use]
    pub fn private(&self) -> bool {
        self.private
    }

    #[must_use]
    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    /// Whether the name meets every rule (and, live, the topic fits).
    #[must_use]
    pub fn valid(&self, cx: &App) -> bool {
        let name = self.name(cx);
        if self.live.is_none() {
            return match self.kind {
                CreateKind::Channel => channel_rules(&name).iter().all(|(_, met)| *met),
                CreateKind::Category => category_rules(&name).iter().all(|(_, met)| *met),
            };
        }
        let list = self.list(cx);
        match self.kind {
            CreateKind::Channel => {
                live_channel_name(&name, list).is_ok()
                    && self.topic(cx).chars().count() <= channels::TOPIC_MAX
            }
            CreateKind::Category => live_category_name(&name, list).is_ok(),
        }
    }

    /// A real workspace's Create can go: the server has said this person
    /// may, the name is right, and nothing is on its way.
    #[must_use]
    pub fn can_create(&self, cx: &App) -> bool {
        self.live
            .as_ref()
            .is_some_and(|l| l.session.is_some() && l.asking.is_none() && !l.done)
            && self.list(cx).is_some()
            && self.denied(cx).is_none()
            && self.valid(cx)
    }

    /// What to create, when valid (the sample's form).
    #[must_use]
    pub fn result(&self, cx: &App) -> Option<Created> {
        if self.live.is_some() || !self.valid(cx) {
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

    /// A real workspace's: chooses category `id` (`None`: no category);
    /// only one the workspace has.
    pub fn set_category_id(&mut self, id: Option<&str>, cx: &mut Context<Self>) {
        let found = id.and_then(|id| self.list(cx)?.category(id).map(|c| c.id.clone()));
        if let Some(live) = &mut self.live {
            live.category = found;
            live.error = None;
            cx.notify();
        }
    }

    /// Enter in a field: the sample's form tells the shell; a real
    /// workspace's creates.
    fn submit(&mut self, cx: &mut Context<Self>) {
        if self.live.is_some() {
            self.create(cx);
        } else {
            cx.emit(CreateEvent::Submit);
        }
    }

    /// A real workspace's: asks the server to make it (one at a time).
    pub fn create(&mut self, cx: &mut Context<Self>) {
        if !self.can_create(cx) {
            return;
        }
        let list = self.list(cx);
        let raw = self.name(cx);
        let (name, said) = match self.kind {
            CreateKind::Channel => match live_channel_name(&raw, list) {
                Ok(n) => (n.clone(), format!("Creating #{n}…")),
                Err(_) => return,
            },
            CreateKind::Category => match live_category_name(&raw, list) {
                Ok(n) => (n.clone(), format!("Creating the {n} category…")),
                Err(_) => return,
            },
        };
        let topic = self.topic(cx).trim().to_owned();
        let kind = self.kind;
        let Some(live) = &mut self.live else {
            return;
        };
        let Some(session) = live.session.clone() else {
            return;
        };
        let workspace = live.workspace_id.clone();
        let category = live.category.clone();
        let id = session.update(cx, |s, cx| match kind {
            CreateKind::Channel => s.create_channel(workspace, name, category, topic, cx),
            CreateKind::Category => s.create_category(workspace, name, cx),
        });
        live.asking = Some(id);
        live.queued = false;
        live.error = None;
        self.announce(said, false, cx);
        cx.notify();
    }

    /// A real workspace's dialog action [`CREATE`], as it should be now:
    /// unavailable until [`CreateChannel::can_create`], "Creating…" (busy)
    /// while the server makes it; it keeps the dialog open, so what the
    /// server says stays in view (the form says [`CreateEvent::Done`] once
    /// made). Pressed, call [`CreateChannel::create`].
    #[must_use]
    pub fn create_action(&self, cx: &App) -> DialogAction {
        let busy = self.creating();
        DialogAction::new(
            CREATE,
            if busy { "Creating…" } else { "Create" },
            ButtonStyle::Primary,
        )
        .keeps_open()
        .loading(busy)
        .disabled(!busy && !self.can_create(cx))
    }

    /// The session's news: the answer to a create, or the workspace's
    /// channels changing (names taken, who may create).
    fn heard(&mut self, event: &SessionEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(live) = &mut self.live else {
            return;
        };
        let asked = live.asking;
        match event {
            SessionEvent::Queued(id) if asked == Some(*id) => {
                live.queued = true;
                self.announce(
                    "You're offline. It's created when you're back online.",
                    false,
                    cx,
                );
                cx.notify();
            }
            SessionEvent::Reply(id, result) if asked == Some(*id) => {
                live.asking = None;
                live.queued = false;
                let said = match result {
                    Ok(Reply::ChannelCreated(c)) => Ok(format!("Created #{}.", c.name)),
                    Ok(Reply::CategoryCreated(c)) => {
                        Ok(format!("Created the {} category.", c.name))
                    }
                    Ok(_) => Err("The server's answer wasn't understood. Try again.".to_owned()),
                    Err(BackendError::RateLimited { .. }) => {
                        Err("You're creating too fast. Try again in a moment.".to_owned())
                    }
                    Err(BackendError::Server(why)) => Err(why.clone()),
                };
                match said {
                    Ok(said) => {
                        live.done = true;
                        self.announce(said, false, cx);
                        cx.emit(CreateEvent::Done);
                    }
                    Err(why) => {
                        live.error = Some(why.clone().into());
                        self.announce(why, true, cx);
                    }
                }
                cx.notify();
            }
            SessionEvent::Channels { workspace } if *workspace == live.workspace_id => {
                if live.done {
                    return;
                }
                self.forget_lost_category(cx);
                self.recheck(window, cx);
            }
            _ => {}
        }
    }

    /// A chosen category the workspace (now loaded) doesn't have is
    /// dropped.
    fn forget_lost_category(&mut self, cx: &mut Context<Self>) {
        let keep = match (self.category_id(), self.list(cx)) {
            (Some(id), Some(list)) => list.category(id).is_some(),
            _ => true,
        };
        if !keep && let Some(live) = &mut self.live {
            live.category = None;
        }
    }

    /// The workspace's channels changed: the names are checked again, and
    /// focus leaves a field that is no longer shown.
    fn recheck(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (kind, field) in [
            (CreateKind::Channel, self.channel_name.clone()),
            (CreateKind::Category, self.category_name.clone()),
        ] {
            let name = field.read(cx).editor().plain_text();
            let error = self.name_error(kind, &name, cx).map(SharedString::from);
            field.update(cx, |f, cx| f.set_error(error, cx));
        }
        if self.denied(cx).is_some() && self.name_field().read(cx).focus_handle().is_focused(window)
        {
            let tab = self.tabs.handle(self.tab_ix());
            window.focus(&tab, cx);
        }
        cx.notify();
    }

    /// Tells screen readers `text` (the session reads it out).
    fn announce(&self, text: impl Into<SharedString>, urgent: bool, cx: &mut Context<Self>) {
        if let Some(session) = self.live.as_ref().and_then(|l| l.session.clone()) {
            let text = text.into();
            session.update(cx, |s, cx| s.announce(text, urgent, cx));
        }
    }

    /// The category menu's items and the label of what is chosen.
    fn category_items(&self, cx: &App) -> (Vec<MenuItem>, SharedString) {
        if self.live.is_none() {
            let current = self.category;
            let mut items = vec![MenuItem::new("none", "No category").checked(current.is_none())];
            items.extend(
                core::CATEGORIES
                    .iter()
                    .map(|c| MenuItem::new(c.name, c.name).checked(current == Some(c.name))),
            );
            return (items, current.unwrap_or("No category").into());
        }
        let current = self.category_id();
        let list = self.list(cx);
        let mut items = vec![MenuItem::new("none", "No category").checked(current.is_none())];
        items.extend(list.into_iter().flat_map(|l| &l.categories).map(|c| {
            MenuItem::new(c.id.clone(), c.name.clone()).checked(current == Some(c.id.as_str()))
        }));
        let label = current
            .and_then(|id| list?.category(id))
            .map_or_else(|| "No category".into(), |c| c.name.clone().into());
        (items, label)
    }

    fn open_categories(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.category_at.get();
        let (items, _) = self.category_items(cx);
        let menu = self.menu.open(
            Kind::Menu,
            |v: &mut Self| &mut v.menu,
            move |window, cx| ContextMenu::below("Category", items, at, window, cx),
            window,
            cx,
        );
        let picked = cx.subscribe_in(&menu, window, |v, _, e: &MenuEvent, window, cx| {
            let MenuEvent::Pick(id) = e;
            if v.live.is_some() {
                v.set_category_id(Some(id.as_ref()), cx);
            } else {
                v.category = core::CATEGORIES
                    .iter()
                    .find(|c| c.name == id.as_ref())
                    .map(|c| c.name);
            }
            v.menu.close(window, cx);
            cx.notify();
        });
        self.menu.keep(picked);
    }

    fn channel_form(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let name = self.channel_name.read(cx).editor().plain_text();
        let rules = if self.live.is_some() {
            live_channel_rules(&name, self.list(cx))
        } else {
            channel_rules(&name)
        };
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
        let shown = name.trim();
        let preview = if shown.is_empty() {
            "People will see it in the sidebar with a #.".to_owned()
        } else {
            format!("People will see it as #{shown}.")
        };
        let (_, category) = self.category_items(cx);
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
            .when(self.live.is_some(), |d| {
                d.child(form::field("Topic", self.topic.clone(), &theme))
            })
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
        let rules = if self.live.is_some() {
            live_category_rules(&name, self.list(cx))
        } else {
            category_rules(&name)
        };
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

    /// A real workspace's line under the form: what is happening, or what
    /// the server said.
    fn live_status(&self, cx: &App) -> (SharedString, Tone) {
        let Some(live) = &self.live else {
            return (SharedString::default(), Tone::Neutral);
        };
        if let Some(why) = &live.error {
            return (why.clone(), Tone::Danger);
        }
        if live.asking.is_some() {
            let said = if live.queued {
                "You're offline. It's created when you're back online."
            } else {
                "Creating…"
            };
            return (said.into(), Tone::Neutral);
        }
        let Some(session) = &live.session else {
            return (
                "Creating channels needs a connection to your server.".into(),
                Tone::Neutral,
            );
        };
        let store = session.read(cx).channels();
        if store.get(&live.workspace_id).is_some() {
            return (SharedString::default(), Tone::Neutral);
        }
        match store.error(&live.workspace_id) {
            Some(why) => (
                format!("Couldn't load this workspace's channels: {why}").into(),
                Tone::Danger,
            ),
            None => ("Loading this workspace's channels…".into(), Tone::Neutral),
        }
    }

    /// A real workspace's status line: what is happening, or what the
    /// server said.
    fn live_line(&self, theme: &Theme, cx: &App) -> gpui::Div {
        let (line, tone) = self.live_status(cx);
        div()
            .pt(px(space::S4))
            .child(status::live_line("create-status", line, tone, theme))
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
                self.tab_ix(),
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
        let denied = self.denied(cx);
        let panel = tab_panel("create-panel", self.kind.label())
            .pt(px(space::S4))
            .map(|p| match (denied, self.kind) {
                // Instead of a form the server would refuse: why not.
                (Some(why), _) => {
                    p.child(text::readable("create-denied", why, text::muted, &theme))
                }
                (None, CreateKind::Channel) => p.child(self.channel_form(cx).into_any_element()),
                (None, CreateKind::Category) => p.child(self.category_form(cx).into_any_element()),
            });
        let footer = self.live.is_some().then(|| self.live_line(&theme, cx));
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
                    .child(panel)
                    .children(footer),
            )
            .children(self.menu.render())
    }
}
