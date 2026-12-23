//! The pins panel (slice 7.5; the sample's `messaging.pins`): in the right panel, headed
//! "Pinned messages, 4" with its close button, the channel's pinned messages newest pin first,
//! each a card with its author (their face at `size-avatar-20` and name), time and words (three
//! lines at most). Fetched as it opens; a push changes it at once (the store's).
//!
//! **Keys.** The cards are one Tab stop (↑ ↓, Home and End): Enter, or a press, shows the
//! message in its place ([`PinsEvent::Jump`]; the conversation loads around one far back, and
//! says so of one deleted meanwhile). Those who may pin unpin with a card's Unpin (the next Tab
//! stop) or Delete; focus stays in the list, on Close once it is empty.

use gpui::{Context, Entity, EventEmitter, FocusHandle, KeyDownEvent, ScrollHandle};
use kizuna_client_engine::MessagingIntent;
use kizuna_client_view::channels::words::{CLOSE_PINS, PINS, PINS_EMPTY, PINS_HOW, UNPIN};
use kizuna_client_view::channels::{PinRow, PinsArgs, PinsModel};
use kizuna_session::{ChannelId, Feed, Intent, MessageId, Session, WorkspaceId, rendered};
use kizuna_ui_kit::avatar::{AvatarSize, Person, avatar};
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::card::card;
use kizuna_ui_kit::focus::{self, Axis, RovingList};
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
    /// Show the message in its place in the conversation.
    Jump(MessageId),
}

/// The pins panel for one channel.
pub struct PinsPanel {
    session: Entity<Session>,
    feed: Feed<PinsModel>,
    close: FocusHandle,
    retry: FocusHandle,
    /// The cards' roving focus, each known by its message.
    rows: RovingList,
    /// Each card's Unpin; the active card's is a Tab stop.
    unpins: Vec<FocusHandle>,
    /// The cards' scroll: the keyboard's card is kept in sight.
    scroll: ScrollHandle,
}

impl EventEmitter<PinsEvent> for PinsPanel {}

fn feed(panel: &mut PinsPanel) -> &mut Feed<PinsModel> {
    &mut panel.feed
}

