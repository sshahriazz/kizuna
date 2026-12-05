//! A real channel's messages and composer (slice 6.1), from the session's
//! message and people stores ([`kizuna_session::Session::messages`],
//! [`kizuna_session::Session::people`]); nothing here is made up.
//!
//! - **The list** (the kit's virtual list, "Messages in #general"): the
//!   messages that arrived since the app opened, in the channel's order.
//!   Each row shows the author (display name, else @username, else
//!   "Someone" until their name arrives), the local time and the text, and
//!   is read "Mei Chen, 10:42: Hello". A system message reads muted:
//!   "Ada joined #general.". Without messages, the channel's empty state
//!   (with **Invite people**) shows instead. Your own messages appear at
//!   once; others' rise in, and screen readers hear them politely: one
//!   ("Mei Chen: Hello"), or how many arrived together, never each of a
//!   burst. They are heard once their author's name is known.
//! - **The composer** (plain text in 6.1), for channels the person can
//!   post in; otherwise the read-only notice. "Message #general"; Enter
//!   sends and Shift-Enter starts a new line. While a message is on its
//!   way, sending again waits (Enter and Send do nothing; the text stays
//!   editable, so focus never jumps away). Sent: cleared. Refused: the
//!   text stays, with the reason under it (the server's words), until the
//!   next edit.
//! - Each channel keeps its own list and composer while the app runs, so
//!   text written in one channel stays there.

use std::collections::HashMap;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, SharedString, Styled, Subscription, Task, Window, div,
    prelude::FluentBuilder, px,
};
use kizuna_session::{BackendError, Channel, MessageKind, SessionEvent};
use kizuna_ui_kit::avatar::avatar;
use kizuna_ui_kit::button::icon_button;
use kizuna_ui_kit::form::field_frame;
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::text;
use kizuna_ui_kit::tokens::{layout, space};
use kizuna_ui_kit::virtual_list::{Row, VirtualList};
use kizuna_ui_kit::{ActiveTheme, TextEditor, TextEditorEvent, Theme, a11y};

use super::ShellView;

/// Avatar size and the gap after it (as the sample workspaces' messages).
const AVATAR: f32 = 36.0;
const AVATAR_GAP: f32 = space::S3;
/// The most of a message read out when it arrives (characters).
const SPOKEN_MAX: usize = 200;

/// One channel's list and composer.
pub(super) struct ChannelPane {
    list: Entity<VirtualList>,
    /// How many of the channel's messages the list has rows for.
    shown: usize,
    composer: Entity<TextEditor>,
    send_button: FocusHandle,
    /// The send on its way, if any.
    sending: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

/// What the shell keeps about real channels' messages (in memory).
#[derive(Default)]
pub(super) struct ServerMessages {
    /// By channel id.
    panes: HashMap<String, ChannelPane>,
    /// What screen readers last heard about arrivals, and its count.
    heard: Option<(SharedString, usize)>,
    /// Others' messages in the open channel, waiting for their authors'
    /// names before they are announced: (channel, message id).
    waiting: Vec<(String, String)>,
}

/// "10:42", local time.
pub(super) fn clock(ms: i64) -> String {
    use chrono::TimeZone as _;
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|t| t.format("%H:%M").to_string())
        .unwrap_or_default()
}

/// "Ada joined #general."
fn joined(name: &str, channel: &str) -> String {
    format!("{name} joined #{channel}.")
}

/// What a row is read as: "Mei Chen, 10:42: Hello"; "Ada joined
/// #general., 10:40".
fn row_label(name: &str, time: &str, kind: &MessageKind, channel: &str) -> String {
    match kind {
        MessageKind::Text(text) => format!("{name}, {time}: {text}"),
        MessageKind::Joined => format!("{}, {time}", joined(name, channel)),
    }
}

