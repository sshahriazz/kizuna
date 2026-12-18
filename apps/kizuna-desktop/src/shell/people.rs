//! The people screens in the shell (S11): the right panel's member list (the channel header's
//! Members button) and full profile (a profile popover's "View full profile"), and what the
//! people host asks of the shell ([`PeopleEvent`]): a profile's Message opens the DM (S8's
//! `DmDialogs::message`), the picker's Do not disturb schedule… S10's dialog, Sign out the
//! main view's.
//!
//! What the right panel shows in place of its details (and S9's thread, `actions.rs`) is held
//! here with its subscription; it goes (and stops watching its people) as the panel closes or
//! shows something else. The
//! panels' close buttons are the shell's `details_entry`, so focus lands on them as the panel
//! opens, and F6 enters the panel there.

use gpui::{AnyView, AppContext as _, Context, Entity, Subscription};
use kizuna_client_view::channels::words as channel_words;
use kizuna_client_view::forum::words as forum_words;
use kizuna_client_view::people::words;
use kizuna_client_view::threads::words as thread_words;
use kizuna_feature_channels::PinsPanel;
use kizuna_feature_forum::NewPostPanel;
use kizuna_feature_people::{
    FullProfile, FullProfileEvent, MembersEvent, MembersPanel, PeopleEvent, ToggleMembers,
};
use kizuna_feature_threads::ThreadPanel;
use kizuna_session::{PersonId, WorkspaceId};
use kizuna_ui_kit::focus;
use kizuna_ui_kit::prelude::*;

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
            Self::NewPost(panel) => panel.clone().into(),
        }
    }

    /// The right panel's landmark name while it shows this.
    const fn landmark(&self) -> &'static str {
        match self {
            Self::Members(_) | Self::Profile(_) | Self::Pins(_) => names::DETAILS_LABEL,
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
    fn show_profile(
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
        self.open_right(window, cx);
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

    /// What the right panel shows stops watching (before another takes its place).
    fn leave_right(&mut self, cx: &mut Context<Self>) {
        if let Some((left, _)) = self.right_content.take() {
            left.leave(cx);
        }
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
        let label = content
            .as_ref()
            .map_or(names::DETAILS_LABEL, |(c, _)| c.landmark());
        self.details
            .update(cx, |panel, cx| panel.show(view, label, cx));
        let members = content
            .as_ref()
            .is_some_and(|(c, _)| matches!(c, RightContent::Members(_)));
        let pins = content
            .as_ref()
            .is_some_and(|(c, _)| matches!(c, RightContent::Pins(_)));
        self.header.update(cx, |header, cx| {
            header.set_members_open(members, cx);
            header.set_pins_open(pins, cx);
        });
        self.right_content = content;
        self.details_shown(cx);
    }

    /// The place changed: a member list follows the open workspace (the details show where
    /// there is none).
    pub(super) fn follow_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
