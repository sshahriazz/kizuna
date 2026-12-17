//! The main pane's header (docs/04 §9.5 "Channel header"): the open channel's glyph, name and
//! topic, then its actions: Members (with the count), Pinned messages, Notifications and Call,
//! each "coming soon" until its screen is built (§9.8: shown, disabled, its tooltip saying what
//! it will do), and Details, which shows or hides the right panel (⌘.). A place that isn't a
//! channel (the Inbox, say) is titled with its name.
//!
//! It redraws when the channel's model, the place or the right panel's state changes.

use gpui::{Context, Entity, FocusHandle, Subscription};
use kizuna_client_view::shell::{ChannelHeaderArgs, HeaderChannel};
use kizuna_client_view::{ChannelHeaderModel, Glyph};
use kizuna_session::{Feed, Session, rendered};
use kizuna_ui_kit::button::icon_button;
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
    place: Option<Place>,
    details_open: bool,
    details: FocusHandle,
    _nav: Subscription,
}

fn channel(header: &mut Header) -> &mut Feed<ChannelHeaderModel> {
    match &mut header.channel {
        Some(feed) => feed,
        None => unreachable!("only observed while a channel is open"),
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
        let mut header = Self {
            session,
            nav,
            channel: None,
            place: None,
            details_open: false,
            details: cx.focus_handle().tab_stop(true),
            _nav: observing,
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
        if self.place != place {
            self.place = place;
            cx.notify();
        }
    }

    /// The channel's actions; all but Details are coming soon.
    fn actions(&self, channel: &HeaderChannel) -> Vec<AnyElement> {
        let soon = |id: &'static str, glyph: Icon, label: SharedString, reason: &'static str| {
            icon_button(id, glyph, label)
                .disabled(true)
                .reason(reason)
                .into_any_element()
        };
        vec![
            soon(
                "header-members",
                Icon::Users,
                channel.members_label.clone().into(),
                "The member list is coming soon.",
            ),
            soon(
                "header-pins",
                Icon::Pin,
                "Pinned messages".into(),
                "Pinned messages are coming soon.",
            ),
            soon(
                "header-notifications",
                Icon::Bell,
                "Notifications".into(),
                "Notification settings for this channel are coming soon.",
            ),
            soon(
                "header-call",
                Icon::Phone,
                "Call".into(),
                "Voice calls are coming soon.",
            ),
            icon_button("header-details", Icon::InfoCircle, "Details")
                .toggle_state(self.details_open)
                .shortcut(names::TOGGLE_RIGHT_PANEL)
                .focusable(&self.details)
                .on_click(|_, window, cx| window.dispatch_action(Box::new(ToggleRightPanel), cx))
                .into_any_element(),
        ]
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
        let header = match (self.place, &shown) {
            (Some(Place::Channel(_)), Some(channel)) => {
                pane_header("channel-title", channel.name.clone(), 1)
                    .leading(
                        icon(glyph(channel.glyph))
                            .icon_size(IconSize::Md)
                            .color(IconColor::Muted),
                    )
                    .subtitle("channel-topic", channel.topic.clone())
                    .children(self.actions(channel))
                    .into_any_element()
            }
            (Some(place), _) if !matches!(place, Place::Channel(_)) => {
                pane_header("place-title", place.title(), 1).into_any_element()
            }
            // The channel's list is still on its way: the bar, empty, so nothing moves.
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