/// What a refused send says under the composer.
fn refusal(e: &BackendError) -> String {
    match e {
        BackendError::RateLimited { retry_after } => {
            let secs = kizuna_session::seconds(*retry_after);
            let unit = if secs == 1 { "second" } else { "seconds" };
            format!("Slow down. You can send again in {secs} {unit}.")
        }
        BackendError::Server(why) => why.clone(),
    }
}

/// At most [`SPOKEN_MAX`] characters of `text`, on one line.
fn spoken(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() > SPOKEN_MAX {
        let cut: String = line.chars().take(SPOKEN_MAX).collect();
        format!("{cut}…")
    } else {
        line
    }
}

/// How many messages the store has for `channel`.
fn stored(channel: &str, cx: &App) -> usize {
    kizuna_session::session(cx).map_or(0, |s| s.read(cx).messages().get(channel).len())
}

/// Row `position` of `channel`'s list, drawn from the stores.
fn message_row(channel: &str, channel_name: &str, position: usize, cx: &App) -> Row {
    let empty = || Row {
        label: SharedString::default(),
        element: div().into_any_element(),
        space_before: 0.0,
    };
    let Some(session) = kizuna_session::session(cx) else {
        return empty();
    };
    let session = session.read(cx);
    let Some(m) = session.messages().get(channel).get(position) else {
        return empty();
    };
    let theme = cx.theme();
    let c = theme.colors;
    let name = session.people().name(&m.author_id);
    let time = clock(m.created_at_ms);
    let label = row_label(&name, &time, &m.kind, channel_name);
    let seq = m.seq;
    let line = div()
        .debug_selector(move || format!("server-message-{seq}"))
        .flex()
        .gap(px(AVATAR_GAP))
        .px(px(space::S4))
        .py(px(space::S1));
    let element = match &m.kind {
        MessageKind::Text(body) => line
            .child(
                div().flex_none().child(
                    avatar(
                        ("server-avatar", position),
                        m.author_id.clone(),
                        name.clone(),
                        AVATAR,
                    )
                    .decorative(),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(space::S0_5))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(space::S2))
                            .child(
                                text::strong(name, theme)
                                    .debug_selector(move || format!("server-author-{seq}")),
                            )
                            .child(text::caption(time, theme)),
                    )
                    .child(div().min_w_0().child(body.clone())),
            ),
        MessageKind::Joined => line
            .child(
                div()
                    .flex_none()
                    .w(px(AVATAR))
                    .flex()
                    .justify_center()
                    .child(icon::icon(Icon::Info, c.text_muted)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_wrap()
                    .items_baseline()
                    .gap(px(space::S1))
                    .child(text::secondary(joined(&name, channel_name), theme))
                    .child(text::caption(time, theme)),
            ),
    };
    Row {
        label: label.into(),
        element: element.into_any_element(),
        space_before: space::S2,
    }
}

impl ShellView {
    /// `channel`'s pane, made the first time it shows.
    fn channel_pane(&mut self, channel: &Channel, cx: &mut Context<Self>) -> &mut ChannelPane {
        if !self.server_messages.panes.contains_key(&channel.id) {
            let pane = Self::new_channel_pane(channel, cx);
            self.server_messages.panes.insert(channel.id.clone(), pane);
        }
        self.server_messages
            .panes
            .get_mut(&channel.id)
            .expect("just made")
    }

