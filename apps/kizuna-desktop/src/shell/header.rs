//! The main pane's header (docs/04 §9.5 "Channel header"): the open channel's glyph, name and
//! topic, then its actions: Members (the count, with three faces in a Community's public channel:
//! the workspace's first members, asked for again when the count changes or the last ask
//! failed), which shows or hides the member list in the right panel (S11), Pinned messages
//! (with the count), which shows or hides the pins panel
//! there (S14), Notifications (S10: the channel's level menu, its own view), Call, "coming soon"
//! (§9.8: shown, disabled, its tooltip saying what it will do), and Details, which shows or
//! hides the right panel (⌘.).
//! An open DM's header is the DM feature's (S8), with the same Details. A place that isn't a
//! conversation (the Inbox, say) is titled with its name.
//!
//! It redraws when the channel's (or DM's) model, the place or the right panel's state changes.

use gpui::{Context, Entity, FocusHandle, Subscription};
use kizuna_client_core::backend::{CommandId, WorkspaceId};
use kizuna_client_engine::DirectoryIntent;
use kizuna_client_view::dms::{DmHeaderArgs, DmHeaderModel};
use kizuna_client_view::shell::header::{faces_of, faces_query};
use kizuna_client_view::shell::{ChannelHeaderArgs, HeaderChannel};
use kizuna_client_view::{ChannelHeaderModel, Glyph};
use kizuna_feature_dms::{DmHeaderKeys, dm_header};
use kizuna_feature_inbox::LevelButton;
use kizuna_feature_people::ToggleMembers;
use kizuna_session::{Feed, Intent, Outcome, Session, SessionEvent, rendered};
use kizuna_ui_kit::avatar::Person;
use kizuna_ui_kit::button::{icon_button, members_button};
use kizuna_ui_kit::icon::{Icon, IconColor, IconSize, icon};
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::responsive::WindowClass;
use kizuna_ui_kit::shell::{ToggleRightPanel, pane_header};

use super::names;
use super::nav::{Nav, Place};

pub struct Header {
    session: Entity<Session>,
    nav: Entity<Nav>,
    channel: Option<Feed<ChannelHeaderModel>>,
    dm: Option<Feed<DmHeaderModel>>,
    dm_keys: DmHeaderKeys,
    place: Option<Place>,
    details_open: bool,
    details: FocusHandle,
    /// The open channel's Notifications button.
    notifications: Entity<LevelButton>,
    /// Whether the right panel shows the member list (the Members button's state).
    members_open: bool,
    members: FocusHandle,
    /// Whether the right panel shows the pins (the Pinned messages button's state).
    pins_open: bool,
    pins: FocusHandle,
    /// The Members button's faces: the workspace and member count they were asked for at, the
    /// page asked for, and who.
    faces_of: Option<(WorkspaceId, u32)>,
    faces_asked: Option<CommandId>,
    faces: Vec<Person>,
    _nav: Subscription,
    _replies: Subscription,
}

fn channel(header: &mut Header) -> &mut Feed<ChannelHeaderModel> {
    match &mut header.channel {
        Some(feed) => feed,
        None => unreachable!("only observed while a channel is open"),
    }
}

fn dm(header: &mut Header) -> &mut Feed<DmHeaderModel> {
    match &mut header.dm {
        Some(feed) => feed,
        None => unreachable!("only observed while a DM is open"),
    }
}

/// The glyph before a channel's name.
const fn glyph(glyph: Glyph) -> Icon {
    match glyph {
        Glyph::PrivateChannel => Icon::Lock,
        Glyph::ForumChannel => Icon::Forum,
        Glyph::TextChannel | Glyph::AnnouncementChannel => Icon::Hash,
    }
}

