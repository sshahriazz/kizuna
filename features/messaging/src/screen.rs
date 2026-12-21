//! One channel's messages (docs/04 §9.6): the list as a cached region, the jump pills over it,
//! the typing line under it, and the screen's states (the skeleton while the first page loads,
//! the screen error with Try again if it failed, the empty channel's words).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StyleRefinement, Styled as _, Subscription, Task,
    Window, canvas, div,
};
use kizuna_client_view::channel::{ChannelArgs, ListState, RowKey, words};
use kizuna_client_view::{ChannelView, Window as ListWindow};
use kizuna_session::{
    ChannelId, CommandId, Intent, MessageId, Observed, PersonId, ReadStateIntent, Session,
    SessionEvent, WorkspaceId, rendered,
};
use kizuna_ui_kit::a11y;
use kizuna_ui_kit::emoji::EmojiPicker;
use kizuna_ui_kit::icon::Icon;
use kizuna_ui_kit::list_item::{JumpPill, JumpPillEvent};
use kizuna_ui_kit::menu::Menu;
use kizuna_ui_kit::overlay::{Dialog, Slot};
use kizuna_ui_kit::prelude::ActiveTheme as _;
use kizuna_ui_kit::status::{
    SkeletonShape, empty_state, inline_empty, inline_error, screen_error, skeleton,
};
use kizuna_ui_kit::virtual_list::{Row, VirtualList, VirtualListEvent, drawing};

use crate::announce::Announcer;
use crate::clock::Clock;
use crate::frame::Frame;
use crate::names::{BLANK_ROW, LIST_VIEW, REPLIES_LIST_VIEW, REPLIES_VIEW, SCREEN_VIEW};
use crate::rows::{self, Acts, RowCache, RowViews};
use crate::thread::Replies;
use crate::typing::TypingView;
use crate::who::Tips;

/// How many messages the skeleton stands for.
const SKELETON_MESSAGES: usize = 6;

/// What the screen asks of whoever shows it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChannelEvent {
    /// Open `person`'s profile by their name drawn at `at`.
    Profile {
        person: PersonId,
        at: gpui::Bounds<gpui::Pixels>,
    },
    /// Open this thread (its summary was pressed): the right panel shows it.
    OpenThread(kizuna_client_view::threads::ThreadRef),
    /// Reply to this message: the composer's reply mode, focused.
    Reply(MessageId),
    /// Edit your message in the composer.
    Edit(MessageId),
    /// Back to the composer (Esc in the list).
    Compose,
}

impl gpui::EventEmitter<ChannelEvent> for ChannelScreen {}