    fn new_channel_pane(channel: &Channel, cx: &mut Context<Self>) -> ChannelPane {
        let total = stored(&channel.id, cx);
        let (id, name) = (channel.id.clone(), channel.name.clone());
        let list = cx.new(|cx| {
            VirtualList::new(
                format!("Messages in #{name}"),
                total,
                total,
                move |position, _, cx: &mut App| message_row(&id, &name, position, cx),
                cx,
            )
        });
        let named = format!("Message #{}", channel.name);
        let composer = cx.new(|cx| {
            TextEditor::multi_line(named.clone(), cx)
                .frameless()
                .min_lines(1.0)
                .max_height(0.4)
                .placeholder(named)
                .submit_on_enter(true)
        });
        let (workspace, id) = (channel.workspace_id.clone(), channel.id.clone());
        let typed = cx.subscribe(&composer, move |view, composer, e: &TextEditorEvent, cx| {
            match e {
                TextEditorEvent::Submit => view.send_server_message(&workspace, &id, cx),
                // A refusal stands until the text changes.
                TextEditorEvent::Changed => composer.update(cx, |t, cx| t.set_error(None, cx)),
            }
        });
        ChannelPane {
            list,
            shown: total,
            composer,
            send_button: cx.focus_handle().tab_stop(true),
            sending: None,
            _subscriptions: vec![typed],
        }
    }

    /// The composer's focus in `channel` (made if need be), to open the
    /// channel into it.
    pub(super) fn server_composer_focus(
        &mut self,
        channel: &Channel,
        cx: &mut Context<Self>,
    ) -> FocusHandle {
        let composer = self.channel_pane(channel, cx).composer.clone();
        composer.read(cx).focus_handle().clone()
    }

    /// Sends what `channel`'s composer holds (Enter, or Send); one at a
    /// time.
    fn send_server_message(&mut self, workspace: &str, channel: &str, cx: &mut Context<Self>) {
        let Some(session) = kizuna_session::session(cx) else {
            return;
        };
        let Some(pane) = self.server_messages.panes.get(channel) else {
            return;
        };
        if pane.sending.is_some() {
            return;
        }
        let composer = pane.composer.clone();
        let text = composer.read(cx).editor().plain_text();
        if text.trim().is_empty() {
            return;
        }
        let answer = session.update(cx, |s, cx| s.send_message(workspace, channel, &text, cx));
        let key = channel.to_owned();
        let task = cx.spawn(async move |view, cx| {
            let result = answer.await;
            let _ = view.update(cx, |view, cx| {
                if let Some(pane) = view.server_messages.panes.get_mut(&key) {
                    pane.sending = None;
                }
                composer.update(cx, |t, cx| match &result {
                    // Cleared, unless more was written meanwhile.
                    Ok(_) if t.editor().plain_text() == text => {
                        t.update_editor(cx, kizuna_rich_text::Editor::clear);
                    }
                    Ok(_) => {}
                    Err(e) => t.set_error(Some(refusal(e).into()), cx),
                });
                cx.notify();
            });
        });
        if let Some(pane) = self.server_messages.panes.get_mut(channel) {
            pane.sending = Some(task);
        }
        cx.notify();
    }

    /// The session's news about messages and people: the lists follow, and
    /// others' messages in the open channel are announced.
    pub(super) fn server_session_event(&mut self, event: &SessionEvent, cx: &mut Context<Self>) {
        match event {
            SessionEvent::Messages { channel, added } if added.is_empty() => {
                // Forgotten (signed out): made again when it next shows.
                if self.server_messages.panes.remove(channel).is_some() {
                    cx.notify();
                }
            }
            SessionEvent::Messages { channel, added } => {
                self.messages_arrived(channel, added, cx);
            }
            SessionEvent::People => {
                for pane in self.server_messages.panes.values() {
                    pane.list.update(cx, |_, cx| cx.notify());
                }
                self.announce_arrivals(cx);
            }
            _ => {}
        }
    }