impl Header {
    pub fn new(session: Entity<Session>, nav: Entity<Nav>, cx: &mut Context<Self>) -> Self {
        let observing = cx.observe(&nav, |header: &mut Self, _, cx| header.follow(cx));
        let replies = cx.subscribe(&session, |header: &mut Self, _, event, cx| {
            if let SessionEvent::Reply(id, result) = event
                && header.faces_asked == Some(*id)
            {
                header.faces_asked = None;
                match faces_of(result) {
                    Some(faces) => {
                        header.faces = faces
                            .into_iter()
                            .map(|(person, name)| Person::new(&person.to_string(), name))
                            .collect();
                        cx.notify();
                    }
                    // Failed: asked again at the next draw that wants them (no redraw now, so
                    // a server that keeps failing isn't asked in a loop).
                    None => header.faces_of = None,
                }
            }
        });
        let notifications = cx.new(|cx| LevelButton::new(session.clone(), cx));
        let mut header = Self {
            session,
            nav,
            channel: None,
            dm: None,
            dm_keys: DmHeaderKeys::new(cx),
            place: None,
            details_open: false,
            details: cx.focus_handle().tab_stop(true),
            notifications,
            members_open: false,
            members: cx.focus_handle().tab_stop(true),
            pins_open: false,
            pins: cx.focus_handle().tab_stop(true),
            faces_of: None,
            faces_asked: None,
            faces: Vec::new(),
            _nav: observing,
            _replies: replies,
        };
        header.follow(cx);
        header
    }

    /// Whether the right panel shows (the Details button's state).
    pub fn set_details_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.details_open != open {
            self.details_open = open;
            cx.notify();
        }
    }

    /// Whether the right panel shows the member list (the Members button's state).
    pub fn set_members_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.members_open != open {
            self.members_open = open;
            cx.notify();
        }
    }

    /// Whether the right panel shows the pins (the Pinned messages button's state).
    pub fn set_pins_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.pins_open != open {
            self.pins_open = open;
            cx.notify();
        }
    }

    /// The place changed: follow the open channel's model.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let (workspace, place) = {
            let nav = self.nav.read(cx);
            (nav.workspace(), nav.place())
        };
        if let (Some(workspace), Some(Place::Channel(id))) = (workspace, place) {
            let args = ChannelHeaderArgs {
                workspace,
                channel: id,
            };
            match &mut self.channel {
                Some(feed) => feed.set_args(args, channel, cx),
                None => self.channel = Some(Feed::new(&self.session, args, channel, cx)),
            }
        }
        if let Some(Place::Dm(channel)) = place {
            let args = DmHeaderArgs { channel };
            match &mut self.dm {
                Some(feed) => feed.set_args(args, dm, cx),
                None => self.dm = Some(Feed::new(&self.session, args, dm, cx)),
            }
        } else {
            // Away from DMs, the DM header's model (and what it watches) goes.
            self.dm = None;
        }
        let open = match place {
            Some(Place::Channel(id)) => Some((id, workspace)),
            _ => None,
        };
        self.notifications
            .update(cx, |button, cx| button.set_channel(open, cx));
        if self.place != place {
            self.place = place;
            cx.notify();
        }
    }

    /// The Members button's faces for `workspace` with `members` members, asked for once per
    /// count (the server answers only the asker): someone joined or left, they are asked
    /// again.
    fn ask_faces(&mut self, workspace: WorkspaceId, members: u32, cx: &mut Context<Self>) {
        if self.faces_of == Some((workspace, members)) {
            return;
        }
        if self.faces_of.map(|(w, _)| w) != Some(workspace) {
            self.faces.clear();
        }
        self.faces_of = Some((workspace, members));
        let query = faces_query(workspace);
        let intent = Intent::Directory(DirectoryIntent::FetchMembers { query });
        self.faces_asked = match self.session.update(cx, |s, cx| s.handle(intent, cx)) {
            Outcome::Sent(id) => Some(id),
            _ => None,
        };
    }

    /// The channel's actions; Call is coming soon.
    fn actions(&self, channel: &HeaderChannel) -> Vec<AnyElement> {
        let soon = |id: &'static str, glyph: Icon, label: SharedString, reason: &'static str| {
            icon_button(id, glyph, label)
                .disabled(true)
                .reason(reason)
                .into_any_element()
        };
        vec![
            members_button(
                "header-members",
                // Faces only where the workspace's first members see the channel (G54, G160).
                if channel.faces { &self.faces } else { &[] },
                channel.members,
                channel.members_label.clone(),
            )
            .toggle_state(self.members_open)
            .focusable(&self.members)
            .on_click(|_, window, cx| window.dispatch_action(Box::new(ToggleMembers), cx))
            .into_any_element(),
            icon_button("header-pins", Icon::Pin, channel.pins_label.clone())
                .toggle_state(self.pins_open)
                .focusable(&self.pins)
                .on_click(|_, window, cx| {
                    window.dispatch_action(Box::new(kizuna_feature_channels::TogglePins), cx);
                })
                .into_any_element(),
            self.notifications.clone().into_any_element(),
            soon(
                "header-call",
                Icon::Phone,
                "Call".into(),
                "Voice calls are coming soon.",
            ),
            self.details(),
        ]
    }

    /// Details, which shows or hides the right panel (a channel's and a DM's).
    fn details(&self) -> AnyElement {
        icon_button("header-details", Icon::InfoCircle, "Details")
            .toggle_state(self.details_open)
            .shortcut(names::TOGGLE_RIGHT_PANEL)
            .focusable(&self.details)
            .on_click(|_, window, cx| window.dispatch_action(Box::new(ToggleRightPanel), cx))
            .into_any_element()
    }

    /// The Notifications button (tests).
    pub const fn notifications(&self) -> &Entity<LevelButton> {
        &self.notifications
    }
}