fn rows_of(panel: &mut PinsPanel) -> &mut RovingList {
    &mut panel.rows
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
            rows: RovingList::new(Vec::new(), false, cx),
            unpins: Vec::new(),
            scroll: ScrollHandle::new(),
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

    fn unpin(&mut self, message: MessageId, cx: &mut Context<Self>) {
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

    /// Unpins `message`, for those who may.
    fn unpin_active(&mut self, event: &KeyDownEvent, window: &Window, cx: &mut Context<Self>) {
        let model = self.feed.model();
        if !matches!(event.keystroke.key.as_str(), "delete" | "backspace") || !model.may_unpin {
            return;
        }
        let focused = self.rows.focused(window).and_then(|i| model.rows.get(i));
        if let Some(message) = focused.map(|row| row.message) {
            self.unpin(message, cx);
            cx.stop_propagation();
        }
    }

    /// The cards follow the model; focus on one that went (or on its Unpin) goes to the card
    /// now in its place, or to Close.
    fn follow_rows(&mut self, m: &PinsModel, window: &mut Window, cx: &mut Context<Self>) {
        self.rows.sync(window);
        let on_unpin = self.unpins.iter().position(|h| h.is_focused(window));
        let was_in = on_unpin.is_some() || self.rows.focused(window).is_some();
        let keys = m.rows.iter().map(|r| r.message.to_string().into());
        let labels = m.rows.iter().map(|r| r.a11y_label.clone().into());
        self.rows.set_keyed(keys.collect(), labels.collect(), cx);
        while self.unpins.len() < m.rows.len() {
            self.unpins.push(cx.focus_handle());
        }
        if let Some(at) = on_unpin.filter(|&at| at < m.rows.len()) {
            self.rows.select(at);
        } else if was_in && self.rows.focused(window).is_none() {
            cx.defer_in(window, |panel, window, cx| {
                if panel.rows.is_empty() {
                    window.focus(&panel.close, cx);
                } else {
                    panel.rows.focus_active(window, cx);
                }
            });
        }
    }

    /// `row`, the `i`th: its card, and its Unpin over the card's corner.
    fn row(&self, i: usize, row: &PinRow, m: &PinsModel, cx: &mut Context<Self>) -> AnyElement {
        let message = row.message;
        let s = cx.theme().space;
        let author = Person::new(&row.author_id.to_string(), row.author.clone());
        let handle = self.unpins[i].clone().tab_stop(i == self.rows.active());
        let unpin = icon_button(("pin-unpin", i), Icon::Pin, UNPIN)
            .focusable(&handle)
            .disabled(!m.may_unpin)
            .on_click(cx.listener(move |p, _, _, cx| p.unpin(message, cx)));
        let unpin = match m.unpin_reason {
            Some(why) => unpin.reason(why),
            None => unpin,
        };
        let who = div()
            .flex()
            .items_center()
            .gap(s.s2)
            // Clear of Unpin, over the card's corner.
            .pr(cx.theme().size.control)
            .child(
                avatar(("pin-face", i), &author)
                    .avatar_size(AvatarSize::S20)
                    .decorative(),
            )
            .child(strong(row.author.clone()).truncate())
            .child(caption(row.time.clone()));
        div()
            .id(("pin", i))
            .role(Role::ListItem)
            .aria_position_in_set(i + 1)
            .aria_size_of_set(m.rows.len())
            .debug_selector(move || format!("pin-{i}"))
            .px(s.s3)
            .pt(if i == 0 { s.s3 } else { s.s2 })
            .when(i + 1 == m.rows.len(), |row| row.pb(s.s3))
            .child(
                div()
                    .relative()
                    .child(
                        card(("pin-card", i), row.a11y_label.clone())
                            .focusable(&self.rows.handle(i))
                            .on_click(
                                cx.listener(move |_, _, _, cx| cx.emit(PinsEvent::Jump(message))),
                            )
                            .child(who)
                            .child(secondary(row.text.clone()).clamp(3)),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(s.s1)
                            .right(s.s1)
                            .block_mouse_except_scroll()
                            .child(unpin),
                    ),
            )
            .into_any_element()
    }

    /// The pinned messages, one Tab stop.
    fn list(&self, m: &PinsModel, cx: &mut Context<Self>) -> AnyElement {
        let rows: Vec<AnyElement> = m
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| self.row(i, row, m, cx))
            .collect();
        let list = div()
            .id("pins-list")
            .role(Role::List)
            .aria_label(SharedString::new_static(PINS))
            .size_full()
            .on_key_down(cx.listener(|p, event: &KeyDownEvent, window, cx| {
                p.unpin_active(event, window, cx);
            }))
            // The cards are the scroller's own children, so it can bring one into sight.
            .child(
                scroll_area("pins-scroll")
                    .track(&self.scroll)
                    .children(rows),
            );
        let to_card = |p: &mut Self, i: usize, _: &mut Window, _: &mut Context<Self>| {
            p.scroll.scroll_to_item(i);
        };
        focus::roving(list, Axis::Vertical, rows_of, to_card, cx).into_any_element()
    }
}

impl Render for PinsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        rendered(PINS_VIEW, cx);
        let m = self.feed.model().clone();
        self.follow_rows(&m, window, cx);
        let close = icon_button("pins-close", Icon::X, CLOSE_PINS)
            .focusable(&self.close)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(PinsEvent::Close)));
        let header = pane_header("pins-title", m.heading.clone(), 2)
            .kind(TitleKind::Pane)
            .child(close);
        let s = cx.theme().space;
        // The list scrolls its own cards; anything else is short, inset.
        let inset = |body: AnyElement| div().p(s.s3).child(body).into_any_element();
        let body: AnyElement = match (&m.failed, m.note) {
            (Some(why), _) => inset(
                inline_error("pins-failed", why.clone())
                    .focusable(&self.retry)
                    .on_retry(cx.listener(|p, _, _, cx| p.fetch(cx)))
                    .into_any_element(),
            ),
            (None, Some(note)) if note != PINS_EMPTY => {
                inset(skeleton("pins-loading", note, SkeletonShape::Rows(3)).into_any_element())
            }
            (None, Some(note)) => inset(
                empty_state("pins-empty", Icon::Pin, note)
                    .level(3)
                    .sentence(PINS_HOW)
                    .placement(Placement::Panel)
                    .into_any_element(),
            ),
            (None, None) => self.list(&m, cx),
        };
        div()
            .id("pins")
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(div().flex_1().min_h_0().child(body))
    }
}
