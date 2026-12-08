//! Invite modal (§6.3 "Overlays"): the content of the "Invite people"
//! dialog. The workspace's invite link with "Copy link", how long it lasts
//! and how often it can be used, and invites to people on the server by
//! username (each added one shows as a chip that removes it).
//!
//! Keys: "Copy link", "Expires after" and "Max uses" (menus), then the
//! username field (↑ ↓ move through the matches, Enter adds or removes the
//! highlighted one), then the chips.
//!
//! **A real workspace** ([`InviteForm::for_workspace`], slice 4.2): the
//! server makes the link. Expires and Max uses offer the contract's
//! choices, starting from the workspace kind's defaults (a team 7 days and
//! 25 uses, a community 7 days and no limit); "Create link" asks the
//! server ("Creating…" meanwhile), then the link shows with "Copy link".
//! Other choices afterwards make "Create new link". What the server says
//! when it refuses shows under the form and is read out. Inviting by
//! username arrives with slice 4.7: shown, but **Coming soon** and
//! unavailable, without the made-up people.

use std::time::Duration;

use gpui::{
    App, AppContext as _, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Task, Window, div, prelude::*, px,
};
use kizuna_client_core::mock as core;
use kizuna_session::{
    BackendError, CommandId, Reply, Session, SessionEvent, Workspace, invite_defaults, invites,
};
use kizuna_ui_kit::avatar::avatar;
use kizuna_ui_kit::badge::{self, Tone};
use kizuna_ui_kit::button::{ButtonStyle, button};
use kizuna_ui_kit::chip::removable_chip;
use kizuna_ui_kit::choice::{check_mark, select_button};
use kizuna_ui_kit::focus::{self, Step};
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::list_item;
use kizuna_ui_kit::menu::{ContextMenu, ListBox, MenuEvent, MenuItem};
use kizuna_ui_kit::overlay::{Kind, Slot, TriggerBounds};
use kizuna_ui_kit::screen;
use kizuna_ui_kit::scroll::ContainScroll;
use kizuna_ui_kit::status::{self, divider};
use kizuna_ui_kit::text;
use kizuna_ui_kit::text_editor::{MoveDown, MoveUp};
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::{ActiveTheme, TextEditor, TextEditorEvent, Theme, form};

use crate::COMING_SOON;
use crate::mock::{self, INVITE_LINK};

/// What a real workspace's form says about inviting by username, which
/// arrives later (slice 4.7).
pub const BY_USERNAME_SOON: &str =
    "Inviting people by username is coming soon. Share the link for now.";

/// How long the link and invites last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Expiry {
    HalfHour,
    Hour,
    Day,
    #[default]
    Week,
    Never,
}

impl Expiry {
    pub const ALL: [Self; 5] = [
        Self::HalfHour,
        Self::Hour,
        Self::Day,
        Self::Week,
        Self::Never,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::HalfHour => "30 minutes",
            Self::Hour => "1 hour",
            Self::Day => "1 day",
            Self::Week => "7 days",
            Self::Never => "Never",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::HalfHour => "30m",
            Self::Hour => "1h",
            Self::Day => "1d",
            Self::Week => "7d",
            Self::Never => "never",
        }
    }

    /// "expires after 7 days", "never expires".
    fn phrase(self) -> String {
        match self {
            Self::Never => "never expires".to_owned(),
            e => format!("expires after {}", e.label()),
        }
    }
}

/// How many times the link can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MaxUses {
    #[default]
    NoLimit,
    Uses(u32),
}