/// A channel's messages. Make it with `cx.new` and [`ChannelScreen::new`] when the channel
/// shows; call [`ChannelScreen::leave`] when it stops showing.
pub struct ChannelScreen {
    pub(crate) session: Entity<Session>,
    pub(crate) channel: ChannelId,
    /// The model, kept by the screen and read by the list's rows as they draw.
    pub(crate) view: Rc<RefCell<ChannelView>>,
    /// The rows in view and the time the model is built for.
    pub(crate) args: ChannelArgs,
    /// The rows put together once, shared with the list's rows as they draw.
    pub(crate) cache: Rc<RefCell<RowCache>>,
    /// The rows' views (each row cached on its own, keeping its motion), shared likewise.
    pub(crate) views: Rc<RefCell<RowViews>>,
    pub(crate) list: Entity<VirtualList>,
    pub(crate) top: Entity<JumpPill>,
    pub(crate) bottom: Entity<JumpPill>,
    typing: Entity<TypingView>,
    root: FocusHandle,
    pub(crate) slot: Slot<EmojiPicker>,
    /// The message the open picker reacts to.
    pub(crate) picking: Option<MessageId>,
    /// A message's menus (its actions, its quick reactions).
    pub(crate) menu: Slot<Menu>,
    /// The delete confirmation.
    pub(crate) dialog: Slot<Dialog>,
    /// Who reacted, shared with the rows as they draw (`who`).
    pub(crate) tips: Rc<RefCell<Tips>>,
    /// Reactors asked for: by command, the message, emoji and count.
    pub(crate) asked_reactors: HashMap<CommandId, (MessageId, SharedString, u32)>,
    /// A thread being started: the command and its root.
    pub(crate) starting: Option<(CommandId, MessageId)>,
    /// Where the last message menu opened (a profile opened from it opens there).
    pub(crate) acted_at: gpui::Point<gpui::Pixels>,
    /// The row whose toolbar the pointer is on (held hovered by the list).
    pub(crate) held: Option<RowKey>,
    /// What the list's rows share with the screen as they draw (`frame`).
    pub(crate) frame: Rc<Frame>,
    /// Where the "New messages" divider is among the loaded rows.
    pub(crate) divider: Option<usize>,
    /// On the way to the first unread message (the top pill was pressed); the reader moving the
    /// list (`VirtualListEvent::ReaderMoved`) or leaving the channel stops it.
    pub(crate) seeking: bool,
    /// On the way to a message not loaded (`jump`): its page is asked for.
    pub(crate) jumping: Option<MessageId>,
    /// The last message a jump landed on (tests).
    pub(crate) landed: Option<MessageId>,
    /// New messages said politely.
    pub(crate) announcer: Announcer,
    /// A refresh is on its way.
    pub(crate) pending: bool,
    /// Who you are, as the model was last built for.
    pub(crate) me: Option<PersonId>,
    /// The last message marked read.
    pub(crate) marked: u64,
    /// The window is in front (only then is what shows read); watched from the first render.
    pub(crate) active: bool,
    pub(crate) activation: Option<Subscription>,
    /// A thread's replies ([`ChannelScreen::replies`]): its thread and root.
    pub(crate) replies: Option<Replies>,
    _minutes: Task<()>,
    _observed: Vec<Observed>,
    _subscriptions: Vec<Subscription>,
}

impl ChannelScreen {
    /// `channel` (of `workspace`; `None`: a DM or group), built now from what the engine has.
    pub fn new(
        session: Entity<Session>,
        channel: ChannelId,
        workspace: Option<WorkspaceId>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::make(session, channel, workspace, None, cx)
    }

