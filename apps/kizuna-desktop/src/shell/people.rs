//! The people screens in the shell (S11): the right panel's member list (the channel header's
//! Members button) and full profile (a profile popover's "View full profile"), and what the
//! people host asks of the shell ([`PeopleEvent`]): a profile's Message opens the DM (S8's
//! `DmDialogs::message`), the picker's Do not disturb schedule… S10's dialog, Sign out the
//! main view's.
//!
//! What the right panel shows in place of its details (and S9's thread, `actions.rs`) is held
//! here with its subscription. It stays drawn while the panel closes (docs/04 §7.3 row 2), and
//! goes, stopping its watching (a thread's composer syncing its draft), once the panel has
//! closed, or at once when something else takes its place; the panel opened again before it
//! has closed shows it still. Each names the panel's landmark after itself ("Members",
//! "Profile", "Pinned messages", "Files", "Thread", "New post"). The panels' close buttons are the
//! shell's `details_entry`, so focus lands on them as the panel opens, and F6 enters the panel
//! there.

use gpui::{AnyView, AppContext as _, Context, Entity, Subscription};
use kizuna_client_view::channels::words as channel_words;
use kizuna_client_view::forum::words as forum_words;
use kizuna_client_view::people::words;
use kizuna_client_view::threads::words as thread_words;
use kizuna_feature_channels::{FilesPanel, PinsPanel};
use kizuna_feature_forum::NewPostPanel;
use kizuna_feature_people::{
    FullProfile, FullProfileEvent, MembersEvent, MembersPanel, PeopleEvent, ToggleMembers,
};
use kizuna_feature_threads::ThreadPanel;
use kizuna_session::{PersonId, WorkspaceId};
use kizuna_ui_kit::focus;
use kizuna_ui_kit::prelude::*;

use super::gated::Gated;
use super::{Shell, names, right_panel};
use crate::main_view::MainEvent;

/// What the right panel shows in place of its details.
pub(super) enum RightContent {
    Members(Entity<MembersPanel>),
    Profile(Entity<FullProfile>),
    /// A thread (S9), or a forum post's (S16).
    Thread(Entity<ThreadPanel>),
    /// The open channel's pinned messages (S14).
    Pins(Entity<PinsPanel>),
    /// The files sent in the open channel or DM.
    Files(Entity<FilesPanel>),
    /// A new forum post (S16).
    NewPost(Entity<NewPostPanel>),
}

impl RightContent {
    fn view(&self) -> AnyView {
        match self {
            Self::Members(panel) => panel.clone().into(),
            Self::Profile(full) => full.clone().into(),
            Self::Thread(panel) => panel.clone().into(),
            Self::Pins(panel) => panel.clone().into(),
            Self::Files(panel) => panel.clone().into(),
            Self::NewPost(panel) => panel.clone().into(),
        }
    }

    /// The composer in it, if it has one: a thread's, a new post's.
    fn composer(&self, cx: &App) -> Option<Entity<Gated>> {
        let view = match self {
            Self::Thread(panel) => panel.read(cx).composer(),
            Self::NewPost(panel) => panel.read(cx).composer(),
            Self::Members(_) | Self::Profile(_) | Self::Pins(_) | Self::Files(_) => return None,
        };
        view.clone().downcast::<Gated>().ok()
    }

    /// The right panel's landmark name while it shows this: its own title.
    const fn landmark(&self) -> &'static str {
        match self {
            Self::Members(_) => words::MEMBERS,
            Self::Profile(_) => words::PROFILE,
            Self::Pins(_) => channel_words::PINS,
            Self::Files(_) => channel_words::FILES,
            Self::Thread(_) => thread_words::THREAD,
            Self::NewPost(_) => forum_words::NEW_POST,
        }
    }

    /// Its close button's name (the focus names tests read).
    const fn close_name(&self) -> &'static str {
        match self {
            Self::Members(_) => words::CLOSE_MEMBERS,
            Self::Profile(_) => words::CLOSE_PROFILE,
            Self::Thread(_) => thread_words::CLOSE,
            Self::Pins(_) => channel_words::CLOSE_PINS,
            Self::Files(_) => channel_words::CLOSE_FILES,
            Self::NewPost(_) => forum_words::CLOSE_NEW_POST,
        }
    }

    /// It stops watching its people; a thread's composer (or a new post's) syncs its draft.
    fn leave(&self, cx: &mut App) {
        match self {
            Self::Members(panel) => panel.update(cx, |panel, cx| panel.leave(cx)),
            Self::Profile(full) => full.update(cx, |full, cx| full.leave(cx)),
            Self::Thread(panel) => panel.update(cx, |panel, cx| panel.leave(cx)),
            // Pins watch nothing; nothing to stop.
            Self::Pins(_) => {}
            Self::Files(panel) => panel.update(cx, |panel, cx| panel.leave(cx)),
            Self::NewPost(panel) => panel.update(cx, |panel, cx| panel.leave(cx)),
        }
    }
}