impl MaxUses {
    pub const ALL: [Self; 6] = [
        Self::NoLimit,
        Self::Uses(1),
        Self::Uses(5),
        Self::Uses(10),
        Self::Uses(25),
        Self::Uses(100),
    ];

    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::NoLimit => "No limit".to_owned(),
            Self::Uses(1) => "1 use".to_owned(),
            Self::Uses(n) => format!("{n} uses"),
        }
    }

    fn id(self) -> String {
        match self {
            Self::NoLimit => "none".to_owned(),
            Self::Uses(n) => n.to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InviteEvent {
    /// The invitees or settings changed (the summary with them).
    Changed,
}

/// Which select's menu is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Select {
    Expiry,
    Uses,
}

pub struct InviteForm {
    copy_button: FocusHandle,
    copied: bool,
    _revert: Option<Task<()>>,
    expiry: Expiry,
    expiry_button: FocusHandle,
    expiry_at: TriggerBounds,
    max_uses: MaxUses,
    uses_button: FocusHandle,
    uses_at: TriggerBounds,
    menu: Slot<ContextMenu>,
    field: Entity<TextEditor>,
    options: ListBox,
    invitees: Vec<&'static str>,
    chips: Vec<(&'static str, FocusHandle)>,
    /// A real workspace's link (`None`: the made-up one).
    live: Option<Live>,
    _subscriptions: Vec<Subscription>,
}

/// A real workspace's invite link, made by the server.
struct Live {
    session: Option<Entity<Session>>,
    workspace_id: String,
    workspace_name: String,
    /// Chosen: seconds it lasts (0 never) and most uses (0 no limit).
    expires_in_s: u32,
    max_uses: u32,
    /// The create waiting for the server, with the choices it asked for.
    asking: Option<(CommandId, u32, u32)>,
    /// That create waits for the connection.
    queued: bool,
    made: Option<Made>,
    error: Option<SharedString>,
}

/// A link the server made, with the choices it was made with.
struct Made {
    link: String,
    expires_in_s: u32,
    max_uses: u32,
}

impl Live {
    /// A link made with the choices shown now.
    fn current(&self) -> Option<&Made> {
        self.made
            .as_ref()
            .filter(|m| (m.expires_in_s, m.max_uses) == (self.expires_in_s, self.max_uses))
    }

    fn summary(&self) -> String {
        let lasts = lasts(self.expires_in_s, self.max_uses);
        if self.asking.is_some() {
            return if self.queued {
                "You're offline. The link is created when you're back online.".to_owned()
            } else {
                "Creating the link…".to_owned()
            };
        }
        match (&self.made, self.current()) {
            (_, Some(_)) => format!("The link is ready to share. {lasts}"),
            (Some(_), None) => {
                format!("You changed the choices. Create a new link to use them. {lasts}")
            }
            (None, _) => format!("Create the link, then share it. {lasts}"),
        }
    }
}

/// How long a link with these choices works: "It expires after 7 days or
/// 25 uses, whichever comes first."
fn lasts(expires_in_s: u32, max_uses: u32) -> String {
    let after = invites::expiry_label(expires_in_s);
    let uses = invites::max_uses_label(max_uses);
    match (expires_in_s, max_uses) {
        (0, 0) => "It never expires and has no use limit.".to_owned(),
        (_, 0) => format!("It expires after {after}."),
        (0, _) => format!("It never expires and stops after {uses}."),
        _ => format!("It expires after {after} or {uses}, whichever comes first."),
    }
}

impl EventEmitter<InviteEvent> for InviteForm {}

impl Focusable for InviteForm {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.copy_button.clone()
    }
}

fn items(selected: &[&str]) -> Vec<MenuItem> {
    mock::CANDIDATES
        .iter()
        .map(|p| {
            MenuItem::new(p.username, p.name)
                .detail(format!("@{}", p.username))
                .keywords(&[p.username])
                .checked(selected.contains(&p.username))
        })
        .collect()
}

impl InviteForm {
    /// The made-up workspace's form (samples and the simulation).
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            TextEditor::single_line("Invite by username", cx)
                .placeholder("Type a username")
                .pass_arrows()
        });
        let typed = cx.subscribe_in(
            &field,
            window,
            |view, field, event: &TextEditorEvent, _, cx| match event {
                TextEditorEvent::Changed => {
                    let query = field.read(cx).editor().plain_text();
                    view.options.set_query(query.trim().trim_start_matches('@'));
                    cx.notify();
                }
                TextEditorEvent::Submit => view.toggle_active(cx),
            },
        );
        Self::build(field, ListBox::new(items(&[]), ""), vec![typed], None, cx)
    }

    /// The form for real `workspace`: the server makes its link (see the
    /// module's notes). Starts from the defaults of the workspace's kind.
    pub fn for_workspace(workspace: &Workspace, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            TextEditor::single_line("Invite by username", cx)
                .placeholder(COMING_SOON)
                .disabled(true)
        });
        let session = kizuna_session::session(cx);
        let heard = session
            .as_ref()
            .map(|s| cx.subscribe(s, |view, _, event: &SessionEvent, cx| view.heard(event, cx)));
        let (expires_in_s, max_uses) = invite_defaults(workspace.kind);
        let live = Live {
            session,
            workspace_id: workspace.id.clone(),
            workspace_name: workspace.name.clone(),
            expires_in_s,
            max_uses,
            asking: None,
            queued: false,
            made: None,
            error: None,
        };
        Self::build(
            field,
            ListBox::new(Vec::new(), ""),
            heard.into_iter().collect(),
            Some(live),
            cx,
        )
    }

    fn build(
        field: Entity<TextEditor>,
        options: ListBox,
        subscriptions: Vec<Subscription>,
        live: Option<Live>,
        cx: &mut Context<Self>,
    ) -> Self {
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        Self {
            copy_button: stop(cx),
            copied: false,
            _revert: None,
            expiry: Expiry::default(),
            expiry_button: stop(cx),
            expiry_at: TriggerBounds::default(),
            max_uses: MaxUses::default(),
            uses_button: stop(cx),
            uses_at: TriggerBounds::default(),
            menu: Slot::default(),
            field,
            options,
            invitees: Vec::new(),
            chips: Vec::new(),
            live,
            _subscriptions: subscriptions,
        }
    }

    /// Whether this is a real workspace's form.
    #[must_use]
    pub fn is_live(&self) -> bool {
        self.live.is_some()
    }

    /// A real workspace's choices: (seconds the link lasts, most uses), 0
    /// meaning never and no limit.
    #[must_use]
    pub fn link_choices(&self) -> Option<(u32, u32)> {
        self.live.as_ref().map(|l| (l.expires_in_s, l.max_uses))
    }

    /// Chooses for a real workspace's next link; only the contract's
    /// choices ([`invites::EXPIRY_CHOICES`], [`invites::MAX_USES_CHOICES`])
    /// are taken.
    pub fn set_link_choices(&mut self, expires_in_s: u32, max_uses: u32, cx: &mut Context<Self>) {
        let Some(live) = &mut self.live else {
            return;
        };
        if !invites::EXPIRY_CHOICES.contains(&expires_in_s)
            || !invites::MAX_USES_CHOICES.contains(&max_uses)
        {
            return;
        }
        live.expires_in_s = expires_in_s;
        live.max_uses = max_uses;
        live.error = None;
        cx.emit(InviteEvent::Changed);
        cx.notify();
    }

    /// The link the server made for the choices shown (a real workspace).
    #[must_use]
    pub fn link(&self) -> Option<&str> {
        self.live
            .as_ref()
            .and_then(Live::current)
            .map(|m| m.link.as_str())
    }

    /// A link is being made.
    #[must_use]
    pub fn creating(&self) -> bool {
        self.live.as_ref().is_some_and(|l| l.asking.is_some())
    }

    /// Why the server didn't make the link, as it said.
    #[must_use]
    pub fn error(&self) -> Option<&SharedString> {
        self.live.as_ref().and_then(|l| l.error.as_ref())
    }

    /// Asks the server for a link with the choices shown (a real
    /// workspace; one at a time).
    pub fn create_link(&mut self, cx: &mut Context<Self>) {
        let Some(live) = &mut self.live else {
            return;
        };
        if live.asking.is_some() {
            return;
        }
        let Some(session) = live.session.clone() else {
            live.error = Some("Invites need a connection to your server.".into());
            cx.notify();
            return;
        };
        let (workspace, expires, uses) =
            (live.workspace_id.clone(), live.expires_in_s, live.max_uses);
        let id = session.update(cx, |s, cx| s.create_invite(workspace, expires, uses, cx));
        live.asking = Some((id, expires, uses));
        live.queued = false;
        live.error = None;
        self.announce("Creating the invite link…", false, cx);
        cx.notify();
    }

    /// The session's answer to a create.
    fn heard(&mut self, event: &SessionEvent, cx: &mut Context<Self>) {
        let Some(live) = &mut self.live else {
            return;
        };
        let asked = live.asking.map(|(id, ..)| id);
        match event {
            SessionEvent::Queued(id) if asked == Some(*id) => {
                live.queued = true;
                cx.notify();
            }
            SessionEvent::Reply(id, result) if asked == Some(*id) => {
                let Some((_, expires_in_s, max_uses)) = live.asking.take() else {
                    return;
                };
                live.queued = false;
                let said = match result {
                    Ok(Reply::Invite(invite)) => {
                        let link = live
                            .session
                            .as_ref()
                            .and_then(|s| s.read(cx).invite_link(&invite.code))
                            .unwrap_or_else(|| invites::display_code(&invite.code));
                        live.made = Some(Made {
                            link,
                            expires_in_s,
                            max_uses,
                        });
                        live.error = None;
                        Ok(format!(
                            "Invite link ready. {}",
                            lasts(expires_in_s, max_uses)
                        ))
                    }
                    Ok(_) => Err("The server's answer wasn't understood. Try again.".to_owned()),
                    Err(BackendError::RateLimited { .. }) => {
                        Err("You're creating links too fast. Try again in a moment.".to_owned())
                    }
                    Err(BackendError::Server(why)) => Err(why.clone()),
                };
                match said {
                    Ok(said) => {
                        // A new link isn't copied yet.
                        self.copied = false;
                        self.announce(said, false, cx);
                    }
                    Err(why) => {
                        live.error = Some(why.clone().into());
                        self.announce(why, true, cx);
                    }
                }
                cx.emit(InviteEvent::Changed);
                cx.notify();
            }
            _ => {}
        }
    }

    /// Tells screen readers `text` (the session reads it out).
    fn announce(&self, text: impl Into<SharedString>, urgent: bool, cx: &mut Context<Self>) {
        if let Some(session) = self.live.as_ref().and_then(|l| l.session.clone()) {
            let text = text.into();
            session.update(cx, |s, cx| s.announce(text, urgent, cx));
        }
    }

    /// The usernames invited, in order.
    #[must_use]
    pub fn invitees(&self) -> &[&'static str] {
        &self.invitees
    }

    #[must_use]
    pub fn expiry(&self) -> Expiry {
        self.expiry
    }

    #[must_use]
    pub fn max_uses(&self) -> MaxUses {
        self.max_uses
    }

    /// Whether "Copy link" just copied.
    #[must_use]
    pub fn copied(&self) -> bool {
        self.copied
    }

    #[must_use]
    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    /// The highlighted match.
    #[must_use]
    pub fn active(&self) -> Option<&'static str> {
        let id = self.options.active()?.id.clone();
        mock::candidate(&id).map(|c| c.username)
    }

    /// What "Send invites" does: "Sends invites to Rafael Costa and Zara
    /// Ali. They expire after 7 days."
    #[must_use]
    pub fn summary(&self) -> String {
        if let Some(live) = &self.live {
            return live.summary();
        }
        let names: Vec<&str> = self
            .invitees
            .iter()
            .filter_map(|u| mock::candidate(u).map(|c| c.name))
            .collect();
        let expiry = self.expiry.phrase();
        match names.split_last() {
            None => format!(
                "Add people by username, or share the link. The link {expiry}{}.",
                match self.max_uses {
                    MaxUses::NoLimit => String::new(),
                    m => format!(" or after {}", m.label()),
                }
            ),
            Some((only, [])) => format!("Sends an invite to {only}. It {expiry}."),
            Some((last, rest)) => format!(
                "Sends invites to {} and {last}. Each {expiry}.",
                rest.join(", ")
            ),
        }
    }

    /// Puts the link on the clipboard; the button says "Copied" for a while.
    /// A real workspace's: the link the server made, if any; and it is
    /// read out.
    pub fn copy_link(&mut self, cx: &mut Context<Self>) {
        let link = match &self.live {
            None => INVITE_LINK.to_owned(),
            Some(live) => match live.current() {
                Some(made) => made.link.clone(),
                None => return,
            },
        };
        cx.write_to_clipboard(ClipboardItem::new_string(link));
        self.announce("Invite link copied.", false, cx);
        self.copied = true;
        self._revert = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            this.update(cx, |v, cx| {
                v.copied = false;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    pub fn set_expiry(&mut self, expiry: Expiry, cx: &mut Context<Self>) {
        self.expiry = expiry;
        cx.emit(InviteEvent::Changed);
        cx.notify();
    }

    pub fn set_max_uses(&mut self, uses: MaxUses, cx: &mut Context<Self>) {
        self.max_uses = uses;
        cx.emit(InviteEvent::Changed);
        cx.notify();
    }

    /// Adds `username`, or takes them off.
    /// Not for a real workspace yet (slice 4.7).
    pub fn toggle(&mut self, username: &'static str, cx: &mut Context<Self>) {
        if self.live.is_some() {
            return;
        }
        if let Some(at) = self.invitees.iter().position(|u| *u == username) {
            self.invitees.remove(at);
            self.chips.retain(|(u, _)| *u != username);
        } else {
            self.invitees.push(username);
            self.chips
                .push((username, cx.focus_handle().tab_stop(true)));
        }
        let pos = self.options.active_pos();
        let query = self.options.query().to_owned();
        self.options.set_items(items(&self.invitees), &query);
        self.options.select(pos);
        cx.emit(InviteEvent::Changed);
        cx.notify();
    }

    fn toggle_active(&mut self, cx: &mut Context<Self>) {
        let Some(username) = self.active() else {
            return;
        };
        self.toggle(username, cx);
        if !self.options.query().is_empty() {
            self.field
                .update(cx, |t, cx| t.update_editor(cx, |e| e.clear()));
            self.options.set_query("");
        }
    }

    fn remove_chip(&mut self, username: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle(username, cx);
        let field = self.field.read(cx).focus_handle().clone();
        window.focus(&field, cx);
    }

    /// What a select shows now.
    fn select_value(&self, which: Select) -> String {
        match (&self.live, which) {
            (Some(l), Select::Expiry) => invites::expiry_label(l.expires_in_s),
            (Some(l), Select::Uses) => invites::max_uses_label(l.max_uses),
            (None, Select::Expiry) => self.expiry.label().to_owned(),
            (None, Select::Uses) => self.max_uses.label(),
        }
    }

    /// A select's menu: a real workspace's offers the contract's choices.
    fn select_items(&self, which: Select) -> Vec<MenuItem> {
        match (&self.live, which) {
            (Some(l), Select::Expiry) => invites::EXPIRY_CHOICES
                .iter()
                .map(|&s| {
                    MenuItem::new(s.to_string(), invites::expiry_label(s))
                        .checked(s == l.expires_in_s)
                })
                .collect(),
            (Some(l), Select::Uses) => invites::MAX_USES_CHOICES
                .iter()
                .map(|&n| {
                    MenuItem::new(n.to_string(), invites::max_uses_label(n))
                        .checked(n == l.max_uses)
                })
                .collect(),
            (None, Select::Expiry) => Expiry::ALL
                .iter()
                .map(|e| MenuItem::new(e.id(), e.label()).checked(*e == self.expiry))
                .collect(),
            (None, Select::Uses) => MaxUses::ALL
                .iter()
                .map(|m| MenuItem::new(m.id(), m.label()).checked(*m == self.max_uses))
                .collect(),
        }
    }

    /// Menu item `id` of `which` was picked.
    fn pick(&mut self, which: Select, id: &str, cx: &mut Context<Self>) {
        if let Some((expires, uses)) = self.link_choices() {
            let Ok(n) = id.parse::<u32>() else {
                return;
            };
            match which {
                Select::Expiry => self.set_link_choices(n, uses, cx),
                Select::Uses => self.set_link_choices(expires, n, cx),
            }
            return;
        }
        match which {
            Select::Expiry => {
                if let Some(x) = Expiry::ALL.into_iter().find(|x| x.id() == id) {
                    self.set_expiry(x, cx);
                }
            }
            Select::Uses => {
                if let Some(m) = MaxUses::ALL.into_iter().find(|m| m.id() == id) {
                    self.set_max_uses(m, cx);
                }
            }
        }
    }

    fn open_select(&mut self, which: Select, window: &mut Window, cx: &mut Context<Self>) {
        let (label, at) = match which {
            Select::Expiry => ("Expires after", self.expiry_at.get()),
            Select::Uses => ("Max uses", self.uses_at.get()),
        };
        let items = self.select_items(which);
        let menu = self.menu.open(
            Kind::Menu,
            |v: &mut Self| &mut v.menu,
            move |window, cx| ContextMenu::below(label, items, at, window, cx),
            window,
            cx,
        );
        let picked = cx.subscribe_in(&menu, window, move |v, _, e: &MenuEvent, window, cx| {
            let MenuEvent::Pick(id) = e;
            v.menu.close(window, cx);
            v.pick(which, id, cx);
        });
        self.menu.keep(picked);
    }

    /// The live form's link row: the link (once made) and its button.
    fn live_link(&self, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let Some(live) = &self.live else {
            return div();
        };
        let made = live.current();
        let (label, style, icon) = match (live.asking.is_some(), made) {
            (true, _) => ("Creating…", ButtonStyle::Primary, None),
            (false, Some(_)) if self.copied => {
                ("Copied", ButtonStyle::Secondary, Some(Icon::Check))
            }
            (false, Some(_)) => ("Copy link", ButtonStyle::Primary, Some(Icon::Copy)),
            (false, None) if live.made.is_some() => ("Create new link", ButtonStyle::Primary, None),
            (false, None) => ("Create link", ButtonStyle::Primary, None),
        };
        let shown = live.made.as_ref().map(|m| m.link.clone());
        let mut action = button("copy-link", label, style, &self.copy_button, theme)
            .loading(live.asking.is_some());
        if let Some(icon) = icon {
            action = action.leading_icon(icon);
        }
        let action = if made.is_some() {
            action.on_click(cx.listener(|v, _, _, cx| v.copy_link(cx)))
        } else {
            action.on_click(cx.listener(|v, _, _, cx| v.create_link(cx)))
        };
        div()
            .flex()
            .items_center()
            .gap(px(space::S2))
            .child(match shown {
                Some(link) => form::copy_field("invite-link", link, true, theme),
                None => form::copy_field("invite-link", "No link yet", false, theme),
            })
            .child(action)
    }
}

impl InviteForm {
    /// The made-up workspace's link row.
    fn sample_link(&self, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let copy_label = if self.copied { "Copied" } else { "Copy link" };
        div()
            .flex()
            .items_center()
            .gap(px(space::S2))
            .child(form::copy_field("invite-link", INVITE_LINK, true, theme))
            .child(
                button(
                    "copy-link",
                    copy_label,
                    if self.copied {
                        ButtonStyle::Secondary
                    } else {
                        ButtonStyle::Primary
                    },
                    &self.copy_button,
                    theme,
                )
                .leading_icon(if self.copied { Icon::Check } else { Icon::Copy })
                .on_click(cx.listener(|v, _, _, cx| v.copy_link(cx))),
            )
    }

    /// Inviting by username in a real workspace: shown, not yet working.
    fn username_soon(&self, theme: &Theme) -> gpui::Div {
        div()
            .flex()
            .flex_col()
            .gap(px(space::S1_5))
            .child(form::field("Invite by username", self.field.clone(), theme))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S2))
                    .child(badge::tag(COMING_SOON, Tone::Neutral, theme))
                    .child(form::hint("invite-username-soon", BY_USERNAME_SOON, theme)),
            )
    }

    /// Inviting by username among the made-up people.
    fn username_sample(&self, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let chips: Vec<_> = self
            .chips
            .clone()
            .into_iter()
            .map(|(username, handle)| {
                let p = mock::candidate(username).expect("a candidate");
                focus::name_with(&handle, || format!("button:Remove {}", p.name), cx);
                removable_chip(SharedString::from(format!("chip-{username}")), p.name)
                    .debug_selector(move || format!("chip-{username}"))
                    .focusable(&handle)
                    .on_click(cx.listener(move |v, _, w, cx| v.remove_chip(username, w, cx)))
                    .child(
                        avatar(
                            SharedString::from(format!("chip-avatar-{username}")),
                            p.username,
                            p.name,
                            20.0,
                        )
                        .decorative(),
                    )
            })
            .collect();
        let active = self.options.active_pos();
        let options: Vec<_> = self
            .options
            .shown()
            .enumerate()
            .map(|(pos, item)| {
                let p = mock::candidate(&item.id).expect("a candidate");
                let on = item.checked == Some(true);
                let username = p.username;
                list_item(
                    ("candidate", pos),
                    Role::ListBoxOption,
                    format!("{}, @{}", p.name, p.username),
                )
                .current(pos == active)
                .debug_selector(move || format!("candidate-{username}"))
                .aria_selected(on)
                .on_click(cx.listener(move |v, _, _, cx| v.toggle(username, cx)))
                .child(avatar(("candidate-avatar", pos), p.username, p.name, 24.0).decorative())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_baseline()
                        .gap(px(space::S2))
                        .child(div().flex_none().child(p.name))
                        .child(text::caption(format!("@{}", p.username), theme).truncate()),
                )
                .child(check_mark(on, theme))
            })
            .collect();
        let none = options.is_empty();
        div()
            .flex()
            .flex_col()
            .gap(px(space::S4))
            .child(form::field("Invite by username", self.field.clone(), theme))
            .when(!chips.is_empty(), |d| {
                d.child(
                    div()
                        .id("invite-chips")
                        .role(Role::Group)
                        .aria_label("Invited")
                        .flex()
                        .flex_wrap()
                        .gap(px(space::S1_5))
                        .children(chips),
                )
            })
            .child(
                div()
                    .id("candidates")
                    .role(Role::ListBox)
                    .aria_label("People on this server")
                    .h(px(168.0))
                    .overflow_y_scroll()
                    .track_scroll(self.options.scroll_handle())
                    .contain_scroll(self.options.scroll_handle())
                    .flex()
                    .flex_col()
                    .gap(px(space::S0_5))
                    .children(options)
                    .when(none, |d| {
                        d.child(status::inline_empty(
                            "Nobody with that username. Share the link instead.",
                            theme,
                        ))
                    }),
            )
    }
}

