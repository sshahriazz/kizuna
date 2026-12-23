//! The composer view: its parts, the channel it writes to, and opening another.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, IntoElement, Pixels,
    SharedString, Styled as _, Subscription, Task, canvas, px,
};
use kizuna_client_view::composer::draft::ReplyTo;
use kizuna_client_view::composer::{COUNTDOWN_TICK, ComposerArgs, ComposerModel, Mode, words};
use kizuna_client_view::forum::{LocalId, NewPost};
use kizuna_session::{
    ChannelId, Feed, MessageId, Moment, Observed, PersonId, Session, SessionEvent, Topic,
    WorkspaceId, observe_topic,
};
use kizuna_ui_kit::emoji::EmojiPicker;
use kizuna_ui_kit::icon::{Icon, IconMoment, IconSize};
use kizuna_ui_kit::menu::Menu;
use kizuna_ui_kit::motion::MomentPlayer;
use kizuna_ui_kit::overlay::{Dialog, Slot, TriggerBounds};
use kizuna_ui_kit::text_editor::{TextEditor, TextEditorEvent};

use crate::drafts::Book;
use crate::later::Going;
use crate::names::COMPOSER;
use crate::people::{Looking, People};

/// The Tab stops of the tools the composer draws itself.
pub(crate) struct Stops {
    pub add: FocusHandle,
    pub mention: FocusHandle,
    pub emoji: FocusHandle,
    pub attach: FocusHandle,
    pub send: FocusHandle,
}

/// The wall clock, ms since the epoch, as the host keeps it (a send says when it was written;
/// the engine reads no clock). The host passes it in: a feature reads no other feature's clock.
pub type WallClock = Rc<dyn Fn(&App) -> i64>;

/// In a forum (S16): the title and tags a send starts its post with, read as it sends; or
/// why it can't start one yet (the title's rule), which the host shows by its title.
pub type PostOf = Rc<dyn Fn(&App) -> Result<NewPost, &'static str>>;

/// What the composer tells its host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComposerEvent {
    /// It sent what was written (the engine took it; it may wait for the connection): the
    /// message's local id while it is on its way, if the engine gave one.
    Sent(Option<LocalId>),
    /// A new post wasn't sent: its [`PostOf`] said why (the words stay in the field).
    PostRefused(&'static str),
}

impl EventEmitter<ComposerEvent> for ComposerView {}

/// The open channel's composer. Make it with `cx.new` and [`ComposerView::new`]; show a
/// channel with [`ComposerView::open`].
pub struct ComposerView {
    pub(crate) session: Entity<Session>,
    /// When a send was written.
    pub(crate) wall: WallClock,
    pub(crate) editor: Entity<TextEditor>,
    /// Send's plane, in its own leaf view: it nudges along its heading when the composer takes
    /// a send (docs/04 §8.6 `send`), redrawing only itself and the thin views above it.
    pub(crate) send_icon: Entity<IconMoment>,
    /// The model of the channel open, `None` while none is.
    pub(crate) model: Option<Feed<ComposerModel>>,
    /// The F6 region's container (the host's).
    pub(crate) container: FocusHandle,
    pub(crate) stops: Stops,
    /// The emoji picker, opened from `smile`.
    pub(crate) slot: Slot<EmojiPicker>,
    /// Where `smile` was drawn: the picker opens over it.
    pub(crate) smile: TriggerBounds,
    /// The "Add" menu, opened from `plus`, and where that was drawn.
    pub(crate) menu: Slot<Menu>,
    pub(crate) plus: TriggerBounds,
    /// The dialog a message's time is chosen in.
    pub(crate) dialog: Slot<Dialog>,
    /// The message being scheduled, until the server answers.
    pub(crate) scheduling: Option<Going>,
    /// When the message just scheduled goes, said over the frame until the next change.
    pub(crate) scheduled: Option<SharedString>,
    /// The height of what it drew last, measured as it draws.
    pub(crate) height: Rc<Cell<Pixels>>,
    /// The height of the pane it is in, as the host measured it ([`Self::measure_pane`]).
    pub(crate) pane: Rc<Cell<Pixels>>,
    /// The people the `@` picker offers, and the asking for them.
    pub(crate) looking: Rc<RefCell<Looking>>,
    /// Where previews are made and pasted pictures kept (the app's own cache folder).
    pub(crate) previews: Option<PathBuf>,
    /// Each channel's draft, and syncing it.
    pub(crate) book: Book,
    /// What the engine refused, said over the frame until the next change.
    pub(crate) refused: Option<SharedString>,
    /// Slow mode's words, said once as it starts (a polite live region).
    pub(crate) slow_said: Option<SharedString>,
    /// Turns slow mode's countdown while it runs.
    pub(crate) ticking: Option<Task<()>>,
    /// In a thread: its sends go to its channel too ("Also send to #design", S9).
    pub(crate) also_to_channel: bool,
    /// In a forum: what its sends start their post with (S16's new post).
    pub(crate) new_post: Option<PostOf>,
    /// Its landmark's name, and its region's id and debug selector: "Composer", or a
    /// thread's beside it ([`ComposerView::set_landmark`]).
    pub(crate) landmark: (&'static str, &'static str),
    /// Files picked whose previews are being made: their tiles show at once.
    pub(crate) preparing: crate::files::Preparing,
    _drafts: Observed,
    _subscriptions: Vec<Subscription>,
}

