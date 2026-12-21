//! Keeping the screen's model and its list in step with the engine: the topics the model reads
//! schedule one refresh after the session's update (so a `SessionEvent::Sent` reaches the model
//! first); each refresh hands the list the model's edits (`ListEdit`, what K7 takes), says how
//! many rows aren't loaded either side, keeps the pills and the "New messages" divider's place,
//! says what arrived (`announce`) and marks the channel read when the list shows its newest
//! message in the window in front. The minute turns the model's time each minute. A connection
//! update (its round trip) asks nothing of it. As rows are built, the links of the pictures
//! they show that aren't known yet are asked for (`MediaIntent::ShowFiles`): here, once per
//! build, never as a row is drawn (a playing GIF redraws every frame).

use std::time::Duration;

use gpui::{Context, SharedString, Task, Window};
use kizuna_client_view::Refresh;
use kizuna_client_view::Window as ListWindow;
use kizuna_client_view::channel::attachments::to_link;
use kizuna_client_view::channel::{ChannelRow, ListEdit, ListUpdate, RowKey};
use kizuna_session::{
    AttachmentId, Intent, MediaIntent, Observed, Page, ReadStateIntent, Status, Topic,
    observe_topic,
};
use kizuna_ui_kit::ActiveTheme as _;
use kizuna_ui_kit::list_item::Offer;
use kizuna_ui_kit::motion::choreography;
use kizuna_ui_kit::virtual_list::{VirtualListEvent, arrival_window};

use crate::clock::Clock;
use crate::screen::ChannelScreen;

impl ChannelScreen {
    /// Observes the topics the model reads (and a thread's root, for its replies): each
    /// schedules a refresh. The connection's only when who you are changed (its round trip
    /// changes every few seconds).
    pub(crate) fn observe(&self, cx: &mut Context<Self>) -> Vec<Observed> {
        let (session, args) = (&self.session, &self.args);
        let mut topics = vec![
            Topic::Messages(args.channel),
            Topic::People,
            Topic::ReadStates,
            Topic::Saved,
            // attachments (batch 1b): downloads, and the links pictures wait for.
            Topic::FileSaves,
            Topic::Downloads,
        ];
        if let Some(ws) = args.workspace {
            topics.extend([Topic::Channels(ws), Topic::Access(ws)]);
        }
        for topic in self.root_topics(session, cx) {
            if topic != Topic::Connection && !topics.contains(&topic) {
                topics.push(topic);
            }
        }
        let mut observed: Vec<Observed> = topics
            .into_iter()
            .map(|topic| {
                observe_topic(session, topic, cx, |screen: &mut Self, _, cx| {
                    screen.schedule(cx)
                })
            })
            .collect();
        observed.push(observe_topic(
            session,
            Topic::Connection,
            cx,
            |screen: &mut Self, _, cx| {
                let up = matches!(
                    screen.session.read(cx).engine().status(),
                    Status::Connected { .. }
                );
                // Back after dropping: who reacted may be asked again where it failed.
                screen.tips.borrow_mut().connection(up);
                let me = screen.session.read(cx).engine().me();
                if me != screen.me {
                    screen.me = me;
                    screen.schedule(cx);
                }
            },
        ));
        observed
    }