    fn messages_arrived(&mut self, channel: &str, added: &[String], cx: &mut Context<Self>) {
        let Some(session) = kizuna_session::session(cx) else {
            return;
        };
        let (len, first, theirs) = {
            let s = session.read(cx);
            let all = s.messages().get(channel);
            let me = s.people().me().map(|p| p.id.clone());
            let positions: Vec<(usize, bool)> = added
                .iter()
                .filter_map(|id| {
                    let at = all.iter().position(|m| m.id == *id)?;
                    Some((at, me.as_deref() == Some(all[at].author_id.as_str())))
                })
                .collect();
            let first = positions.iter().map(|(at, _)| *at).min();
            let theirs: Vec<String> = positions
                .iter()
                .filter(|(_, mine)| !mine)
                .map(|(at, _)| all[*at].id.clone())
                .collect();
            (all.len(), first, theirs)
        };
        if let Some(pane) = self.server_messages.panes.get_mut(channel) {
            let new = len.saturating_sub(pane.shown);
            let shown = pane.shown;
            pane.shown = len;
            if new > 0 {
                pane.list.update(cx, |list, cx| match first {
                    // Older than what shows (a reply overtaken by a push):
                    // in its place, the rows after it laid out again.
                    Some(at) if at < shown => {
                        list.push(new, cx);
                        for position in at..len {
                            list.remeasure(position, cx);
                        }
                    }
                    // Your own: at once, and the list goes to them.
                    _ if theirs.is_empty() => {
                        list.push(new, cx);
                        list.jump_to_latest(cx);
                    }
                    _ => list.arrive(new, cx),
                });
            }
        }
        if !theirs.is_empty() && self.open_server_channel_id(cx).as_deref() == Some(channel) {
            self.server_messages
                .waiting
                .extend(theirs.into_iter().map(|id| (channel.to_owned(), id)));
            self.announce_arrivals(cx);
        }
        cx.notify();
    }

    /// Says what arrived, once every author's name is known (or won't be).
    fn announce_arrivals(&mut self, cx: &mut Context<Self>) {
        if self.server_messages.waiting.is_empty() {
            return;
        }
        let Some(session) = kizuna_session::session(cx) else {
            return;
        };
        let s = session.read(cx);
        let found: Vec<_> = self
            .server_messages
            .waiting
            .iter()
            .filter_map(|(channel, id)| s.messages().get(channel).iter().find(|m| m.id == *id))
            .collect();
        if found.iter().any(|m| s.people().pending(&m.author_id)) {
            return;
        }
        let channel_name = self.open_server_channel_name(cx).unwrap_or_default();
        let words = match found.as_slice() {
            [] => None,
            [m] => {
                let name = s.people().name(&m.author_id);
                Some(match &m.kind {
                    MessageKind::Text(body) => format!("{name}: {}", spoken(body)),
                    MessageKind::Joined => joined(&name, &channel_name),
                })
            }
            many => Some(format!("{} new messages in #{channel_name}", many.len())),
        };
        self.server_messages.waiting.clear();
        if let Some(words) = words {
            let count = self
                .server_messages
                .heard
                .as_ref()
                .map_or(1, |(_, n)| n + 1);
            self.server_messages.heard = Some((words.into(), count));
            cx.notify();
        }
    }

    /// What screen readers last heard about arrivals (tests).
    #[cfg(test)]
    pub(super) fn heard_arrivals(&self) -> Option<&str> {
        self.server_messages.heard.as_ref().map(|(w, _)| w.as_ref())
    }

    /// The open real channel's id and name, if one shows.
    fn open_server(&self, cx: &App) -> Option<(String, String)> {
        let workspace = self.server_workspace(cx)?;
        let list = kizuna_session::session(cx)?
            .read(cx)
            .channels()
            .get(&workspace.id)?
            .clone();
        let open = self.open_channel(&workspace, &list)?;
        Some((open.id.clone(), open.name.clone()))
    }

    fn open_server_channel_id(&self, cx: &App) -> Option<String> {
        self.open_server(cx).map(|(id, _)| id)
    }

    fn open_server_channel_name(&self, cx: &App) -> Option<String> {
        self.open_server(cx).map(|(_, name)| name)
    }