    /// The screen on `channel`: a channel's, or a thread's `replies`.
    pub(crate) fn make(
        session: Entity<Session>,
        channel: ChannelId,
        workspace: Option<WorkspaceId>,
        replies: Option<Replies>,
        cx: &mut Context<Self>,
    ) -> Self {
        let clock = Clock::current(cx);
        let args = ChannelArgs {
            channel,
            workspace,
            window: ListWindow::new(0, ListWindow::MAX_ROWS),
            now: clock.minute(),
            calendar: clock.calendar().clone(),
        };
        let me = session.read(cx).engine().me();
        let view = Rc::new(RefCell::new(ChannelView::new(
            session.read(cx).engine(),
            args.clone(),
        )));
        let frame = Rc::new(Frame::default());
        let cache: Rc<RefCell<RowCache>> = Rc::default();
        let views: Rc<RefCell<RowViews>> = Rc::default();
        let tips: Rc<RefCell<Tips>> = Rc::default();
        let acts = Acts::new(cx.weak_entity(), replies.is_some(), Rc::clone(&tips));
        let label = SharedString::from(if replies.is_some() {
            kizuna_client_view::threads::words::REPLIES.to_owned()
        } else {
            view.borrow().model().a11y_label.clone()
        });
        // A thread's replies count apart from the main pane's list.
        let list_view = if replies.is_some() {
            REPLIES_LIST_VIEW
        } else {
            LIST_VIEW
        };
        let list = {
            let (view, frame, cache, views) = (
                Rc::clone(&view),
                Rc::clone(&frame),
                Rc::clone(&cache),
                Rc::clone(&views),
            );
            cx.new(|cx| {
                VirtualList::new(
                    label,
                    0,
                    0,
                    move |position, window, cx| {
                        // Counted once per row laid out: the list redrew.
                        rendered(list_view, cx);
                        acts.after_frame(cx);
                        let prepared = {
                            let view = view.borrow();
                            position
                                .checked_sub(frame.before.get())
                                .and_then(|i| view.model().rows.get(i))
                                .map(|row| (row.key(), cache.borrow_mut().get(row)))
                        };
                        match prepared {
                            Some((key, prepared)) => {
                                let shown = drawing().unwrap_or_default();
                                let (label, space) = rows::meta(&prepared, cx);
                                let mut views = views.borrow_mut();
                                let row = views.view(key, &prepared, shown, &acts, cx);
                                let element = views.element(&row, window, cx);
                                Row::new(label, element).space_before(space)
                            }
                            None => {
                                // Outside the model's window: the screen moves it here after
                                // this frame; until then it holds the place of a row.
                                rendered(BLANK_ROW, cx);
                                frame.missed.borrow_mut().insert(position);
                                Row::new(SharedString::default(), div().h(frame.estimate.get()))
                            }
                        }
                    },
                    cx,
                )
            })
        };
        let bottom = cx.new(|cx| JumpPill::new(&list, cx));
        let top = cx.new(|cx| JumpPill::first_unread(&list, cx));
        let typing = cx.new(|cx| TypingView::new(&session, channel, cx));
        let root = cx.focus_handle();
        let subscriptions = vec![
            cx.subscribe(&list, |screen, _, event: &VirtualListEvent, cx| {
                screen.on_list(*event, cx);
            }),
            cx.subscribe(&top, |screen, _, _: &JumpPillEvent, cx| {
                screen.first_unread(cx);
            }),
            cx.subscribe(
                &session,
                |screen, _, event: &SessionEvent, cx| match event {
                    SessionEvent::Sent { channel, local, id } if *channel == screen.channel => {
                        // Before the refresh the topic scheduled, so the row keeps its key.
                        screen.view.borrow_mut().sent(*local, *id);
                    }
                    SessionEvent::Reply(id, answer) => {
                        let reply = answer.as_ref().ok();
                        screen.reactors_came(*id, reply, cx);
                        screen.thread_came(*id, reply, cx);
                    }
                    _ => {}
                },
            ),
        ];
        let minutes = Self::minutes(cx);
        let mut screen = Self {
            session,
            channel,
            view,
            args,
            cache,
            views,
            list,
            top,
            bottom,
            typing,
            slot: Slot::new(&root),
            menu: Slot::new(&root),
            dialog: Slot::new(&root),
            tips,
            asked_reactors: HashMap::new(),
            starting: None,
            acted_at: gpui::Point::default(),
            held: None,
            root,
            picking: None,
            frame,
            divider: None,
            seeking: false,
            jumping: None,
            landed: None,
            announcer: Announcer::default(),
            pending: false,
            me,
            marked: 0,
            active: false,
            activation: None,
            replies,
            _minutes: minutes,
            _observed: Vec::new(),
            _subscriptions: subscriptions,
        };
        screen._observed = screen.observe(cx);
        if screen.replies.is_none() {
            // The divider stays where the channel was read up to while it shows. (A thread's
            // replies never say they are viewed: the main pane's channel keeps its divider.)
            screen.intent(
                Intent::ReadState(ReadStateIntent::Viewing {
                    channel: Some(channel),
                }),
                cx,
            );
        }
        screen.start(cx);
        screen
    }

    /// The channel it shows.
    #[must_use]
    pub const fn channel(&self) -> ChannelId {
        self.channel
    }

    /// The model as last built (tests).
    #[must_use]
    pub fn model(&self) -> kizuna_client_view::ChannelModel {
        self.view.borrow().model().clone()
    }

    /// The list (tests, the host's focus).
    #[must_use]
    pub const fn list(&self) -> &Entity<VirtualList> {
        &self.list
    }

    /// The pill at the top, "Jump to first unread" (tests).
    #[must_use]
    pub const fn first_unread_pill(&self) -> &Entity<JumpPill> {
        &self.top
    }

    /// What the screen last said of new messages (tests).
    #[must_use]
    pub fn announced(&self) -> SharedString {
        self.announcer.last_said().clone()
    }

    /// Who reacted with `emoji` to `message` as its chip's tooltip and description say, once
    /// known (tests).
    #[must_use]
    pub fn who_reacted_said(
        &self,
        message: MessageId,
        emoji: &str,
    ) -> Option<(SharedString, SharedString)> {
        self.tips.borrow().said(message, emoji)
    }

