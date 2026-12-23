//! The pins panel (slice 7.5; the sample's `messaging.pins`): in the right panel, headed
//! "Pinned messages, 4" with its close button, the channel's pinned messages newest pin first,
//! each with its author (their face at `size-avatar-20` and name), time and words and, for those who may pin, Unpin. Fetched as it
//! opens; a push changes it at once (the store's).
//!
//! Pinning a message is its actions' (coming soon, said under an empty list).

use gpui::{Context, Entity, EventEmitter, FocusHandle};
use kizuna_client_engine::MessagingIntent;
use kizuna_client_view::channels::words::{CLOSE_PINS, PINS, PINS_EMPTY, PINS_HOW_SOON, UNPIN};
use kizuna_client_view::channels::{PinsArgs, PinsModel};
use kizuna_session::{ChannelId, Feed, Intent, Session, WorkspaceId, rendered};
use kizuna_ui_kit::avatar::{AvatarSize, Person, avatar};
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::prelude::*;
use kizuna_ui_kit::scroll::scroll_area;
use kizuna_ui_kit::shell::{TitleKind, pane_header};
use kizuna_ui_kit::status::{Placement, SkeletonShape, empty_state, inline_error, skeleton};
use kizuna_ui_kit::text::{caption, secondary, strong};

use crate::clock::Clock;
use crate::names::PINS_VIEW;

/// What the panel asks of its host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinsEvent {
    Close,
}

/// The pins panel for one channel.
pub struct PinsPanel {
    session: Entity<Session>,
    feed: Feed<PinsModel>,
    close: FocusHandle,
    retry: FocusHandle,
    /// Each row's Unpin, a Tab stop.
    unpins: Vec<FocusHandle>,
}

impl EventEmitter<PinsEvent> for PinsPanel {}

fn feed(panel: &mut PinsPanel) -> &mut Feed<PinsModel> {
    &mut panel.feed
}

impl PinsPanel {
    /// `channel`'s pins (of `workspace`; `None`: a DM's), its close button taking focus
    /// through `close` (the host's).
    pub fn new(
        session: Entity<Session>,
        channel: ChannelId,
        workspace: Option<WorkspaceId>,
        close: FocusHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        let clock = Clock::current(cx);
        let args = PinsArgs {
            channel,
            workspace,
            calendar: clock.calendar().clone(),
            now_ms: clock.now_ms(),
        };
        let mut panel = Self {
            feed: Feed::new(&session, args, feed, cx),
            session,
            close,
            retry: cx.focus_handle().tab_stop(true),
            unpins: Vec::new(),
        };
        panel.fetch(cx);
        panel
    }

    /// The channel it shows.
    #[must_use]
    pub fn channel(&self) -> ChannelId {
        self.feed.model().channel
    }

    fn fetch(&mut self, cx: &mut Context<Self>) {
        let channel = self.channel();
        self.session.update(cx, |s, cx| {
            s.handle(
                Intent::Messaging(MessagingIntent::FetchPins { channel }),
                cx,
            );
        });
    }

    fn unpin(&mut self, message: kizuna_session::MessageId, cx: &mut Context<Self>) {
        let channel = self.channel();
        let intent = Intent::Messaging(MessagingIntent::Pin {
            channel,
            message,
            pinned: false,
        });
        self.session.update(cx, |s, cx| {
            s.handle(intent, cx);
        });
    }
}

impl Render for PinsPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(PINS_VIEW, cx);
        let m = self.feed.model().clone();
        while self.unpins.len() < m.rows.len() {
            self.unpins.push(cx.focus_handle().tab_stop(true));
        }
        let close = icon_button("pins-close", Icon::X, CLOSE_PINS)
            .focusable(&self.close)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(PinsEvent::Close)));
        let header = pane_header("pins-title", m.heading.clone(), 2)
            .kind(TitleKind::Pane)
            .child(close);
        let theme = cx.theme().clone();
        let s = &theme.space;
        let body: AnyElement = match (&m.failed, m.note) {
            (Some(why), _) => inline_error("pins-failed", why.clone())
                .focusable(&self.retry)
                .on_retry(cx.listener(|p, _, _, cx| p.fetch(cx)))
                .into_any_element(),
            (None, Some(note)) if note != PINS_EMPTY => {
                skeleton("pins-loading", note, SkeletonShape::Rows(3)).into_any_element()
            }
            (None, Some(note)) => empty_state("pins-empty", Icon::Pin, note)
                .level(3)
                .sentence(PINS_HOW_SOON)
                .placement(Placement::Panel)
                .into_any_element(),
            (None, None) => {
                let rows = m.rows.iter().enumerate().map(|(i, row)| {
                    let message = row.message;
                    let author = Person::new(&row.author_id.to_string(), row.author.clone());
                    let unpin = icon_button(("pin-unpin", i), Icon::Pin, UNPIN)
                        .focusable(&self.unpins[i])
                        .disabled(!m.may_unpin)
                        .on_click(cx.listener(move |p, _, _, cx| p.unpin(message, cx)));
                    let unpin = match m.unpin_reason {
                        Some(why) => unpin.reason(why),
                        None => unpin,
                    };
                    div()
                        .id(("pin", i))
                        .role(Role::ListItem)
                        .aria_label(SharedString::from(row.a11y_label.clone()))
                        .flex()
                        .flex_col()
                        .gap(s.s1)
                        .py(s.s2)
                        .border_b(theme.line.divider)
                        .border_color(theme.colors.border_subtle)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(s.s2)
                                .child(
                                    avatar(("pin-face", i), &author)
                                        .avatar_size(AvatarSize::S20)
                                        .decorative(),
                                )
                                .child(strong(row.author.clone()).truncate())
                                .child(caption(row.time.clone()))
                                .child(div().flex_1())
                                .child(unpin),
                        )
                        .child(secondary(row.text.clone()))
                });
                div()
                    .id("pins-list")
                    .role(Role::List)
                    .aria_label(SharedString::new_static(PINS))
                    .flex()
                    .flex_col()
                    .children(rows)
                    .into_any_element()
            }
        };
        div()
            .id("pins")
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(scroll_area("pins-scroll").child(div().px(s.s4).py(s.s3).child(body))),
            )
    }
}