    /// Turns the model's minute as each minute starts.
    pub(crate) fn minutes(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |screen, cx| {
            loop {
                let wait = cx.update(|cx| Clock::current(cx).until_next_minute());
                cx.background_executor()
                    .timer(Duration::from_millis(wait))
                    .await;
                let turned = screen.update(cx, |screen, cx| {
                    screen.args.now = Clock::current(cx).minute();
                    screen.sync(cx);
                });
                if turned.is_err() {
                    return;
                }
            }
        })
    }

    /// The list starts from the model as first built.
    pub(crate) fn start(&mut self, cx: &mut Context<Self>) {
        let rows = self.view.borrow().model().keys.len();
        let update = ListUpdate {
            refresh: Refresh::Changed,
            edits: if rows == 0 {
                Vec::new()
            } else {
                vec![ListEdit::Reset]
            },
            built: 0,
        };
        self.apply(update, cx);
        self.want_saved(cx);
        // A thread's root nothing loaded has: asked for on its own.
        self.fetch_root(cx);
    }

    /// A topic moved: one refresh, after the session's update is done.
    pub(crate) fn schedule(&mut self, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        self.pending = true;
        let screen = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = screen.update(cx, |screen, cx| {
                screen.pending = false;
                screen.sync(cx);
            });
        });
    }

    /// Rebuilds the model (and a thread's root) if anything it reads moved, and hands the list
    /// what changed.
    pub(crate) fn sync(&mut self, cx: &mut Context<Self>) {
        let update = {
            let engine = self.session.read(cx).engine();
            self.view.borrow_mut().refresh(engine, &self.args)
        };
        if self.refresh_root(cx) {
            cx.notify();
            // The root leads the list's first row: that row draws again.
            self.list.update(cx, |_, cx| cx.notify());
        }
        self.apply(update, cx);
        self.check_hold(cx);
        self.want_saved(cx);
        // Names that came for who reacted; reactors of messages gone from the window.
        if !self.tips.borrow().is_empty() {
            self.forget_tips();
            self.retip(cx);
        }
    }

    /// Rows not loaded before and after the loaded ones, as the list should count them: one
    /// above while there is older history (so nearing the top asks for it; none while the
    /// older page failed: its row has Try again), one below while the newest isn't loaded.
    fn unloaded(&self, cx: &Context<Self>) -> (usize, usize) {
        let session = self.session.read(cx);
        let Some(window) = session.messages().window(self.channel) else {
            return (0, 0);
        };
        let older_failed = matches!(window.error(), Some((Page::Older, _)));
        let before = usize::from(window.more_before() && !older_failed);
        let after = usize::from(!window.at_latest());
        (before, after)
    }

    /// Hands the list the model's edits, in order.
    fn apply(&mut self, mut update: ListUpdate, cx: &mut Context<Self>) {
        let reset = update.edits.first() == Some(&ListEdit::Reset);
        if reset && self.move_to_newest() {
            // The list shows the newest: build the window there before it draws.
            let engine = self.session.read(cx).engine();
            let again = self.view.borrow_mut().refresh(engine, &self.args);
            if again.refresh.redraw() {
                update.refresh = again.refresh;
            }
        }
        let (before, after) = self.unloaded(cx);
        let rows = self.view.borrow().model().keys.len();
        let edits = std::mem::take(&mut update.edits);
        let at_bottom = self.list.read(cx).is_at_bottom();
        self.came_in(&edits, at_bottom, cx);
        let changed = update.refresh.redraw();
        self.list.update(cx, |list, cx| {
            let first = list.first_loaded();
            for edit in &edits {
                match *edit {
                    ListEdit::Reset => list.reset(before, rows, cx),
                    ListEdit::Splice { at, removed, added } => {
                        list.splice(at..at + removed, added, cx)
                    }
                    ListEdit::Push(count) => list.push(count, cx),
                    ListEdit::Changed(at) => list.remeasure(first + at, cx),
                    ListEdit::Remove(at) => list.remove(first + at, cx),
                }
            }
            if !edits.is_empty() || (list.first_loaded(), list.unloaded_after()) != (before, after)
            {
                list.set_unloaded(before, after, cx);
            } else if changed {
                cx.notify();
            }
        });
        self.frame.before.set(before);
        if changed {
            let files: Vec<AttachmentId>;
            {
                let view = self.view.borrow();
                let model = view.model();
                self.divider = model.position(RowKey::NewMessages);
                self.cache.borrow_mut().keep(model.rows.as_slice());
                self.views
                    .borrow_mut()
                    .keep(model.rows.as_slice().iter().map(ChannelRow::key));
                files = model
                    .rows
                    .as_slice()
                    .iter()
                    .filter_map(|row| match row {
                        ChannelRow::Message(m) => Some(to_link(&m.attachments)),
                        _ => None,
                    })
                    .flatten()
                    .collect();
            }
            self.show_files(files, cx);
            self.top_pill(cx);
            self.bottom_pill(cx);
            self.arrived(&edits, cx);
            cx.notify();
        }
        // After each sync (a failed page changes no row): a jump whose page came goes there.
        self.seek(cx);
        self.land(cx);
        self.mark_read(cx);
    }

    /// Asks for the links of `files` (pictures the rows show whose links aren't known), once
    /// this update is done; nothing for none (the engine skips those asked for already).
    fn show_files(&self, files: Vec<AttachmentId>, cx: &mut Context<Self>) {
        if files.is_empty() {
            return;
        }
        let session = self.session.clone();
        cx.defer(move |cx| {
            session.update(cx, |s, cx| {
                s.handle(Intent::Media(MediaIntent::ShowFiles { files }), cx);
            });
        });
    }

    /// The bottom pill: away from the newest, it counts what came since ("3 new messages"), as
    /// the model does; else the list's own offer.
    fn bottom_pill(&mut self, cx: &mut Context<Self>) {
        let offer = {
            let view = self.view.borrow();
            let present = &view.model().present;
            (!present.at_latest && present.unseen > 0).then_some(Offer::New(present.unseen))
        };
        self.bottom
            .update(cx, |pill, cx| pill.set_owner_offer(offer, cx));
    }

    /// The messages pushed at the bottom with the reader there fade in with the fresh tint
    /// (yours always; someone else's unless another came just before: §7.3 rows 25, 30), and
    /// their jumbo emoji play once. Scrolled up, nothing plays: they are simply there.
    fn came_in(&self, edits: &[ListEdit], at_bottom: bool, cx: &Context<Self>) {
        let view = self.view.borrow();
        let model = view.model();
        let mut came: Vec<(RowKey, bool)> = Vec::new();
        for edit in edits {
            let ListEdit::Push(count) = *edit else {
                continue;
            };
            let from = model.keys.len().saturating_sub(count);
            for at in from..model.keys.len() {
                if let Some(ChannelRow::Message(m)) = model.rows.get(at)
                    && at_bottom
                {
                    came.push((m.key, m.author.you));
                }
            }
        }
        if came.is_empty() {
            return;
        }
        let now = cx.background_executor().now();
        let motion = cx.theme().motion;
        let quiet = motion.rules.arrival_tint_quiet;
        let window = arrival_window(&choreography::arrival(&motion).presence);
        // Under reduce motion a row comes in with the reduced fade and no tint.
        let tint = !cx.reduce_motion();
        self.views
            .borrow_mut()
            .arrived(came, now, quiet, tint, window);
    }

    /// Says the messages that came: those pushed at the bottom (someone else's, heard as their
    /// row is), and those counted while the newest isn't loaded.
    fn arrived(&mut self, edits: &[ListEdit], cx: &mut Context<Self>) {
        let mut labels: Vec<SharedString> = Vec::new();
        let unseen = {
            let view = self.view.borrow();
            let model = view.model();
            for edit in edits {
                let ListEdit::Push(count) = *edit else {
                    continue;
                };
                let from = model.keys.len().saturating_sub(count);
                for (at, key) in model.keys.iter().enumerate().skip(from) {
                    match model.rows.get(at) {
                        Some(ChannelRow::Message(row)) if !row.author.you => {
                            labels.push(SharedString::from(row.a11y_label.clone()));
                        }
                        None if matches!(key, RowKey::Message(_)) => {
                            labels.push(Offer::New(1).name());
                        }
                        _ => {}
                    }
                }
            }
            model.present.unseen
        };
        let counted = unseen.saturating_sub(self.announcer.unseen);
        self.announcer.unseen = unseen;
        labels.extend((0..counted).map(|_| Offer::New(1).name()));
        if !labels.is_empty() {
            self.announce(labels, cx);
        }
    }

    /// Puts the model's window over the newest rows; true if it moved.
    fn move_to_newest(&mut self) -> bool {
        let rows = self.view.borrow().model().keys.len();
        let start = rows.saturating_sub(ListWindow::MAX_ROWS);
        let window = ListWindow::new(start, ListWindow::MAX_ROWS);
        if self.args.window == window {
            return false;
        }
        self.args.window = window;
        true
    }

    /// What the list asks for as the reader scrolls, and the rows it took out.
    pub(crate) fn on_list(&mut self, event: VirtualListEvent, cx: &mut Context<Self>) {
        let channel = self.channel;
        match event {
            VirtualListEvent::NeedOlder => self.intent(Intent::LoadOlder { channel }, cx),
            VirtualListEvent::NeedNewer => self.intent(Intent::LoadNewer { channel }, cx),
            VirtualListEvent::NeedLatest => self.intent(Intent::JumpToPresent { channel }, cx),
            VirtualListEvent::JumpChanged => self.mark_read(cx),
            // The reader went elsewhere: the way to the first unread, or to a message, stops.
            VirtualListEvent::ReaderMoved => self.stop_jumping(cx),
            VirtualListEvent::Removed(position) => {
                let gone = position
                    .checked_sub(self.frame.before.get())
                    .is_some_and(|at| self.view.borrow_mut().removed(at));
                if gone {
                    self.sync(cx);
                }
            }
        }
    }

    /// Watches the window come to the front and go: what shows is read only while it is in
    /// front, and what came meanwhile is read as it comes back.
    pub(crate) fn watch_activation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.active = window.is_window_active();
        self.activation = Some(cx.observe_window_activation(window, |screen, window, cx| {
            screen.active = window.is_window_active();
            screen.mark_read(cx);
        }));
        if self.active {
            cx.defer_in(window, |screen, _, cx| screen.mark_read(cx));
        }
    }

    /// At the newest message, with the list there and the window in front: the channel is read
    /// up to it.
    pub(crate) fn mark_read(&mut self, cx: &mut Context<Self>) {
        if !self.active || !self.list.read(cx).is_at_bottom() {
            return;
        }
        let seq = self
            .session
            .read(cx)
            .messages()
            .window(self.channel)
            .filter(|w| w.is_loaded() && w.at_latest())
            .map(|w| w.last_seq());
        if let Some(seq) = seq
            && seq > self.marked
        {
            self.marked = seq;
            let channel = self.channel;
            self.intent(
                Intent::ReadState(ReadStateIntent::MarkRead { channel, seq }),
                cx,
            );
        }
    }
}
