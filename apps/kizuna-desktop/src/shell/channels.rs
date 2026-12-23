//! The channel feature in the shell (S14): its dialogs (kept here, answering the sidebar, the
//! workspace menu, the browser and the details panel anywhere in the window), the details panel
//! under the right panel's "Details" header (following the open channel or DM), the pins and
//! Files panels in the right panel (the header's Pinned messages, the details' buttons), and
//! where its events go (a channel made or pressed opens; a saved message opens where it is; a
//! pinned message or a file shows its message in the conversation).

use gpui::{AppContext as _, Context, Entity, FocusHandle, Subscription};
use kizuna_feature_channels::{
    ChannelDialogs, ChannelsEvent, DetailsEvent, DetailsPanel, FilesEvent, FilesPanel, PinsEvent,
    PinsPanel, ShowDetails, Target, TogglePins,
};
use kizuna_session::{ChannelId, MessageId, Session, WorkspaceId};
use kizuna_ui_kit::prelude::*;

use super::names::MAIN;
use super::nav::Place;
use super::people::RightContent;
use super::{Shell, right_panel};

/// The channel dialogs and the details panel, and what the shell does with their events.
pub(super) fn parts(
    session: &Entity<Session>,
    fallback: &FocusHandle,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> (
    Entity<ChannelDialogs>,
    Entity<DetailsPanel>,
    Vec<Subscription>,
) {
    let dialogs = {
        let session = session.clone();
        cx.new(|cx| ChannelDialogs::new(session, fallback, cx))
    };
    let details = {
        let (session, dialogs) = (session.clone(), dialogs.clone());
        cx.new(|cx| DetailsPanel::new(session, dialogs, cx))
    };
    let subscriptions = vec![
        cx.subscribe_in(&dialogs, window, |shell, _, event, window, cx| {
            shell.channels_asked(*event, window, cx);
        }),
        cx.subscribe_in(&details, window, |shell, _, event, window, cx| {
            shell.details_asked(*event, window, cx)
        }),
    ];
    (dialogs, details, subscriptions)
}

impl Shell {
    /// What the details panel's buttons ask for: another panel, or a DM dialog (S8's).
    fn details_asked(&mut self, event: DetailsEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            DetailsEvent::Members => {
                if let Some(workspace) = self.nav.read(cx).workspace() {
                    self.show_members(workspace, window, cx);
                    self.open_right(window, cx);
                }
            }
            DetailsEvent::Pins => self.show_pins(window, cx),
            DetailsEvent::Files => {
                if self.files_follow(window, cx) {
                    self.open_right(window, cx);
                }
            }
            DetailsEvent::Profile(person) => self.show_profile(person, None, window, cx),
            DetailsEvent::AddPeople => {
                self.dms.update(cx, |dms, cx| dms.add_people(window, cx));
            }
            DetailsEvent::RenameGroup => {
                self.dms.update(cx, |dms, cx| dms.rename(window, cx));
            }
            DetailsEvent::LeaveGroup => {
                self.dms.update(cx, |dms, cx| dms.leave(window, cx));
            }
        }
    }

    /// Where a channel event goes: a channel opens, or where a saved message is.
    pub(super) fn channels_asked(
        &mut self,
        event: ChannelsEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = match event {
            ChannelsEvent::Open { workspace, channel } => Target::Channel { workspace, channel },
            ChannelsEvent::OpenTarget(target) => target,
            // The details panel's: it asks for them again.
            ChannelsEvent::PeopleAdded(_) => return,
        };
        self.nav.update(cx, |nav, cx| nav.open_target(target, cx));
        if let Some(thread) = right_panel::thread_of(target, &self.session, cx) {
            self.open_thread(thread, window, cx);
        }
    }

    /// The header's Pinned messages: the pins panel, or the panel closes if it shows it.
    pub(super) fn toggle_pins(
        &mut self,
        _: &TogglePins,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let showing = matches!(self.right_content, Some((RightContent::Pins(_), _)));
        if self.panes.sizes.right_open && showing {
            self.set_right_open(false, window, cx);
            return;
        }
        self.show_pins(window, cx);
    }

    /// The open channel's details in the right panel, which opens.
    pub(super) fn show_details(
        &mut self,
        _: &ShowDetails,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_right_content(None, cx);
        self.open_right(window, cx);
    }

    /// The open conversation's pins in the right panel, which opens.
    pub(super) fn show_pins(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pins_follow(window, cx) {
            self.open_right(window, cx);
        }
    }

    /// Shows the open conversation's pins in the right panel (whether it is open or not);
    /// false with none open.
    pub(super) fn pins_follow(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((channel, workspace)) = self.conversation(cx) else {
            return false;
        };
        let (session, close) = (self.session.clone(), self.details_entry.clone());
        let panel = cx.new(|cx| PinsPanel::new(session, channel, workspace, close, cx));
        let closed = cx.subscribe_in(
            &panel,
            window,
            move |shell, _, event: &PinsEvent, window, cx| match *event {
                PinsEvent::Close => shell.set_right_open(false, window, cx),
                PinsEvent::Jump(message) => shell.show_message(channel, message, window, cx),
            },
        );
        self.set_right_content(Some((RightContent::Pins(panel), closed)), cx);
        true
    }

    /// Shows the open conversation's files in the right panel (whether it is open or not);
    /// false with none open. The panel shown before is left first: it may be another's files.
    pub(super) fn files_follow(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((channel, _)) = self.conversation(cx) else {
            return false;
        };
        self.leave_right(cx);
        let (session, close) = (self.session.clone(), self.details_entry.clone());
        let panel = cx.new(|cx| FilesPanel::new(session, channel, close, cx));
        let asked = cx.subscribe_in(
            &panel,
            window,
            move |shell, _, event: &FilesEvent, window, cx| match *event {
                FilesEvent::Close => shell.set_right_open(false, window, cx),
                FilesEvent::Jump(message) => shell.show_message(channel, message, window, cx),
            },
        );
        self.set_right_content(Some((RightContent::Files(panel), asked)), cx);
        true
    }

    /// The channel or DM open now, and the channel's workspace.
    fn conversation(&self, cx: &Context<Self>) -> Option<(ChannelId, Option<WorkspaceId>)> {
        let nav = self.nav.read(cx);
        match nav.place() {
            Some(Place::Channel(c)) => nav.workspace().map(|w| (c, Some(w))),
            Some(Place::Dm(c)) => Some((c, None)),
            _ => None,
        }
    }

    /// Shows `message` of `channel`, the open one, in the conversation, which takes focus; a
    /// right panel over the conversation closes first.
    fn show_message(
        &mut self,
        channel: ChannelId,
        message: MessageId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.right.read(cx).placement().is_over() {
            self.set_right_open(false, window, cx);
        }
        let main = self.column.read(cx).main().clone();
        main.update(cx, |pane, cx| pane.jump(channel, message, cx));
        self.regions.focus(MAIN, window, cx);
    }

    /// The channel details ask for what they show only while the right panel shows them.
    pub(super) fn details_shown(&self, cx: &mut Context<Self>) {
        let shown = self.panes.sizes.right_open && self.right_content.is_none();
        self.channel_details
            .update(cx, |d, cx| d.set_shown(shown, cx));
    }

    /// The place changed: the details follow the open channel, and the pins and files too (the
    /// details show where there are none).
    pub(super) fn follow_channels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.conversation(cx);
        let open = now.and_then(|(c, w)| Some((w?, c)));
        let dm = now.filter(|(_, w)| w.is_none()).map(|(c, _)| c);
        self.channel_details
            .update(cx, |d, cx| d.show(open, dm, cx));
        let now = now.map(|(c, _)| c);
        let followed = match &self.right_content {
            Some((RightContent::Pins(panel), _)) if Some(panel.read(cx).channel()) != now => {
                self.pins_follow(window, cx)
            }
            Some((RightContent::Files(panel), _)) if Some(panel.read(cx).channel()) != now => {
                self.files_follow(window, cx)
            }
            _ => true,
        };
        if !followed {
            self.set_right_content(None, cx);
        }
    }
}