impl Render for InviteForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let workspace: SharedString = match &self.live {
            Some(live) => live.workspace_name.clone().into(),
            None => core::WORKSPACES[0].name.into(),
        };
        let link = if self.live.is_some() {
            self.live_link(&theme, cx)
        } else {
            self.sample_link(&theme, cx)
        };
        let select = |id: &'static str,
                      label: &'static str,
                      value: String,
                      handle: &FocusHandle,
                      at: &TriggerBounds,
                      which: Select,
                      cx: &mut Context<Self>| {
            div().flex_1().child(form::field(
                label,
                div()
                    .relative()
                    .flex()
                    .child(
                        select_button(id, label, value, handle, &theme)
                            .on_click(cx.listener(move |v, _, w, cx| v.open_select(which, w, cx))),
                    )
                    .child(at.track()),
                &theme,
            ))
        };
        let settings = div()
            .flex()
            .gap(px(space::S4))
            .child(select(
                "invite-expiry",
                "Expires after",
                self.select_value(Select::Expiry),
                &self.expiry_button.clone(),
                &self.expiry_at.clone(),
                Select::Expiry,
                cx,
            ))
            .child(select(
                "invite-uses",
                "Max uses",
                self.select_value(Select::Uses),
                &self.uses_button.clone(),
                &self.uses_at.clone(),
                Select::Uses,
                cx,
            ));
        let by_username = if self.live.is_some() {
            self.username_soon(&theme)
        } else {
            self.username_sample(&theme, cx)
        };
        let (summary, tone) = match self.error() {
            Some(why) => (why.clone(), Tone::Danger),
            None => (self.summary().into(), Tone::Neutral),
        };

        screen::frame("overlays.invite", "invites", cx)
            .h_auto()
            .denied("Inviting people needs the Invite permission. Ask a workspace admin.")
            .child(
                div()
                    .id("invite-form")
                    .debug_selector(|| "invite-form".into())
                    .w(px(440.0))
                    .max_w_full()
                    .flex()
                    .flex_col()
                    .gap(px(space::S4))
                    .on_action(cx.listener(|v, _: &MoveDown, _, cx| {
                        v.options.step(Step::Next);
                        cx.notify();
                    }))
                    .on_action(cx.listener(|v, _: &MoveUp, _, cx| {
                        v.options.step(Step::Prev);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(space::S1_5))
                            .child(form::field("Invite link", link, &theme))
                            .child(form::hint(
                                "invite-link-hint",
                                format!("Anyone with the link can join {workspace}."),
                                &theme,
                            )),
                    )
                    .child(settings)
                    .child(divider(&theme))
                    .child(by_username)
                    .child(status::live_line("invite-summary", summary, tone, &theme)),
            )
            .children(self.menu.render())
    }
}
