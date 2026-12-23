//! Opening where something happened: a notification (the OS's, the one in the window, an Inbox
//! row; G50, G86) and a search result (S15, S21). What it is about is a conversation's id and a
//! message's; which place that is may take the server's answer, so an opening can be under way
//! ([`Pending`]): [`Opening`] says what to ask for, when to go, and when to stop and why.
//!
//! - **There:** the channel (or DM) opens with the message in context, centred and marked. A
//!   thread's opens its thread in the right panel, the reply shown there the same way, and the
//!   channel's list shows the thread's root. Reply also puts the keys in that composer.
//! - **It can't be opened** (gone, left, offline, the server's refusal, no answer in time): a
//!   toast says why, and the Inbox shows, where the notification still is; one pressed in the
//!   Inbox stays there. It never lands in another channel.
//! - **The person moved on:** opening something else, or going anywhere, calls it off.
//! - **From what an earlier run kept** it opens at once; when the server then says the channel
//!   isn't theirs any more, that is said too, in place of the workspace's default channel.

use std::time::Duration;

use gpui::{App, Context, Entity, Task, Window};
use kizuna_client_engine::ConversationIntent;
use kizuna_client_view::inbox::opening::{Need, Opening, Step, TOO_LONG_MS};
use kizuna_client_view::inbox::{Destination, words};
use kizuna_feature_inbox::Target;
use kizuna_feature_messaging::{ChannelEvent, ChannelScreen};
use kizuna_feature_search::Jump;
use kizuna_feature_threads::ThreadPanel;
use kizuna_session::{ChannelId, Intent, MessageId, Observed, Topic, observe_topic};
use kizuna_ui_kit::overlay::ToastTone;

use super::Shell;
use super::gated::Gated;
use super::message_asks::{MessageAsk, ask_composer};
use super::nav::Place;
use super::right_panel::thread_of;

/// The most steps taken at once (each need is asked for once: it never comes to this).
const STEPS: usize = 8;

/// Who asked for an opening, and what for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Asked {
    /// An alert's, `reply`: with the composer ready.
    Alert { reply: bool },
    /// A row of the Inbox.
    Inbox,
    /// A search result.
    Search,
}

/// An opening under way.
pub(super) struct Pending {
    opening: Opening,
    asked: Asked,
    /// Where the window was as it was last looked at: somewhere else now, the person moved on.
    at: Option<Place>,
    /// The channel it opened already, before the server had said it is still theirs.
    went: Option<ChannelId>,
    _observed: Vec<Observed>,
    _late: Task<()>,
}

impl Shell {
    /// Opens where notification `to` happened.
    pub(super) fn open_notice(
        &mut self,
        to: Destination,
        asked: Asked,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let opening = Opening::new(to);
        let mut observed = Vec::new();
        for topic in opening.topics() {
            observed.push(self.watch_opening(topic, window, cx));
        }
        self.notices.opening = Some(Pending {
            opening,
            asked,
            at: self.nav.read(cx).place(),
            went: None,
            _observed: observed,
            _late: cx.spawn_in(window, async move |shell, cx| {
                let wait = Duration::from_millis(TOO_LONG_MS);
                cx.background_executor().timer(wait).await;
                let _ = shell.update_in(cx, Self::opening_late);
            }),
        });
        self.step_opening(window, cx);
    }

    /// Steps the opening again when `topic` moves.
    fn watch_opening(&self, topic: Topic, window: &Window, cx: &mut Context<Self>) -> Observed {
        let handle = window.window_handle();
        observe_topic(&self.session, topic, cx, move |_, _, cx| {
            let shell = cx.weak_entity();
            // Outside the shell's update, so the window can be had too (and after the
            // navigation has settled on what changed).
            App::defer(cx, move |cx| {
                let _ = handle.update(cx, |_, window, cx| {
                    shell.update(cx, |shell, cx| shell.step_opening(window, cx))
                });
            });
        })
    }