    /// `channel`'s messages, or `None` while it has none (the empty state
    /// shows). F6's Messages region lands on the list.
    pub(super) fn server_message_list(
        &mut self,
        channel: &Channel,
        cx: &mut Context<Self>,
    ) -> Option<(AnyElement, FocusHandle)> {
        let pane = self.channel_pane(channel, cx);
        if pane.shown == 0 {
            return None;
        }
        let list = pane.list.clone();
        let entry = list.focus_handle(cx);
        Some((
            div()
                .size_full()
                .max_w(px(layout::READING_MAX))
                .child(list)
                .into_any_element(),
            entry,
        ))
    }

    /// The composer for `channel` (the person may post there) and its
    /// focus (F6's Composer region).
    pub(super) fn server_composer(
        &mut self,
        workspace: &str,
        channel: &Channel,
        theme: &Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, FocusHandle) {
        let c = theme.colors;
        let pane = self.channel_pane(channel, cx);
        let (composer, send_button, sending) = (
            pane.composer.clone(),
            pane.send_button.clone(),
            pane.sending.is_some(),
        );
        let focus = composer.read(cx).focus_handle().clone();
        let writing = focus.contains_focused(window, cx);
        let (workspace, id) = (workspace.to_owned(), channel.id.clone());
        let send = icon_button(
            "server-send",
            Icon::SendHorizontal,
            "Send",
            &send_button,
            theme,
        )
        .compact()
        .fg(c.accent_text)
        .disabled(sending)
        .on_click(cx.listener(move |view, _, _, cx| {
            view.send_server_message(&workspace, &id, cx);
        }));
        let element = div()
            .flex_none()
            .w_full()
            .max_w(px(layout::READING_MAX))
            .px(px(space::S4))
            .pt(px(space::S1))
            .pb(px(space::S4))
            .child(
                field_frame("server-composer", writing, theme)
                    .debug_selector(|| "server-composer".into())
                    .child(div().pt(px(space::S1)).child(composer))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::S1))
                            .pl(px(space::S4))
                            .pr(px(space::S2))
                            .pb(px(space::S1_5))
                            .child(div().flex_1())
                            .when(sending, |d| {
                                d.child(
                                    text::caption("Sending…", theme)
                                        .debug_selector(|| "server-sending".into()),
                                )
                            })
                            .child(send),
                    ),
            )
            .into_any_element();
        (element, focus)
    }

    /// Screen readers hear arrivals here (polite; a new count each time,
    /// so the same words can be heard again).
    pub(super) fn server_arrivals_region(&self) -> Option<AnyElement> {
        let (words, count) = self.server_messages.heard.clone()?;
        Some(a11y::live_region(("server-arrivals", count), words, false).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_and_refusals_read_plainly() {
        let text = MessageKind::Text("Hello".into());
        assert_eq!(
            row_label("Mei Chen", "10:42", &text, "general"),
            "Mei Chen, 10:42: Hello"
        );
        assert_eq!(
            row_label("Ada", "10:40", &MessageKind::Joined, "general"),
            "Ada joined #general., 10:40"
        );
        assert_eq!(
            refusal(&BackendError::RateLimited {
                retry_after: std::time::Duration::from_millis(1500)
            }),
            "Slow down. You can send again in 2 seconds."
        );
        assert_eq!(
            refusal(&BackendError::Server(
                "You can't post in this channel.".into()
            )),
            "You can't post in this channel."
        );
        assert_eq!(spoken("two\nlines  here"), "two lines here");
        let long = spoken(&"a".repeat(SPOKEN_MAX + 10));
        assert_eq!(long.chars().count(), SPOKEN_MAX + 1);
        assert!(long.ends_with('…'));
        // A time is hours and minutes.
        let t = clock(1_700_000_000_000);
        assert_eq!(t.len(), 5);
        assert_eq!(t.as_bytes()[2], b':');
    }
}

#[cfg(test)]
mod shell_tests {
    use std::cell::RefCell;
    use std::collections::HashSet;
    use std::rc::Rc;
    use std::time::Instant;

    use gpui::{TestAppContext, VisualTestContext};
    use kizuna_session::{
        Backend, BackendError, ChatMessage, Command, CommandId, Event, Invite, MessageKind,
        MockBackend, Push, Session, Status, Workspace, WorkspaceKind, WorkspaceVisibility,
    };

    use super::super::views::tests::{focused, key, press};
    use super::super::workspaces::tests::{make_kind, on_a_server_with, settle};
    use super::super::{COMPOSER, MESSAGES, SIDEBAR};
    use super::*;

    /// The mock as the server, plus what a test pushes and sends it makes
    /// fail.
    struct Wired {
        inner: MockBackend,
        pushes: Rc<RefCell<Vec<Event>>>,
        fail_sends: Rc<RefCell<bool>>,
        failing: HashSet<CommandId>,
    }

    impl Backend for Wired {
        fn send(&mut self, command: Command, now: Instant) -> CommandId {
            if matches!(command, Command::SendMessage { .. }) && *self.fail_sends.borrow() {
                // It never reaches the server: a ping's round trip, then
                // the refusal.
                let id = self.inner.send(Command::Ping, now);
                self.failing.insert(id);
                return id;
            }
            self.inner.send(command, now)
        }

        fn poll(&mut self, now: Instant) -> Vec<Event> {
            let mut events: Vec<Event> = self
                .inner
                .poll(now)
                .into_iter()
                .map(|e| match e {
                    Event::Reply(id, _) if self.failing.remove(&id) => Event::Reply(
                        id,
                        Err(BackendError::Server(
                            "The server couldn't take it just now.".into(),
                        )),
                    ),
                    e => e,
                })
                .collect();
            events.append(&mut self.pushes.borrow_mut());
            events
        }

        fn next_wake(&self) -> Option<Instant> {
            self.inner.next_wake()
        }

        fn status(&self) -> Status {
            self.inner.status()
        }
    }

    type Levers = (Rc<RefCell<Vec<Event>>>, Rc<RefCell<bool>>);

    fn wired(
        cx: &mut TestAppContext,
        set_up: impl FnOnce(&mut MockBackend),
    ) -> (
        Entity<ShellView>,
        Entity<Session>,
        Levers,
        &mut VisualTestContext,
    ) {
        let levers: Levers = Default::default();
        let (pushes, fail) = levers.clone();
        let (view, session, cx) = on_a_server_with(
            move |mut inner| {
                set_up(&mut inner);
                Box::new(Wired {
                    inner,
                    pushes,
                    fail_sends: fail,
                    failing: HashSet::new(),
                })
            },
            cx,
        );
        (view, session, levers, cx)
    }

    fn shows(cx: &mut VisualTestContext, selector: &'static str) -> bool {
        cx.debug_bounds(selector).is_some()
    }

    /// The open channel's id and the composer's text and error.
    fn open_id(view: &Entity<ShellView>, cx: &mut VisualTestContext) -> String {
        view.read_with(cx, |v, cx| v.open_server_channel_id(cx).expect("open"))
    }

    fn composer(view: &Entity<ShellView>, cx: &mut VisualTestContext) -> (String, Option<String>) {
        let id = open_id(view, cx);
        view.read_with(cx, |v, cx| {
            let t = v.server_messages.panes[&id].composer.read(cx);
            (t.editor().plain_text(), t.error().map(ToString::to_string))
        })
    }

    fn rows(session: &Entity<Session>, channel: &str, cx: &mut VisualTestContext) -> Vec<String> {
        session.read_with(cx, |s, _| {
            s.messages()
                .get(channel)
                .iter()
                .map(|m| {
                    let name = s.people().name(&m.author_id);
                    row_label(&name, &clock(m.created_at_ms), &m.kind, "general")
                })
                .collect()
        })
    }

    /// Into the open channel's composer the way a person gets there: the
    /// channel row, Enter.
    fn into_composer(view: &Entity<ShellView>, cx: &mut VisualTestContext) -> String {
        view.update_in(cx, |v, window, cx| {
            v.regions.focus(SIDEBAR, window, cx);
        });
        cx.run_until_parked();
        press(view, cx, "enter")
    }

    #[gpui::test]
    fn typing_and_enter_sends_and_the_message_shows_with_your_name(cx: &mut TestAppContext) {
        let (view, session, _, cx) = wired(cx, |_| {});
        make_kind(&session, cx, "Book club", WorkspaceKind::Team);
        assert!(shows(cx, "server-channel-empty"), "nothing yet");
        assert!(shows(cx, "server-composer"));
        // Opening the channel subscribed to it.
        let general = open_id(&view, cx);
        assert_eq!(
            session.read_with(cx, |s, _| s.messages().subscribed().to_vec()),
            std::slice::from_ref(&general)
        );

        // Enter on the open channel puts you in its composer.
        assert_eq!(into_composer(&view, cx), "field:Message #general");
        cx.simulate_input("Hello");
        key(&view, cx, "shift-enter");
        cx.simulate_input("there");
        assert_eq!(
            composer(&view, cx).0,
            "Hello\nthere",
            "Shift-Enter: a new line"
        );
        key(&view, cx, "enter");
        assert!(shows(cx, "server-sending"), "one at a time");
        settle(cx);
        assert_eq!(
            rows(&session, &general, cx).len(),
            1,
            "once, though pushed too"
        );
        let label = &rows(&session, &general, cx)[0];
        assert!(
            label.starts_with("Ada, ") && label.ends_with(": Hello\nthere"),
            "{label}"
        );
        assert!(shows(cx, "server-message-1") && shows(cx, "server-author-1"));
        assert!(!shows(cx, "server-channel-empty"));
        assert_eq!(composer(&view, cx), (String::new(), None), "cleared");
        assert_eq!(
            focused(&view, cx),
            "field:Message #general",
            "still writing"
        );
        // Your own message isn't read back to you.
        assert_eq!(
            view.read_with(cx, |v, _| v.heard_arrivals().map(str::to_owned)),
            None
        );

        // Blank: nothing is sent.
        cx.simulate_input("   ");
        key(&view, cx, "enter");
        settle(cx);
        assert_eq!(rows(&session, &general, cx).len(), 1);

        // F6 regions: the composer, then on to the workspaces, the sidebar,
        // the messages (the list).
        let region = |view: &Entity<ShellView>, cx: &mut VisualTestContext| {
            cx.update(|window, cx| view.read(cx).current_region(window, cx))
        };
        assert_eq!(region(&view, cx), Some(COMPOSER));
        for want in ["Workspaces", SIDEBAR, MESSAGES] {
            key(&view, cx, "f6");
            assert_eq!(region(&view, cx), Some(want));
        }
        assert_eq!(focused(&view, cx), "list:Messages in #general");
    }

    #[gpui::test]
    fn someone_else_s_message_appears_with_their_name_and_is_heard(cx: &mut TestAppContext) {
        let (view, session, (pushes, _), cx) = wired(cx, |_| {});
        make_kind(&session, cx, "Book club", WorkspaceKind::Team);
        let general = open_id(&view, cx);
        let message = |id: &str, seq: u64, text: &str| {
            Event::Pushed(Push::MessagePosted(ChatMessage {
                channel_id: general.clone(),
                id: id.into(),
                seq,
                author_id: "mei".into(),
                kind: MessageKind::Text(text.into()),
                created_at_ms: 1_700_000_000_000,
            }))
        };
        pushes.borrow_mut().push(message("m1", 1, "Morning!"));
        session.update(cx, |s, cx| s.retry_now(cx));
        cx.run_until_parked();
        // Shown at once; heard once her name is known.
        assert!(shows(cx, "server-message-1"));
        assert_eq!(
            view.read_with(cx, |v, _| v.heard_arrivals().map(str::to_owned)),
            None
        );
        settle(cx);
        assert_eq!(
            rows(&session, &general, cx),
            [format!("Mei Chen, {}: Morning!", clock(1_700_000_000_000))]
        );
        assert_eq!(
            view.read_with(cx, |v, _| v.heard_arrivals().map(str::to_owned))
                .as_deref(),
            Some("Mei Chen: Morning!")
        );

        // A burst is heard as a count, not one by one.
        pushes.borrow_mut().extend([
            message("m2", 2, "a"),
            message("m3", 3, "b"),
            message("m4", 4, "c"),
        ]);
        session.update(cx, |s, cx| s.retry_now(cx));
        settle(cx);
        assert_eq!(
            view.read_with(cx, |v, _| v.heard_arrivals().map(str::to_owned))
                .as_deref(),
            Some("3 new messages in #general")
        );
        assert_eq!(rows(&session, &general, cx).len(), 4);
        let shown = view.read_with(cx, |v, cx| {
            v.server_messages.panes[&general].list.read(cx).total()
        });
        assert_eq!(shown, 4, "a row each");
    }

    #[gpui::test]
    fn a_failed_send_keeps_the_text_and_says_why(cx: &mut TestAppContext) {
        let (view, session, (_, fail), cx) = wired(cx, |_| {});
        make_kind(&session, cx, "Book club", WorkspaceKind::Team);
        let general = open_id(&view, cx);
        *fail.borrow_mut() = true;
        into_composer(&view, cx);
        cx.simulate_input("Are you there?");
        key(&view, cx, "enter");
        settle(cx);
        assert_eq!(
            composer(&view, cx),
            (
                "Are you there?".to_owned(),
                Some("The server couldn't take it just now.".to_owned())
            )
        );
        assert!(rows(&session, &general, cx).is_empty());
        // Edited: the reason goes; sent again, it goes through.
        *fail.borrow_mut() = false;
        cx.simulate_input("!");
        assert_eq!(composer(&view, cx).1, None);
        key(&view, cx, "enter");
        settle(cx);
        assert_eq!(composer(&view, cx), (String::new(), None));
        assert_eq!(rows(&session, &general, cx).len(), 1);
    }

    #[gpui::test]
    fn a_read_only_channel_has_no_composer(cx: &mut TestAppContext) {
        let (view, session, _, cx) = wired(cx, |mock| {
            let theirs = Workspace {
                id: "6a0c7a52-9a52-4c43-9c5b-2a58b8d4e7a1".into(),
                slug: "garden".into(),
                name: "Garden".into(),
                kind: WorkspaceKind::Community,
                owner_id: "someone".into(),
                default_channel: None,
                member_count: 4,
                created_at_ms: 1,
                joined_at_ms: 1,
                visibility: WorkspaceVisibility::Private,
            };
            mock.add_invite_to(
                theirs.clone(),
                Invite {
                    code: "8XK2PQ7M4D9R".into(),
                    workspace_id: theirs.id.clone(),
                    created_by: "someone".into(),
                    created_by_name: "Grace".into(),
                    uses: 0,
                    max_uses: None,
                    expires_at_ms: None,
                    created_at_ms: 1,
                    revoked: false,
                },
            );
        });
        session.update(cx, |s, cx| {
            s.accept_invite("8XK2PQ7M4D9R", cx);
        });
        settle(cx);
        assert!(shows(cx, "server-composer"), "#general: they may post");
        view.update_in(cx, |v, window, cx| {
            v.regions.focus(SIDEBAR, window, cx);
        });
        cx.run_until_parked();
        assert_eq!(key(&view, cx, "home down"), "channel:rules");
        // Opening it doesn't go to a composer: there is none.
        assert_eq!(press(&view, cx, "enter"), "channel:rules");
        assert!(!shows(cx, "server-composer"));
        assert!(shows(cx, "server-composer-read-only"));
        // Both are subscribed (it was opened).
        settle(cx);
        assert_eq!(
            session.read_with(cx, |s, _| s.messages().subscribed().len()),
            2
        );
    }
}