    /// Whether it is still on the way to the first unread message (tests).
    #[must_use]
    pub const fn is_seeking(&self) -> bool {
        self.seeking
    }

    /// The channel stops showing: its "New messages" divider may move again, and the way to
    /// the first unread stops. (A thread's replies never said they were viewed.)
    pub fn leave(&mut self, cx: &mut Context<Self>) {
        self.stop_jumping(cx);
        if self.replies.is_some() {
            return;
        }
        self.intent(
            Intent::ReadState(ReadStateIntent::Viewing { channel: None }),
            cx,
        );
    }
}

impl Render for ChannelScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = if self.replies.is_some() {
            REPLIES_VIEW
        } else {
            SCREEN_VIEW
        };
        rendered(name, cx);
        if self.activation.is_none() {
            self.watch_activation(window, cx);
        }
        let thread_root = self.root_element(window, cx);
        let (state, note, empty) = {
            let view = self.view.borrow();
            let model = view.model();
            (model.state, model.note.clone(), model.keys.is_empty())
        };
        let typing_line = cx.theme().layout.typing_line;
        let retry = cx.listener(|screen: &mut Self, _: &gpui::ClickEvent, _, cx| {
            screen.retry_latest(cx);
        });
        let body = match state {
            ListState::NotOpen | ListState::Loading => skeleton(
                "channel-loading",
                words::LOADING,
                SkeletonShape::Messages(SKELETON_MESSAGES),
            )
            .into_any_element(),
            ListState::Failed => {
                let note = note.clone();
                let text = note
                    .as_ref()
                    .map_or(words::LOAD_FAILED, |n| n.text.as_str())
                    .to_owned();
                let detail = note.and_then(|n| n.detail).unwrap_or_default();
                screen_error("channel-failed", text, detail)
                    .on_retry(retry)
                    .into_any_element()
            }
            ListState::Ready if empty && self.replies.is_some() => {
                let theme = cx.theme();
                inline_empty("replies-empty", Self::no_replies(), theme).into_any_element()
            }
            ListState::Ready if empty => {
                empty_state("channel-empty", Icon::Hash, words::EMPTY).into_any_element()
            }
            ListState::Ready => self
                .keyed(div(), cx)
                .relative()
                .size_full()
                // The list's width this frame, measured before the list draws its rows (a row
                // is laid out cached only at the width it measured at), and the list's pass
                // begins (the list draws only when this does).
                .child({
                    let views = std::rc::Rc::clone(&self.views);
                    canvas(
                        move |bounds, _, _| {
                            let mut views = views.borrow_mut();
                            views.width.set(bounds.size.width);
                            views.next_pass();
                        },
                        |_, (), _, _| {},
                    )
                    .absolute()
                    .size_full()
                })
                // Thin, uncached: its rows are the cached parts, so one row's motion redraws
                // that row alone, the list only arranging the others again (docs/04 §7.3 "Row").
                .child(div().size_full().child(self.list.clone()))
                .child(self.top.clone())
                .child(self.bottom.clone())
                .into_any_element(),
        };
        // A newer page (or the newest again) failed while the list shows: said under it.
        let newer = match (&note, state) {
            (Some(note), ListState::Ready) if note.retry.is_some() && !empty => {
                let screen = cx.weak_entity();
                Some(
                    inline_error("newer-failed", note.text.clone()).on_retry(move |_, _, cx| {
                        let _ = screen.update(cx, |screen, cx| screen.retry_latest(cx));
                    }),
                )
            }
            _ => None,
        };
        let overlay = self.slot.render();
        let (menu, dialog) = (self.menu.render(), self.dialog.render());
        self.menu_closed(cx);
        let said = self.announcer.region();
        div()
            .id("channel-screen")
            .track_focus(&self.root)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .children(thread_root)
            .child(div().flex_1().min_h_0().w_full().child(body))
            .children(newer)
            .child(a11y::cached(
                self.typing.clone(),
                StyleRefinement::default()
                    .flex_none()
                    .w_full()
                    .h(typing_line),
                window,
            ))
            .children(said)
            .children(overlay)
            .children(menu)
            .children(dialog)
    }
}