/// The model's arguments carry the time: slow mode counts down from it.
fn retime(args: &mut ComposerArgs, now: Moment) {
    args.now = now;
}

/// The view's model, for the feed's observers.
pub(crate) fn feed(view: &mut ComposerView) -> &mut Feed<ComposerModel> {
    match view.model.as_mut() {
        Some(model) => model,
        // A feed observes only once it exists, so its observers find it.
        None => unreachable!("a feed's observer runs only once the feed exists"),
    }
}

impl ComposerView {
    /// A composer on `session`; `container` is the F6 region it is drawn in, and `wall` the
    /// host's wall clock. It shows nothing until a channel is open ([`ComposerView::open`]).
    pub fn new(
        session: Entity<Session>,
        container: FocusHandle,
        wall: WallClock,
        cx: &mut Context<Self>,
    ) -> Self {
        let looking = Rc::default();
        let pane = Rc::new(Cell::new(px(0.)));
        let people = People::new(&session, &looking);
        let me = cx.weak_entity();
        let editor = cx.new(|cx| {
            TextEditor::rich(words::MESSAGE, cx)
                // One line at rest, growing as it fills (docs/04 §5: "one text line + its tool
                // row").
                .min_lines(1.0)
                .placeholder(words::MESSAGE)
                .frameless()
                .submit_on_enter(true)
                .mentions(people)
                .emoji_shortcodes()
                .on_paste_files(move |pasted, cx| {
                    let _ = me.update(cx, |view, cx| view.paste(pasted, cx));
                })
        });
        editor.update(cx, |editor, _| editor.set_pane(Rc::clone(&pane)));
        let editor_focus = editor.read(cx).focus_handle().clone();
        let subscriptions = vec![
            cx.subscribe(&editor, |view, _, event, cx| match event {
                TextEditorEvent::Changed => view.changed(cx),
                TextEditorEvent::Submit => view.submit(cx),
            }),
            // What it knows of the channel changed: the field says so.
            cx.observe_self(Self::name_field),
            // Drafts not synced yet go as the app quits, and it waits for their answers.
            cx.on_app_quit(Self::at_quit),
            cx.subscribe(&session, |view, _, event: &SessionEvent, cx| match event {
                SessionEvent::Reply(id, result) => {
                    view.draft_answered(*id, result, cx);
                    view.members_answered(*id, result, cx);
                    view.schedule_answered(*id, result, cx);
                }
                SessionEvent::Welcome(_) => {
                    view.reconnected(cx);
                    view.look_again(cx);
                }
                _ => {}
            }),
        ];
        let drafts = observe_topic(&session, Topic::Drafts, cx, |view: &mut Self, _, cx| {
            view.drafts_changed(cx);
        });
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let stops = Stops {
            add: stop(cx),
            mention: stop(cx),
            emoji: stop(cx),
            attach: stop(cx),
            send: stop(cx),
        };
        let send_icon =
            cx.new(|_| IconMoment::new(Icon::Send, MomentPlayer::new()).icon_size(IconSize::Send));
        Self {
            session,
            wall,
            editor,
            send_icon,
            model: None,
            container,
            stops,
            slot: Slot::new(&editor_focus),
            smile: TriggerBounds::new(),
            menu: Slot::new(&editor_focus),
            plus: TriggerBounds::new(),
            dialog: Slot::new(&editor_focus),
            scheduling: None,
            scheduled: None,
            pane,
            looking,
            previews: kizuna_session::previews_folder(),
            height: Rc::new(Cell::new(px(0.))),
            book: Book::default(),
            refused: None,
            slow_said: None,
            ticking: None,
            also_to_channel: false,
            new_post: None,
            landmark: (words::COMPOSER, COMPOSER),
            preparing: crate::files::Preparing::default(),
            _drafts: drafts,
            _subscriptions: subscriptions,
        }
    }

