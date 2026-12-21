//! The channel feature in the shell (S14): its dialogs (kept here, answering the sidebar, the
//! workspace menu, the browser and the details panel anywhere in the window), the details panel
//! under the right panel's "Details" header (following the open channel), the pins panel in
//! the right panel (the header's Pinned messages, the details' button), and where its events
//! go (a channel made or pressed opens; a saved message opens where it is).

use gpui::{AppContext as _, Context, Entity, FocusHandle, Subscription};
use kizuna_feature_channels::{
    ChannelDialogs, ChannelsEvent, DetailsEvent, DetailsPanel, PinsEvent, PinsPanel, ShowDetails,
    Target, TogglePins,
};
use kizuna_session::Session;
use kizuna_ui_kit::prelude::*;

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
        cx.subscribe_in(
            &details,
            window,
            |shell, _, event, window, cx| match *event {
                DetailsEvent::Members => {
                    if let Some(workspace) = shell.nav.read(cx).workspace() {
                        shell.show_members(workspace, window, cx);
                        shell.open_right(window, cx);
                    }
                }
                DetailsEvent::Pins => shell.show_pins(window, cx),
            },
        ),
    ];
    (dialogs, details, subscriptions)
}

impl Shell {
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
        let (workspace, place) = {
            let nav = self.nav.read(cx);
            (nav.workspace(), nav.place())
        };
        let (channel, workspace) = match place {
            Some(Place::Channel(c)) => (c, workspace),
            Some(Place::Dm(c)) => (c, None),
            _ => return false,
        };
        let (session, close) = (self.session.clone(), self.details_entry.clone());
        let panel = cx.new(|cx| PinsPanel::new(session, channel, workspace, close, cx));
        let closed =
            cx.subscribe_in(
                &panel,
                window,
                |shell, _, event: &PinsEvent, window, cx| match event {
                    PinsEvent::Close => shell.set_right_open(false, window, cx),
                },
            );
        self.set_right_content(Some((RightContent::Pins(panel), closed)), cx);
        true
    }

    /// The channel details ask for what they show only while the right panel shows them.
    pub(super) fn details_shown(&self, cx: &mut Context<Self>) {
        let shown = self.panes.sizes.right_open && self.right_content.is_none();
        self.channel_details
            .update(cx, |d, cx| d.set_shown(shown, cx));
    }

    /// The place changed: the details follow the open channel, and the pins too (the details
    /// show where there are none).
    pub(super) fn follow_channels(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (workspace, place) = {
            let nav = self.nav.read(cx);
            (nav.workspace(), nav.place())
        };
        let open = match place {
            Some(Place::Channel(c)) => workspace.map(|w| (w, c)),
            _ => None,
        };
        let dm = matches!(place, Some(Place::Dm(_)));
        self.channel_details
            .update(cx, |d, cx| d.show(open, dm, cx));
        let pinned = match &self.right_content {
            Some((RightContent::Pins(panel), _)) => Some(panel.read(cx).channel()),
            _ => None,
        };
        let now = match place {
            Some(Place::Channel(c) | Place::Dm(c)) => Some(c),
            _ => None,
        };
        if pinned.is_some() && pinned != now && !self.pins_follow(window, cx) {
            self.set_right_content(None, cx);
        }
    }
}