impl Render for Header {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(names::HEADER_VIEW, cx);
        let shown = match self.place {
            Some(Place::Channel(_)) => self
                .channel
                .as_ref()
                .and_then(|f| f.model().channel.clone()),
            _ => None,
        };
        let dm = match self.place {
            Some(Place::Dm(_)) => self.dm.as_ref().and_then(|f| f.model().dm.clone()),
            _ => None,
        };
        let workspace = self.nav.read(cx).workspace();
        if let (Some(channel), Some(workspace)) = (shown.as_ref().filter(|c| c.faces), workspace) {
            let members = channel.members;
            if self.faces_of != Some((workspace, members)) {
                // Asked after this draw: the session isn't changed while the header draws.
                let header = cx.weak_entity();
                cx.defer(move |cx| {
                    let _ = header.update(cx, |h, cx| h.ask_faces(workspace, members, cx));
                });
            }
        }
        let header = match (self.place, &shown, &dm) {
            (Some(Place::Dm(_)), _, Some(dm)) => dm_header(dm, &self.dm_keys, self.details()),
            (Some(Place::Channel(_)), Some(channel), _) => {
                // The kind glyph at `size-icon-control` in `text-header-glyph`; a private
                // forum keeps `forum` and takes `lock` after its name, as in the sidebar.
                let lock = (channel.private && channel.glyph == Glyph::ForumChannel).then(|| {
                    icon(Icon::Lock)
                        .icon_size(IconSize::Xs)
                        .color(IconColor::Muted)
                });
                pane_header("channel-title", channel.name.clone(), 1)
                    .leading(
                        icon(glyph(channel.glyph))
                            .icon_size(IconSize::Control)
                            .color(IconColor::HeaderGlyph),
                    )
                    .when_some(lock, |header, lock| {
                        // The lock is seen, not heard: its name says it (the topic with it, as
                        // a spoken heading hides the subtitle from screen readers).
                        header
                            .mark(lock)
                            .spoken(private_forum(&channel.name, &channel.topic))
                    })
                    .subtitle("channel-topic", channel.topic.clone())
                    .children(self.actions(channel))
                    .into_any_element()
            }
            (Some(place), _, _) if !matches!(place, Place::Channel(_) | Place::Dm(_)) => {
                pane_header("place-title", place.title(), 1).into_any_element()
            }
            // The channel's (or DM's) list is still on its way: the bar, empty, so nothing moves.
            _ => {
                let theme = cx.theme();
                div()
                    .h(theme.pane_header(WindowClass::of(window, cx)))
                    .border_b(theme.line.divider)
                    .border_color(theme.colors.border_subtle)
                    .into_any_element()
            }
        };
        div()
            .id(names::HEADER)
            .debug_selector(|| names::HEADER.into())
            .flex_none()
            .w_full()
            .child(header)
    }
}

/// A private forum's heading as heard: "design, private", then its topic if it has one.
fn private_forum(name: &str, topic: &str) -> String {
    if topic.is_empty() {
        format!("{name}, private")
    } else {
        format!("{name}, private, {topic}")
    }
}