impl Shell {
    /// The people host asked for something.
    pub(super) fn people_asked(
        &mut self,
        event: &PeopleEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match *event {
            PeopleEvent::FullProfile { person, workspace } => {
                self.show_profile(person, workspace, window, cx);
            }
            PeopleEvent::SignOut => cx.emit(MainEvent::SignOut),
            // S8's: the DM with them opens (made first if there is none).
            PeopleEvent::Message(person) => {
                self.dms.update(cx, |dms, cx| dms.message(person, cx));
            }
            // S10's dialog.
            PeopleEvent::DndSchedule => {
                kizuna_feature_inbox::schedule::open(
                    self,
                    |s: &mut Self| &mut s.schedule,
                    window,
                    cx,
                );
            }
            // S17's.
            PeopleEvent::Settings => self.open_settings(window, cx),
        }
    }

    /// The header's Members button: the open workspace's member list in the right panel, or
    /// the panel closes if it shows it already.
    pub(super) fn toggle_members(
        &mut self,
        _: &ToggleMembers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.panes.sizes.right_open && self.members_panel().is_some() {
            self.set_right_open(false, window, cx);
            return;
        }
        if let Some(workspace) = self.nav.read(cx).workspace() {
            self.show_members(workspace, window, cx);
            self.open_right(window, cx);
        }
    }

    /// The member list the right panel shows, if it shows one (tests).
    #[must_use]
    pub fn members_panel(&self) -> Option<&Entity<MembersPanel>> {
        match &self.right_content {
            Some((RightContent::Members(panel), _)) => Some(panel),
            _ => None,
        }
    }