    /// Names it `name` with region id `id` (a thread's, beside the main composer: "Reply in
    /// thread"), so two composers on screen are told apart.
    pub fn set_landmark(&mut self, name: &'static str, id: &'static str) {
        self.landmark = (name, id);
    }

    /// The editor's Tab stop: the F6 region's entry.
    #[must_use]
    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.editor.read(cx).focus_handle().clone()
    }

    /// Send's plane, the leaf view its moment plays in (tests).
    #[must_use]
    pub const fn send_icon(&self) -> &Entity<IconMoment> {
        &self.send_icon
    }

    /// The editor (tests).
    #[must_use]
    pub const fn editor(&self) -> &Entity<TextEditor> {
        &self.editor
    }

    /// How tall it drew last (zero before it first drew, or with no channel open): the host
    /// keeps it a cached region of this height.
    #[must_use]
    pub fn height(&self) -> Pixels {
        self.height.get()
    }

    /// The model as last built (tests), if a channel is open.
    #[must_use]
    pub fn model(&self) -> Option<&ComposerModel> {
        self.model.as_ref().map(Feed::model)
    }

    /// The channel it writes to.
    #[must_use]
    pub fn channel(&self) -> Option<ChannelId> {
        self.args().map(|a| a.channel)
    }

    /// What it is doing.
    #[must_use]
    pub fn mode(&self) -> Mode {
        self.args().map_or(Mode::Write, |a| a.mode)
    }

    /// In a thread (S9's panel): whether what it sends goes to the thread's channel too.
    pub fn set_also_to_channel(&mut self, on: bool) {
        self.also_to_channel = on;
    }

    /// In a forum (S16's new post): each send starts a post with what `post` reads then (its
    /// title and tags); if it says why not, nothing goes and the host is told
    /// ([`ComposerEvent::PostRefused`]) to say so by the title.
    pub fn set_new_post(&mut self, post: Option<PostOf>) {
        self.new_post = post;
    }

    pub(crate) fn args(&self) -> Option<ComposerArgs> {
        self.model.as_ref().map(|m| *m.memo().args())
    }

    /// Shows `channel` of `workspace` (`None`: no channel is open, and it draws nothing; a
    /// workspace of `None`: a direct message). The channel before keeps its text (and syncs it
    /// now); the new one's comes back.
    pub fn open(&mut self, open: Option<(Option<WorkspaceId>, ChannelId)>, cx: &mut Context<Self>) {
        let was = self.args();
        if was.map(|a| (a.workspace, a.channel)) == open {
            return;
        }
        if let Some(was) = was {
            self.leave(was.channel, cx);
        }
        self.refused = None;
        self.scheduled = None;
        self.slow_said = None;
        self.ticking = None;
        self.look_in(open);
        let Some((workspace, channel)) = open else {
            self.model = None;
            self.height.set(px(0.));
            cx.notify();
            return;
        };
        let now = self.session.read(cx).now(cx);
        let args = ComposerArgs {
            workspace,
            channel,
            mode: Mode::Write,
            edit_in: None,
            reply_author: None,
            now,
        };
        match self.model.as_mut() {
            Some(model) => model.set_args(args, feed, cx),
            None => self.model = Some(Feed::new_timed(&self.session, args, retime, feed, cx)),
        }
        self.name_field(cx);
        self.arrive(channel, cx);
        cx.notify();
    }

    /// The field's name and placeholder ("Message #design"), and its description: that slow
    /// mode is on and how long is left, or that what is sent waits for the connection (G98).
    pub(crate) fn name_field(&mut self, cx: &mut Context<Self>) {
        let Some(model) = self.model() else {
            return;
        };
        let name = SharedString::from(model.placeholder.clone());
        let status = model.status.as_ref();
        let status = status.map(|s| SharedString::from(s.spoken.clone()));
        let editor = self.editor.read(cx);
        let (named, described) = (
            *editor.label() == name,
            editor.hint_text() == status.as_ref(),
        );
        if named && described {
            return;
        }
        self.editor.update(cx, |editor, cx| {
            if !named {
                editor.set_placeholder(name.clone(), cx);
                editor.set_label(name, cx);
            }
            editor.set_hint(status, cx);
        });
    }

    /// Measures the pane it is in (the host puts this in the pane, which is `relative`): the
    /// field grows to a share of the pane's height (docs/04 §9.3), and is laid out again as
    /// that changes.
    #[must_use]
    pub fn measure_pane(&self) -> impl IntoElement + use<> {
        let pane = Rc::clone(&self.pane);
        let editor = self.editor.downgrade();
        canvas(
            move |bounds, window, _| {
                if pane.replace(bounds.size.height) != bounds.size.height {
                    window.on_next_frame(move |_, cx| {
                        let _ = editor.update(cx, |_, cx| cx.notify());
                    });
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// Its region's id: "composer", or a panel's beside it.
    #[must_use]
    pub const fn region_id(&self) -> &'static str {
        self.landmark.1
    }

    /// Makes previews and keeps pasted pictures in `folder`, not the app's own (tests).
    pub fn set_previews_folder(&mut self, folder: PathBuf) {
        self.previews = Some(folder);
    }

    /// It writes a reply to `to`, or a new message (the model's mode), rebuilt at once.
    pub(crate) fn set_reply(&mut self, to: Option<ReplyTo>, cx: &mut Context<Self>) {
        let mode = to.map_or(Mode::Write, |to| Mode::Reply(to.message));
        self.set_mode(mode, None, to.map(|to| to.author), cx);
    }

    /// It edits `message`, in channel `edit_in` if that isn't this one (a thread's root).
    pub(crate) fn set_edit(
        &mut self,
        message: MessageId,
        edit_in: Option<ChannelId>,
        cx: &mut Context<Self>,
    ) {
        self.set_mode(Mode::Edit(message), edit_in, None, cx);
    }

    fn set_mode(
        &mut self,
        mode: Mode,
        edit_in: Option<ChannelId>,
        reply_author: Option<PersonId>,
        cx: &mut Context<Self>,
    ) {
        let Some(was) = self.args() else {
            return;
        };
        let args = ComposerArgs {
            mode,
            edit_in,
            reply_author,
            ..was
        };
        if args == was {
            return;
        }
        if let Some(model) = self.model.as_mut() {
            model.set_args(args, feed, cx);
        }
        cx.notify();
    }

    /// Slow mode counts down: the model's time moves on every quarter second until it ends.
    pub(crate) fn tick(&mut self, cx: &mut Context<Self>) {
        let slow = self.model().map_or(0, ComposerModel::slow_seconds);
        if slow == 0 {
            self.ticking = None;
            self.slow_said = None;
            return;
        }
        if self.slow_said.is_none() {
            self.slow_said = self
                .model()
                .and_then(|m| m.status.as_ref())
                .map(|s| SharedString::from(s.spoken.clone()));
        }
        if self.ticking.is_some() {
            return;
        }
        self.ticking = Some(cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor().timer(COUNTDOWN_TICK).await;
                let going = view.update(cx, |view, cx| {
                    let now = view.session.read(cx).now(cx);
                    if let Some(mut args) = view.args() {
                        args.now = now;
                        if let Some(model) = view.model.as_mut() {
                            model.set_args(args, feed, cx);
                        }
                    }
                    view.model().map_or(0, ComposerModel::slow_seconds) > 0
                });
                if !matches!(going, Ok(true)) {
                    let _ = view.update(cx, |view, cx| {
                        view.ticking = None;
                        view.slow_said = None;
                        cx.notify();
                    });
                    return;
                }
            }
        }));
    }
}