    /// Takes the opening under way as far as it goes now.
    fn step_opening(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut pending) = self.notices.opening.take() else {
            return;
        };
        let (here, gave_way) = {
            let nav = self.nav.read(cx);
            (nav.place(), nav.gave_way())
        };
        if pending.went.is_some() && pending.went == gave_way {
            // The channel opened from what an earlier run kept isn't theirs: the default
            // channel took its place.
            self.stop_opening(&pending, words::OPEN_GONE, window, cx);
            return;
        }
        if pending.at.is_some() && pending.at != here {
            return;
        }
        pending.at = here;
        for _ in 0..STEPS {
            let step = pending.opening.step(self.session.read(cx).engine());
            match step {
                Step::Ask(need) => self.ask_for(need, cx),
                Step::Wait => break,
                Step::Go { target, settled } => {
                    if pending.went.is_none() {
                        let message = pending.opening.to().message;
                        self.go_to(target, message, window, cx);
                        if pending.asked == (Asked::Alert { reply: true }) {
                            self.compose_in(target, window, cx);
                        }
                        pending.at = self.nav.read(cx).place();
                        pending.went = Some(channel_of(target));
                    }
                    if settled {
                        return;
                    }
                    break;
                }
                Step::Stop(why) => {
                    // Opened already: only that it isn't theirs is news.
                    let news = [words::OPEN_GONE, words::OPEN_NOT_IN_WORKSPACE];
                    if pending.went.is_none() || news.contains(&why.as_str()) {
                        self.stop_opening(&pending, &why, window, cx);
                    }
                    return;
                }
            }
        }
        self.notices.opening = Some(pending);
    }

    /// Asks the server for `need`.
    fn ask_for(&self, need: Need, cx: &mut Context<Self>) {
        let intent = match need {
            Need::Channels(workspace) => Intent::FetchChannels { workspace },
            Need::Dms => Intent::Conversation(ConversationIntent::FetchDms),
            Need::MoreDms => Intent::Conversation(ConversationIntent::FetchMoreDms),
            Need::Thread(thread) => {
                Intent::Conversation(ConversationIntent::LookUpThread { thread })
            }
        };
        self.session.update(cx, |s, cx| {
            s.handle(intent, cx);
        });
    }

    /// The server took too long: said, unless it opened from what was kept.
    fn opening_late(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pending) = self.notices.opening.take() else {
            return;
        };
        let here = self.nav.read(cx).place();
        if pending.went.is_none() && (pending.at.is_none() || pending.at == here) {
            self.stop_opening(&pending, words::OPEN_SLOW, window, cx);
        }
    }

    /// `pending` ends nowhere: why, in a toast, over the Inbox (a search result: where it is).
    fn stop_opening(
        &mut self,
        pending: &Pending,
        why: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if pending.asked != Asked::Search {
            self.uncover(window, cx);
            self.nav.update(cx, |nav, cx| nav.open(Place::Inbox, cx));
        }
        self.say(why.to_owned(), ToastTone::Warning, cx);
    }

    /// Opens `target` with `message` in context: a channel's in its list, a thread's in the
    /// right panel, with the thread's root in the list.
    fn go_to(
        &mut self,
        target: Target,
        message: Option<MessageId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.uncover(window, cx);
        self.nav.update(cx, |nav, cx| nav.open_target(target, cx));
        let thread = thread_of(target, &self.session, cx);
        let listed = thread.map_or(message, |thread| thread.root);
        if let Some(listed) = listed {
            self.show_in_list(channel_of(target), listed, cx);
        }
        if let Some(thread) = thread {
            self.open_thread(thread, window, cx);
            if let Some(message) = message {
                self.jump_in_thread(thread.thread, message, cx);
            }
        }
    }

    /// Shows `message` of `channel` in the main pane's list once that is up.
    pub(super) fn show_in_list(
        &self,
        channel: ChannelId,
        message: MessageId,
        cx: &mut Context<Self>,
    ) {
        let main = self.column.read(cx).main().clone();
        main.update(cx, |pane, cx| pane.jump(channel, message, cx));
    }

    /// The keys go to the composer of `target`, once it is up: the channel's, or the thread's.
    fn compose_in(&self, target: Target, window: &Window, cx: &mut Context<Self>) {
        let in_thread = matches!(target, Target::Thread { .. });
        cx.defer_in(window, move |shell, window, cx| {
            if !in_thread {
                let asked = (&shell.composer, &shell.rules.view);
                ask_composer(MessageAsk::Compose, asked, None, window, cx);
                return;
            }
            let gated = shell
                .thread_panel()
                .and_then(|panel| panel.read(cx).composer().clone().downcast::<Gated>().ok());
            if let Some(gated) = gated {
                Gated::focus_in(&gated, window, cx);
            }
        });
    }

    /// Opens a search result's place and shows its message there. A result says its channel, so
    /// what is listed here opens at once; a thread's root, when it isn't known here, is looked
    /// up and shown in the channel's list as it comes (S21).
    pub(super) fn open_result(&mut self, jump: Jump, window: &mut Window, cx: &mut Context<Self>) {
        self.notices.opening = None;
        self.notices.root = None;
        let target = match (jump.thread, jump.workspace) {
            (Some(thread), workspace) => Target::Thread {
                workspace,
                parent: jump.channel,
                thread,
            },
            (None, Some(workspace)) => Target::Channel {
                workspace,
                channel: jump.channel,
            },
            // The host resolves a channel's workspace first (the loaded lists, else the
            // server's details): no workspace is a DM's, listed or not.
            (None, None) => Target::Dm {
                channel: jump.channel,
            },
        };
        if let Some(workspace) = jump.workspace {
            let (listed, loaded) = {
                let channels = self.session.read(cx).channels();
                let list = channels.get(workspace);
                let listed = list.is_some_and(|l| l.channel(jump.channel).is_some());
                (listed, list.is_some() && !channels.fetching(workspace))
            };
            if !listed && loaded {
                // A channel they can read but aren't in: not the default channel instead.
                self.say(words::OPEN_NOT_JOINED, ToastTone::Warning, cx);
                return;
            }
            if !listed {
                // The workspace's channels are still to come.
                let to = Destination {
                    workspace: jump.workspace,
                    conversation: jump.thread.unwrap_or(jump.channel),
                    message: Some(jump.message),
                };
                self.open_notice(to, Asked::Search, window, cx);
                return;
            }
        }
        self.go_to(target, Some(jump.message), window, cx);
        let rootless = thread_of(target, &self.session, cx).filter(|t| t.root.is_none());
        if let Some(thread) = rootless {
            self.ask_for(Need::Thread(thread.thread), cx);
            let watching = observe_topic(&self.session, Topic::Threads, cx, |shell, _, cx| {
                shell.root_came(cx);
            });
            self.notices.root = Some(Root {
                target,
                at: self.nav.read(cx).place(),
                _watching: watching,
            });
            self.root_came(cx);
        }
    }

    /// The root of a search result's thread, looked up, is known: the channel's list shows it,
    /// if the person is still there. A lookup that fails says nothing: the reply itself is open.
    fn root_came(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.notices.root.take() else {
            return;
        };
        if self.nav.read(cx).place() != root.at {
            return;
        }
        match thread_of(root.target, &self.session, cx).and_then(|t| t.root) {
            Some(message) => self.show_in_list(channel_of(root.target), message, cx),
            None => self.notices.root = Some(root),
        }
    }

    /// Shows reply `message` of `thread` in the right panel, if it shows that thread.
    fn jump_in_thread(&self, thread: ChannelId, message: MessageId, cx: &mut Context<Self>) {
        let replies = self
            .thread_panel()
            .filter(|panel| panel.read(cx).thread().thread == thread)
            .and_then(|panel| {
                let replies = panel.read(cx).replies().clone();
                replies.downcast::<ChannelScreen>().ok()
            });
        if let Some(replies) = replies {
            replies.update(cx, |screen, cx| screen.jump_to(message, cx));
        }
    }

    /// A jump in `panel`'s replies that fails is said here too.
    pub(super) fn watch_replies(panel: &Entity<ThreadPanel>, cx: &mut Context<Self>) {
        let replies = panel.read(cx).replies().clone();
        if let Ok(replies) = replies.downcast::<ChannelScreen>() {
            // (Gone with the replies.)
            cx.subscribe(&replies, |shell, replies, event: &ChannelEvent, cx| {
                if *event == ChannelEvent::JumpFailed {
                    let thread = replies.read(cx).channel();
                    shell.jump_failed(thread, cx);
                }
            })
            .detach();
        }
    }

    /// A list went to a message that can't be shown (deleted, or the page wouldn't come): why.
    pub(super) fn jump_failed(&self, channel: ChannelId, cx: &mut Context<Self>) {
        let why = {
            let messages = self.session.read(cx).messages();
            let error = messages.window(channel).and_then(|w| w.error());
            error.map(|(_, why)| why.to_owned()).unwrap_or_default()
        };
        let said = kizuna_client_view::channel::words::jump_failed(&why);
        self.say(said, ToastTone::Warning, cx);
    }
}

/// A search result's thread whose root is being looked up.
pub(super) struct Root {
    target: Target,
    at: Option<Place>,
    _watching: Observed,
}

/// The channel (or DM) `target` shows in the main pane.
const fn channel_of(target: Target) -> ChannelId {
    match target {
        Target::Channel { channel, .. } | Target::Dm { channel } => channel,
        Target::Thread { parent, .. } => parent,
    }
}