    /// The right panel's landmark name now: what it draws, also while it closes (tests).
    #[must_use]
    pub fn right_label(&self, cx: &App) -> &'static str {
        self.details.read(cx).label()
    }

    /// `workspace`'s member list in the right panel (whether it is open or not).
    pub(super) fn show_members(
        &mut self,
        workspace: WorkspaceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (session, people, close) = (
            self.session.clone(),
            self.people.clone(),
            self.details_entry.clone(),
        );
        // The one shown stops watching first: the new one may watch under the same name.
        self.leave_right(cx);
        let panel = cx.new(|cx| MembersPanel::new(session, people, workspace, close, cx));
        let closed = cx.subscribe_in(
            &panel,
            window,
            |shell, _, event: &MembersEvent, window, cx| match event {
                MembersEvent::Close => shell.set_right_open(false, window, cx),
            },
        );
        self.set_right_content(Some((RightContent::Members(panel), closed)), cx);
    }

    /// `person`'s full profile in the right panel, which opens.
    pub(super) fn show_profile(
        &mut self,
        person: PersonId,
        workspace: Option<WorkspaceId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.profile_content(person, workspace, window, cx);
        self.open_right(window, cx);
    }

    /// `person`'s full profile in the right panel (whether it is open or not).
    pub(super) fn profile_content(
        &mut self,
        person: PersonId,
        workspace: Option<WorkspaceId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (session, people, close) = (
            self.session.clone(),
            self.people.clone(),
            self.details_entry.clone(),
        );
        // The one shown stops watching first: another profile watches under the same name.
        self.leave_right(cx);
        let full = cx.new(|cx| FullProfile::new(session, people, person, workspace, close, cx));
        let closed = cx.subscribe_in(
            &full,
            window,
            |shell, _, event: &FullProfileEvent, window, cx| match event {
                FullProfileEvent::Close => shell.set_right_open(false, window, cx),
            },
        );
        self.set_right_content(Some((RightContent::Profile(full), closed)), cx);
    }

    /// The right panel opens with focus on its close button, or, open already, focus moves
    /// there (what it shows changed).
    pub(super) fn open_right(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.panes.sizes.right_open {
            window.focus(&self.details_entry, cx);
        } else {
            self.set_right_open(true, window, cx);
        }
    }

    /// What the right panel shows stops watching (before another takes its place), and what
    /// it still drew as it closed goes too.
    pub(super) fn leave_right(&mut self, cx: &mut Context<Self>) {
        let shown = self.right_content.take();
        for (left, _) in shown.into_iter().chain(self.right_leaving.take()) {
            left.leave(cx);
        }
    }

    /// The right panel starts to close: what it shows stays drawn until it has closed
    /// ([`Self::right_closed`]); the header's buttons go off at once.
    pub(super) fn right_closing(&mut self, cx: &mut Context<Self>) {
        // What it shows is remembered for ⌘. after it has gone (owner decision 16); the
        // details, nothing.
        self.right_last = self.right_content.as_ref().and_then(|(content, _)| {
            let last = super::reopen::LastContent::of(content, cx)?;
            Some((last, self.nav.read(cx).workspace()))
        });
        if let Some(closing) = self.right_content.take()
            && let Some((left, _)) = self.right_leaving.replace(closing)
        {
            left.leave(cx);
        }
        self.follow_content(cx);
    }

    /// The right panel opens again: what it still drew as it closed is back (⌘. pressed twice
    /// reverses the close), unless something else has taken its place; then it follows the
    /// place as it would have open (another workspace's members, another channel's pins).
    pub(super) fn right_reopened(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.right_content.is_none()
            && let Some(back) = self.right_leaving.take()
        {
            self.right_content = Some(back);
            self.follow_content(cx);
            self.follow_workspace(window, cx);
            self.follow_channels(window, cx);
        }
    }

    /// The right panel has closed (its pane stopped drawing): what it showed goes (remembered
    /// as it started to close, for ⌘. to show again: `reopen`).
    pub(super) fn right_closed(&mut self, cx: &mut Context<Self>) {
        if self.panes.sizes.right_open {
            return;
        }
        if self.right_leaving.is_none() {
            return;
        }
        self.set_right_content(None, cx);
    }

    /// What the right panel shows in place of its details (`None`: the details), the one
    /// before stopping its watching; the header's Members button follows.
    pub(super) fn set_right_content(
        &mut self,
        content: Option<(RightContent, Subscription)>,
        cx: &mut Context<Self>,
    ) {
        self.leave_right(cx);
        let close = content
            .as_ref()
            .map_or(right_panel::CLOSE, |(c, _)| c.close_name());
        focus::name_with(&self.details_entry, || format!("button:{close}"), cx);
        let view = content.as_ref().map(|(c, _)| c.view());
        let composer = content.as_ref().and_then(|(c, _)| c.composer(cx));
        let label = content
            .as_ref()
            .map_or(names::DETAILS_LABEL, |(c, _)| c.landmark());
        self.details
            .update(cx, |panel, cx| panel.show(view, composer, label, cx));
        // A thread's replies move row by row: at rest the panel draws it thin, so a reply's
        // motion redraws that row alone (docs/04 §7.3 "Row"); anything else stays cached.
        let thin = matches!(content, Some((RightContent::Thread(_), _)));
        self.right.update(cx, |pane, cx| pane.set_thin(thin, cx));
        self.right_content = content;
        self.follow_content(cx);
    }

    /// The header's Members and Pins buttons, and whether the details are shown, follow what
    /// the right panel shows.
    fn follow_content(&self, cx: &mut Context<Self>) {
        let shown = self.right_content.as_ref().map(|(c, _)| c);
        let members = matches!(shown, Some(RightContent::Members(_)));
        let pins = matches!(shown, Some(RightContent::Pins(_)));
        self.header.update(cx, |header, cx| {
            header.set_members_open(members, cx);
            header.set_pins_open(pins, cx);
        });
        self.details_shown(cx);
    }

    /// The place changed: a member list follows the open workspace (the details show where
    /// there is none).
    pub(super) fn follow_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.forget_elsewhere(cx);
        let Some(listed) = self.members_panel().map(|p| p.read(cx).workspace()) else {
            return;
        };
        match self.nav.read(cx).workspace() {
            Some(workspace) if workspace == listed => {}
            Some(workspace) => self.show_members(workspace, window, cx),
            None => self.set_right_content(None, cx),
        }
    }
}
