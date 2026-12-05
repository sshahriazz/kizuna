//! The message pane (slice 1.10, §6.3 "Message pane"): a conversation's
//! header, its messages, who is typing and the composer.
//!
//! - **Header:** the channel's name and topic, members, pinned messages, a
//!   call button (calls come later) and channel details.
//! - **Messages** ([`VirtualList`]): day dividers, the "New messages"
//!   divider, runs by one author, replies, threads, reactions, attachments,
//!   link cards, code, mentions of you, edits, deletions and system
//!   messages. Hovering a message shows its action bar; the keyboard's
//!   message answers Enter (actions), R (reply), T (thread), E (edit),
//!   + (react), P (pin) and Delete; Esc goes to the composer.
//! - **Composer:** rich text with mentions, emoji, attachments that upload
//!   with progress, replying and editing (Esc cancels), slow mode's
//!   countdown, channels you can't post in, and queueing while offline.
//!
//! The shell lays the pieces out ([`MessagePane::header`],
//! [`MessagePane::messages`], [`MessagePane::composer`] and
//! [`MessagePane::overlays`]) inside its own panes, so F6 lands on the list
//! and the composer. The content is mock data ([`model`]).

pub mod model;
mod panels;
mod row;
pub mod threads;

use std::collections::HashMap;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Pixels, Point, Role, SharedString,
    StatefulInteractiveElement, StyleRefinement, Styled, Subscription, Task, WeakEntity, Window,
    actions, div, point, prelude::*, px,
};
use kizuna_client_core::mock;
use kizuna_client_core::rules::countdown;
use kizuna_rich_text::{Fragment, Line, Marks, Mention};
use kizuna_session::{BackendError, Command, CommandId, SessionEvent};
use kizuna_ui_kit::badge::Tone;
use kizuna_ui_kit::button::{ButtonStyle, button, icon_button};
use kizuna_ui_kit::card;
use kizuna_ui_kit::focus;
use kizuna_ui_kit::form::field_frame;
use kizuna_ui_kit::icon::{self, Icon};
use kizuna_ui_kit::menu::{ContextMenu, MenuEvent, MenuItem};
use kizuna_ui_kit::motion;
use kizuna_ui_kit::overlay::{Dialog, DialogAction, DialogEvent, Shape};
use kizuna_ui_kit::overlay::{Kind, Slot, TriggerBounds, tooltip};
use kizuna_ui_kit::screen::{self, Place, ScreenInfo, ScreenState};
use kizuna_ui_kit::status::{live_line, progress};
use kizuna_ui_kit::text;
use kizuna_ui_kit::text_editor::{MentionOption, MentionSource};
use kizuna_ui_kit::tokens::space;
use kizuna_ui_kit::virtual_list::{Row, VirtualList, VirtualListEvent};
use kizuna_ui_kit::{
    ActiveTheme, Dismiss, OpenContextMenu, Shortcut, TextEditor, TextEditorEvent,
    shortcuts as registry,
};

pub use model::Delivery;
use model::{Attachment, Block, Body, Inline};
pub use model::{Conversation, Id, Log, Message, Parent, Posting};
pub use panels::{PanelKind, SidePanel, SidePanelEvent};
pub use threads::{ThreadsEvent, ThreadsInbox};

/// The message pane's parts of the inventory (§6.3 "Message pane"), and
/// the thread views of "Threads & DMs".
pub const SCREENS: [ScreenInfo; 8] = [
    ScreenInfo {
        id: "messaging.thread-panel",
        name: "Thread panel",
        area: "Threads & DMs",
        place: Place::Panel,
        covers: &["Thread panel", "Right panel › thread"],
        path: "T on a message, or its \"N replies\"; F6 to Details",
    },
    ScreenInfo {
        id: "messaging.threads",
        name: "Threads inbox",
        area: "Threads & DMs",
        place: Place::Main,
        covers: &["Threads inbox"],
        path: "Sidebar → Threads (⌘⇧A)",
    },
    ScreenInfo {
        id: "messaging.header",
        name: "Channel header",
        area: "Message pane",
        place: Place::Main,
        covers: &[
            "Channel header",
            "Channel header › name",
            "Channel header › topic",
            "Channel header › members count",
            "Channel header › pins",
            "Channel header › call (later)",
            "Channel header › details",
        ],
        path: "F6 to Messages, then Shift-Tab",
    },
    ScreenInfo {
        id: "messaging.list",
        name: "Message list",
        area: "Message pane",
        place: Place::Main,
        covers: &[
            "Message list",
            "Message list › day dividers",
            "Message list › \"New messages\" divider",
            "Message list › author grouping",
            "Message list › hover toolbar: react/reply/thread/more",
            "Message list › edited marker",
            "Message list › deleted tombstone",
            "Message list › system messages",
            "Message list › reply quote",
            "Message list › thread summary \"12 replies · last 3m ago\"",
            "Message list › reactions bar",
            "Message list › attachments grid",
            "Message list › link unfurl cards",
            "Message list › code blocks",
            "Message list › mentions highlight",
            "Message list › jump-to-present button",
        ],
        path: "F6 to Messages (#design shows every kind of message)",
    },
    ScreenInfo {
        id: "messaging.typing",
        name: "Typing indicator",
        area: "Message pane",
        place: Place::Main,
        covers: &["Typing indicator"],
        path: "Above the composer (#design, #general, the launch group)",
    },
    ScreenInfo {
        id: "messaging.pins",
        name: "Pinned messages",
        area: "Shell",
        place: Place::Panel,
        covers: &["Right panel › pins"],
        path: "The pins button in a channel's header",
    },
    ScreenInfo {
        id: "messaging.files",
        name: "Files",
        area: "Shell",
        place: Place::Panel,
        covers: &["Right panel › files"],
        path: "⌘. (Channel details) → Files",
    },
    ScreenInfo {
        id: "messaging.composer",
        name: "Composer",
        area: "Message pane",
        place: Place::Main,
        covers: &[
            "Composer",
            "Composer › rich text",
            "Composer › mentions",
            "Composer › emoji",
            "Composer › attachments with progress",
            "Composer › edit mode",
            "Composer › reply mode",
            "Composer › slow-mode countdown",
            "Composer › disabled-by-permission state",
            "Composer › offline queued state",
        ],
        path: "F6 to Composer (#general: slow mode; #deploys: can't post)",
    },
];

actions!(
    messaging,
    [
        /// Open the actions of the message (Enter in the list).
        MessageActions,
        /// Reply to the message.
        ReplyToMessage,
        /// Open the message's thread.
        ReplyInThread,
        /// Edit your message.
        EditMessage,
        /// React to the message.
        ReactToMessage,
        /// Pin or unpin the message.
        PinMessage,
        /// Delete your message (asks first).
        DeleteMessage
    ]
);

/// Key context of the message list.
const LIST: &str = "MessageList";

/// The pane's shortcuts (§11.2 Message list).
#[must_use]
pub fn shortcuts() -> Vec<Shortcut> {
    const GROUP: &str = "Messages";
    vec![
        Shortcut::new::<MessageActions>(
            "messaging.actions",
            "Open a message's actions",
            GROUP,
            "enter",
            Some(LIST),
        ),
        Shortcut::new::<ReplyToMessage>("messaging.reply", "Reply", GROUP, "r", Some(LIST)),
        Shortcut::new::<ReplyInThread>(
            "messaging.thread",
            "Reply in thread",
            GROUP,
            "t",
            Some(LIST),
        ),
        Shortcut::new::<EditMessage>(
            "messaging.edit",
            "Edit your message",
            GROUP,
            "e",
            Some(LIST),
        ),
        Shortcut::new::<ReactToMessage>("messaging.react", "React", GROUP, "+", Some(LIST)),
        Shortcut::new::<ReactToMessage>(
            "messaging.react-shifted",
            "React",
            GROUP,
            "shift-=",
            Some(LIST),
        ),
        Shortcut::new::<PinMessage>("messaging.pin", "Pin or unpin", GROUP, "p", Some(LIST)),
        Shortcut::new::<DeleteMessage>(
            "messaging.delete",
            "Delete your message",
            GROUP,
            "delete",
            Some(LIST),
        ),
        Shortcut::new::<DeleteMessage>(
            "messaging.delete-back",
            "Delete your message",
            GROUP,
            "backspace",
            Some(LIST),
        ),
    ]
}

/// Rows loaded at first, and per page of older history.
pub const PAGE: usize = 120;
/// A mock upload's progress per tick.
const UPLOAD_STEP: f32 = 0.125;
const UPLOAD_TICK: Duration = Duration::from_millis(150);
/// How long a message you sent takes to go solid once the server has it
/// (§7.3: `duration-base`).
const ACK_FADE: Duration = motion::BASE;

/// Quick reactions, in menus (the full emoji picker comes with the
/// overlays).
pub const EMOJI: [(&str, &str); 8] = [
    ("👍", "Thumbs up"),
    ("❤️", "Heart"),
    ("😂", "Laughing"),
    ("🎉", "Party"),
    ("👀", "Eyes"),
    ("✅", "Done"),
    ("🙏", "Thanks"),
    ("🔥", "Fire"),
];

/// What the pane asks of the shell.
#[derive(Debug, Clone, PartialEq)]
pub enum MessagePaneEvent {
    /// Show or hide channel details (the right panel).
    ToggleDetails,
    /// Show the sidebar (compact windows).
    ShowChannels,
    ShowMembers,
    ShowPins,
    /// Open the thread under a message (it, as it is now, and where it is).
    OpenThread(model::Parent, Box<model::Message>),
    /// A thread's pane sent a reply under message `Id` of `Parent`.
    Replied(model::Parent, Id),
    /// Close this pane (a thread's).
    Close,
    /// Show someone's profile card next to `Bounds` (window coordinates):
    /// a message's author.
    ShowProfile(&'static str, gpui::Bounds<Pixels>),
    /// Show the full emoji picker next to `Bounds`, for `EmojiFor`; the
    /// pick comes back through [`MessagePane::insert_emoji`] or
    /// [`MessagePane::react`].
    PickEmoji(EmojiFor, gpui::Bounds<Pixels>),
}

/// What an emoji from the full picker is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmojiFor {
    /// The composer, at the caret.
    Composer,
    /// A reaction to message `Id`.
    Reaction(Id),
}

/// The quick reactions menu's last item: the full picker.
const MORE_EMOJI: &str = "more-emoji";

/// `emoji` as a `&'static str`, as reactions keep them: each distinct
/// emoji (skin tones included) is kept once.
fn intern(emoji: &str) -> &'static str {
    use std::collections::BTreeSet;
    use std::sync::{Mutex, OnceLock};
    static KEPT: OnceLock<Mutex<BTreeSet<&'static str>>> = OnceLock::new();
    let mut kept = KEPT
        .get_or_init(|| Mutex::new(BTreeSet::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(e) = kept.get(emoji) {
        return e;
    }
    let e: &'static str = Box::leak(emoji.to_owned().into_boxed_str());
    kept.insert(e);
    e
}

/// What the composer is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Write,
    Reply(Id),
    Edit(Id),
}

/// A file being attached.
#[derive(Debug, Clone)]
pub struct Upload {
    pub name: String,
    pub bytes: u64,
    /// 0.0 to 1.0.
    pub progress: f32,
    remove: FocusHandle,
}

impl Upload {
    #[must_use]
    pub fn done(&self) -> bool {
        self.progress >= 1.0
    }
}

/// How the shell is arranged, for the header's buttons.
#[derive(Debug, Clone, Copy, Default)]
pub struct Chrome {
    /// Compact window: a button shows the sidebar.
    pub compact: bool,
    pub sidebar_open: bool,
    pub details_open: bool,
}

/// An open conversation: its messages and list.
struct Open {
    log: Log,
    list: Entity<VirtualList>,
    _older: Subscription,
}

/// Mock files the paperclip attaches, in turn.
const FILES: [(&str, u64); 3] = [
    ("screenshot.png", 482_133),
    ("meeting-notes.pdf", 1_204_224),
    ("demo.mov", 9_830_400),
];

pub struct MessagePane {
    conversation: Conversation,
    open: HashMap<Conversation, Open>,
    composer: Entity<TextEditor>,
    drafts: HashMap<Conversation, Fragment>,
    mode: Mode,
    uploads: Vec<Upload>,
    attached: usize,
    uploading: Option<Task<()>>,
    /// Slow mode: seconds until you may send again here.
    slow: Option<(Conversation, u32)>,
    ticking: Option<Task<()>>,
    hovered: Option<Id>,
    menu: Slot<ContextMenu>,
    dialog: Slot<Dialog>,
    members_button: FocusHandle,
    pins_button: FocusHandle,
    call_button: FocusHandle,
    details_button: FocusHandle,
    channels_button: FocusHandle,
    attach_button: FocusHandle,
    emoji_button: FocusHandle,
    emoji_at: TriggerBounds,
    send_button: FocusHandle,
    cancel_button: FocusHandle,
    close_button: FocusHandle,
    /// Your posts on their way, by the session's command id.
    outgoing: HashMap<CommandId, (Conversation, Id)>,
    /// Your messages the server just took, and when: they ease from
    /// [`row::PENDING`] to solid.
    acked: HashMap<Id, std::time::Instant>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<MessagePaneEvent> for MessagePane {}

/// Who `@` finds: the people of the workspace.
struct People;

impl MentionSource for People {
    fn search(&self, query: &str, _: &App) -> Vec<MentionOption> {
        let q = query.to_lowercase();
        mock::PEOPLE
            .iter()
            .filter(|p| {
                q.is_empty()
                    || p.name.to_lowercase().contains(&q)
                    || p.username.contains(q.as_str())
            })
            .take(8)
            .map(|p| MentionOption {
                mention: Mention::user(p.id, p.name),
                detail: Some(format!("@{}", p.username).into()),
            })
            .collect()
    }
}

impl MessagePane {
    /// The pane, showing `conversation` (a channel or a DM).
    pub fn new(conversation: Conversation, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with_log(Log::mock(conversation), window, cx)
    }

    /// A thread's pane (the right panel): `root` (a message of `parent`)
    /// and its replies.
    pub fn thread(
        parent: model::Parent,
        root: &model::Message,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::with_log(Log::thread(parent, root), window, cx)
    }

    /// Forum post `id`'s thread (the right panel).
    pub fn post(id: &'static str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with_log(Log::post(id), window, cx)
    }

    fn with_log(log: Log, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let conversation = log.conversation;
        let composer = cx.new(|cx| {
            // One line to start, growing as you write; the composer's card
            // is its frame.
            TextEditor::rich("Message", cx)
                .frameless()
                .min_lines(1.0)
                .placeholder(placeholder(conversation))
                .submit_on_enter(true)
                .mentions(People)
        });
        let submitted = cx.subscribe_in(
            &composer,
            window,
            |pane, _, event: &TextEditorEvent, window, cx| {
                if *event == TextEditorEvent::Submit {
                    pane.send(window, cx);
                }
            },
        );
        let stop = |cx: &mut Context<Self>| cx.focus_handle().tab_stop(true);
        let mut pane = Self {
            conversation,
            open: HashMap::new(),
            composer,
            drafts: HashMap::new(),
            mode: Mode::Write,
            uploads: Vec::new(),
            attached: 0,
            uploading: None,
            slow: None,
            ticking: None,
            hovered: None,
            menu: Slot::default(),
            dialog: Slot::default(),
            members_button: stop(cx),
            pins_button: stop(cx),
            call_button: stop(cx),
            details_button: stop(cx),
            channels_button: stop(cx),
            attach_button: stop(cx),
            emoji_button: stop(cx),
            emoji_at: TriggerBounds::default(),
            send_button: stop(cx),
            cancel_button: stop(cx),
            close_button: stop(cx),
            outgoing: HashMap::new(),
            acked: HashMap::new(),
            _subscriptions: vec![submitted],
        };
        // The list is a cached view (it redraws only when notified), and its
        // rows draw from the pane: when the pane changes, so may they.
        let redraw_rows = cx.observe_self(|pane, cx| {
            let list = pane.current().list.clone();
            list.update(cx, |_, cx| cx.notify());
        });
        pane._subscriptions.push(redraw_rows);
        // Replies to your posts, and the connection, from the session.
        if let Some(session) = kizuna_session::session(cx) {
            let heard = cx.subscribe(&session, |pane, _, e: &SessionEvent, cx| {
                pane.session_event(e, cx);
            });
            pane._subscriptions.push(heard);
        }
        pane.insert(log, cx);
        pane
    }

    // ── reading ────────────────────────────────────────────────────────

    #[must_use]
    pub fn conversation(&self) -> Conversation {
        self.conversation
    }

    /// The current conversation's list.
    #[must_use]
    pub fn list(&self) -> &Entity<VirtualList> {
        &self.current().list
    }

    #[must_use]
    pub fn composer(&self) -> &Entity<TextEditor> {
        &self.composer
    }

    /// The current conversation's messages.
    #[must_use]
    pub fn log(&self) -> &Log {
        &self.current().log
    }

    #[must_use]
    pub fn mode(&self) -> Mode {
        self.mode
    }

    #[must_use]
    pub fn uploads(&self) -> &[Upload] {
        &self.uploads
    }

    /// Seconds of slow mode left here (0: you may send).
    #[must_use]
    pub fn slow_left(&self) -> u32 {
        match self.slow {
            Some((c, secs)) if c == self.conversation => secs,
            _ => 0,
        }
    }

    /// Whether a menu or dialog of the pane is open.
    #[must_use]
    pub fn overlay_open(&self) -> bool {
        self.menu.is_open() || self.dialog.is_open()
    }

    /// The open menu (tests).
    #[must_use]
    pub fn open_menu(&self) -> Option<&Entity<ContextMenu>> {
        self.menu.view()
    }

    /// The open dialog (tests).
    #[must_use]
    pub fn open_dialog(&self) -> Option<&Entity<Dialog>> {
        self.dialog.view()
    }

    fn current(&self) -> &Open {
        &self.open[&self.conversation]
    }

    fn current_mut(&mut self) -> &mut Open {
        self.open
            .get_mut(&self.conversation)
            .expect("the current conversation is open")
    }

    /// The message the keyboard is on, if the active row is one.
    #[must_use]
    pub fn active_message(&self, cx: &App) -> Option<Id> {
        let open = self.current();
        let position = open.list.read(cx).active()?;
        open.log.message_at(position).map(|m| m.id)
    }

    // ── navigating ─────────────────────────────────────────────────────

    /// Shows `conversation` (its draft, list and place come back).
    pub fn show(&mut self, conversation: Conversation, cx: &mut Context<Self>) {
        if conversation == self.conversation {
            return;
        }
        let draft = self.composer.read(cx).editor().to_fragment();
        self.drafts.insert(self.conversation, draft);
        self.conversation = conversation;
        self.ensure_open(conversation, cx);
        self.mode = Mode::Write;
        self.uploads.clear();
        self.hovered = None;
        let draft = self.drafts.remove(&conversation).unwrap_or_default();
        self.composer.update(cx, |t, cx| {
            t.set_placeholder(placeholder(conversation), cx);
            t.set_error(None, cx);
            t.update_editor(cx, |e| e.set_fragment(&draft));
        });
        cx.notify();
    }

    fn ensure_open(&mut self, conversation: Conversation, cx: &mut Context<Self>) {
        if !self.open.contains_key(&conversation) {
            self.insert(Log::mock(conversation), cx);
        }
    }

    fn insert(&mut self, log: Log, cx: &mut Context<Self>) {
        let conversation = log.conversation;
        let total = log.entries.len();
        let pane = cx.weak_entity();
        let label = if conversation.is_thread() {
            format!("Thread in {}", conversation.title())
        } else {
            format!("Messages in {}", conversation.title())
        };
        let list = cx.new(|cx| {
            let this = cx.weak_entity();
            VirtualList::new(
                label,
                total,
                PAGE,
                move |position, window, cx: &mut App| {
                    draw_row(&pane, &this, conversation, position, window, cx)
                },
                cx,
            )
        });
        let older = cx.subscribe(&list, |_, list, event: &VirtualListEvent, cx| match event {
            VirtualListEvent::NeedOlder => list.update(cx, |l, cx| l.prepend(PAGE, cx)),
            // Its whole history is loaded below the oldest row.
            VirtualListEvent::NeedNewer | VirtualListEvent::NeedLatest => {}
        });
        self.open.insert(
            conversation,
            Open {
                log,
                list,
                _older: older,
            },
        );
    }

    /// Goes to message `id` (a reply's quote): it becomes the keyboard's
    /// message, in view.
    pub fn go_to(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.current();
        let Some(position) = open.log.position_of(id) else {
            return;
        };
        let list = open.list.clone();
        list.update(cx, |l, cx| l.select(position, cx));
        window.focus(&list.focus_handle(cx), cx);
    }

    pub(crate) fn set_hovered(&mut self, id: Id, hovered: bool, cx: &mut Context<Self>) {
        let next = if hovered {
            Some(id)
        } else if self.hovered == Some(id) {
            None
        } else {
            self.hovered
        };
        if next != self.hovered {
            self.hovered = next;
            cx.notify();
        }
    }

    fn focus_composer(&self, window: &mut Window, cx: &mut App) {
        let handle = self.composer.read(cx).focus_handle().clone();
        window.focus(&handle, cx);
    }

    // ── message actions ────────────────────────────────────────────────

    /// The row of message `id` changed height.
    fn changed(&mut self, id: Id, cx: &mut Context<Self>) {
        let open = self.current();
        if let Some(position) = open.log.position_of(id) {
            open.list.update(cx, |l, cx| l.remeasure(position, cx));
        }
        cx.notify();
    }

    pub fn toggle_reaction(&mut self, id: Id, emoji: &'static str, cx: &mut Context<Self>) {
        if let Some(m) = self.current_mut().log.message_mut(id) {
            m.toggle_reaction(emoji, mock::ME);
        }
        self.changed(id, cx);
    }

    /// Replies to message `id`: the composer shows what you're answering.
    pub fn reply(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_post() || self.log().message(id).is_none_or(|m| m.is_system()) {
            return;
        }
        if matches!(self.mode, Mode::Edit(_)) {
            self.composer.update(cx, |t, cx| {
                t.update_editor(cx, kizuna_rich_text::Editor::clear)
            });
        }
        self.mode = Mode::Reply(id);
        self.focus_composer(window, cx);
        cx.notify();
    }

    /// Edits your message `id` in the composer.
    pub fn edit(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.log().message(id) else {
            return;
        };
        let Body::Blocks(blocks) = &m.body else {
            return;
        };
        if m.author != mock::ME {
            return;
        }
        let fragment = to_fragment(blocks);
        self.mode = Mode::Edit(id);
        self.composer.update(cx, |t, cx| {
            t.set_error(None, cx);
            t.update_editor(cx, |e| e.set_fragment(&fragment));
        });
        self.focus_composer(window, cx);
        cx.notify();
    }

    /// Opens the thread under message `id` (not inside a thread).
    pub fn open_thread(&mut self, id: Id, cx: &mut Context<Self>) {
        let Some(parent) = model::Parent::of(self.conversation) else {
            return;
        };
        let Some(m) = self.log().message(id) else {
            return;
        };
        if m.is_system() || m.is_deleted() {
            return;
        }
        cx.emit(MessagePaneEvent::OpenThread(parent, Box::new(m.clone())));
    }

    /// A reply was sent in the thread under message `root` of
    /// `conversation`: its summary counts it.
    pub fn note_reply(&mut self, conversation: Conversation, root: Id, cx: &mut Context<Self>) {
        let Some(open) = self.open.get_mut(&conversation) else {
            return;
        };
        open.log.replied(root);
        if let Some(position) = open.log.position_of(root) {
            open.list.update(cx, |l, cx| l.remeasure(position, cx));
        }
        cx.notify();
    }

    pub fn toggle_pin(&mut self, id: Id, cx: &mut Context<Self>) {
        if let Some(m) = self.current_mut().log.message_mut(id) {
            if m.is_system() || m.is_deleted() {
                return;
            }
            m.pinned = !m.pinned;
        }
        self.changed(id, cx);
    }

    /// Asks, then deletes your message `id`.
    pub fn delete(&mut self, id: Id, window: &mut Window, cx: &mut Context<Self>) {
        let own = self
            .log()
            .message(id)
            .is_some_and(|m| m.author == mock::ME && matches!(m.body, Body::Blocks(_)));
        if !own {
            return;
        }
        let dialog = self.dialog.open(
            Kind::Dialog,
            |p: &mut Self| &mut p.dialog,
            |window, cx| {
                let d = Dialog::new("Delete this message?", Shape::Centre, cx)
                    .body("It will be gone for everyone in the conversation. This can't be undone.")
                    .action(
                        DialogAction::new("cancel", "Cancel", ButtonStyle::Secondary).initial(),
                        cx,
                    )
                    .action(
                        DialogAction::new("delete", "Delete message", ButtonStyle::Danger),
                        cx,
                    )
                    .alert();
                d.focus_initial(window, cx);
                d
            },
            window,
            cx,
        );
        let acted = cx.subscribe(&dialog, move |pane, _, e: &DialogEvent, cx| {
            let DialogEvent::Action(action) = e;
            if action == "delete" {
                pane.remove(id, cx);
            }
        });
        self.dialog.keep(acted);
    }

    fn remove(&mut self, id: Id, cx: &mut Context<Self>) {
        if let Some(m) = self.current_mut().log.message_mut(id) {
            m.body = Body::Deleted;
            m.attachments.clear();
            m.reactions.clear();
            m.unfurl = None;
            m.edited = false;
            m.pinned = false;
        }
        if matches!(self.mode, Mode::Edit(e) | Mode::Reply(e) if e == id) {
            self.mode = Mode::Write;
        }
        self.changed(id, cx);
    }

    /// Where a menu for the keyboard's message opens: at the right of its
    /// row.
    fn menu_point(&self, cx: &App) -> Point<Pixels> {
        self.current()
            .list
            .read(cx)
            .active_bounds()
            .map_or(point(px(200.0), px(200.0)), |b| {
                point(b.right() - px(240.0), b.top() + px(space::S2))
            })
    }

    /// Quick reactions for message `id`, at `at` (or by its row).
    pub fn open_reactions(
        &mut self,
        id: Id,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .log()
            .message(id)
            .is_none_or(|m| m.is_system() || m.is_deleted())
        {
            return;
        }
        let at = at.unwrap_or_else(|| self.menu_point(cx));
        let menu = self.menu.open(
            Kind::Menu,
            |p: &mut Self| &mut p.menu,
            move |window, cx| {
                let mut items = emoji_items();
                items.push(MenuItem::new(MORE_EMOJI, "More emoji…").group("All"));
                ContextMenu::new("Add a reaction", items, at, window, cx)
            },
            window,
            cx,
        );
        let picked = cx.subscribe_in(&menu, window, move |pane, _, e: &MenuEvent, window, cx| {
            let MenuEvent::Pick(pick) = e;
            pane.menu.close(window, cx);
            if pick.as_ref() == MORE_EMOJI {
                let near = gpui::Bounds::new(at, gpui::size(px(1.0), px(1.0)));
                cx.emit(MessagePaneEvent::PickEmoji(EmojiFor::Reaction(id), near));
            } else if let Some((emoji, _)) = EMOJI.iter().find(|(e, _)| *e == pick.as_ref()) {
                pane.toggle_reaction(id, emoji, cx);
            }
        });
        self.menu.keep(picked);
    }

    /// Everything you can do with message `id`.
    pub fn open_actions(
        &mut self,
        id: Id,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(m) = self.log().message(id) else {
            return;
        };
        if m.is_system() || m.is_deleted() {
            return;
        }
        let own = m.author == mock::ME;
        let author = m.author;
        let pinned = m.pinned;
        let failed = m.delivery == Delivery::Failed;
        let can_post = self.can_post();
        let at = at.unwrap_or_else(|| self.menu_point(cx));
        let key = |id: &str, cx: &App| registry::display(cx, id);
        let mut items = Vec::new();
        if failed {
            items.push(MenuItem::new("retry", "Retry sending").group("Couldn't send"));
        }
        items.extend([
            MenuItem::new("react", "Add a reaction")
                .keys(key("messaging.react", cx))
                .submenu(emoji_items()),
            MenuItem::new("reply", "Reply")
                .keys(key("messaging.reply", cx))
                .disabled(!can_post),
            MenuItem::new("thread", "Reply in thread").keys(key("messaging.thread", cx)),
            MenuItem::new("edit", "Edit")
                .keys(key("messaging.edit", cx))
                .disabled(!own),
            MenuItem::new("pin", if pinned { "Unpin" } else { "Pin to channel" })
                .keys(key("messaging.pin", cx)),
            MenuItem::new("copy", "Copy text"),
            MenuItem::new("profile", "View profile").detail(mock::person_by_id(author).name),
            MenuItem::new("delete", "Delete message")
                .keys(key("messaging.delete", cx))
                .disabled(!own)
                .danger(),
        ]);
        let menu = self.menu.open(
            Kind::Menu,
            |p: &mut Self| &mut p.menu,
            move |window, cx| ContextMenu::new("Message actions", items, at, window, cx),
            window,
            cx,
        );
        let picked = cx.subscribe_in(&menu, window, move |pane, _, e: &MenuEvent, window, cx| {
            let MenuEvent::Pick(pick) = e;
            pane.menu.close(window, cx);
            match pick.as_ref() {
                "reply" => pane.reply(id, window, cx),
                "thread" => pane.open_thread(id, cx),
                "edit" => pane.edit(id, window, cx),
                "pin" => pane.toggle_pin(id, cx),
                "retry" => pane.retry(id, cx),
                "delete" => pane.delete(id, window, cx),
                "profile" => pane.show_profile(author, None, cx),
                "copy" => {
                    if let Some(m) = pane.log().message(id) {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(m.plain_text()));
                    }
                }
                emoji => {
                    if let Some((emoji, _)) = EMOJI.iter().find(|(e, _)| *e == emoji) {
                        pane.toggle_reaction(id, emoji, cx);
                    }
                }
            }
        });
        self.menu.keep(picked);
    }

    /// Asks for `person`'s profile card, by `at` (or by the keyboard's
    /// message).
    pub fn show_profile(
        &mut self,
        person: &'static str,
        at: Option<gpui::Bounds<Pixels>>,
        cx: &mut Context<Self>,
    ) {
        let at = at
            .or_else(|| self.current().list.read(cx).active_bounds())
            .unwrap_or_default();
        cx.emit(MessagePaneEvent::ShowProfile(person, at));
    }

    /// Runs `f` on the keyboard's message.
    fn on_active(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Self, Id, &mut Window, &mut Context<Self>),
    ) {
        if let Some(id) = self.active_message(cx) {
            f(self, id, window, cx);
        }
    }

    // ── the composer ───────────────────────────────────────────────────

    fn can_post(&self) -> bool {
        !matches!(model::posting(self.conversation), Posting::Closed(_))
    }

    /// Leaves reply or edit mode (Esc). Returns whether there was one.
    pub fn cancel_mode(&mut self, cx: &mut Context<Self>) -> bool {
        match self.mode {
            Mode::Write => false,
            Mode::Reply(_) => {
                self.mode = Mode::Write;
                cx.notify();
                true
            }
            Mode::Edit(_) => {
                self.mode = Mode::Write;
                self.composer.update(cx, |t, cx| {
                    t.set_error(None, cx);
                    t.update_editor(cx, kizuna_rich_text::Editor::clear);
                });
                cx.notify();
                true
            }
        }
    }

    /// The paperclip: attaches the next mock file, which uploads with
    /// progress.
    pub fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (name, bytes) = FILES[self.attached % FILES.len()];
        self.attached += 1;
        let remove = cx.focus_handle().tab_stop(true);
        self.uploads.push(Upload {
            name: name.to_owned(),
            bytes,
            progress: 0.0,
            remove,
        });
        let _ = window;
        if self.uploading.is_none() {
            self.uploading = Some(cx.spawn(async move |pane, cx| {
                loop {
                    cx.background_executor().timer(UPLOAD_TICK).await;
                    let more = pane
                        .update(cx, |p, cx| {
                            for u in &mut p.uploads {
                                u.progress = (u.progress + UPLOAD_STEP).min(1.0);
                            }
                            cx.notify();
                            p.uploads.iter().any(|u| !u.done())
                        })
                        .unwrap_or(false);
                    if !more {
                        break;
                    }
                }
                pane.update(cx, |p, _| p.uploading = None).ok();
            }));
        }
        cx.notify();
    }

    /// Takes attachment `ix` off the message.
    pub fn remove_upload(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if ix < self.uploads.len() {
            self.uploads.remove(ix);
            self.focus_composer(window, cx);
            cx.notify();
        }
    }

    /// Emoji for the composer.
    /// The composer's Emoji button: the shell shows the full picker.
    fn open_emoji(&mut self, cx: &mut Context<Self>) {
        let at = self.emoji_at.get();
        cx.emit(MessagePaneEvent::PickEmoji(EmojiFor::Composer, at));
    }

    /// Puts `emoji` (from the full picker) in the composer at the caret;
    /// focus goes back to the composer.
    pub fn insert_emoji(&mut self, emoji: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.composer
            .update(cx, |t, cx| t.update_editor(cx, |ed| ed.insert_text(emoji)));
        self.focus_composer(window, cx);
    }

    /// Adds (or takes back) your `emoji` reaction to message `id`.
    pub fn react(&mut self, id: Id, emoji: &str, cx: &mut Context<Self>) {
        self.toggle_reaction(id, intern(emoji), cx);
    }

    /// Sends what's in the composer (or saves the edit).
    pub fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_post() {
            return;
        }
        let fragment = self.composer.read(cx).editor().to_fragment();
        let blocks = from_fragment(&fragment);
        if let Mode::Edit(id) = self.mode {
            if blocks.is_empty() {
                // An emptied edit is a delete: ask.
                self.delete(id, window, cx);
                return;
            }
            if let Some(m) = self.current_mut().log.message_mut(id) {
                if m.body != Body::Blocks(blocks.clone()) {
                    m.edited = true;
                }
                m.body = Body::Blocks(blocks);
            }
            self.mode = Mode::Write;
            self.clear_composer(cx);
            self.changed(id, cx);
            return;
        }
        if blocks.is_empty() && self.uploads.is_empty() {
            return;
        }
        let left = self.slow_left();
        if left > 0 {
            let text = format!(
                "Slow mode: you can send again in {}.",
                countdown(left.into())
            );
            self.composer
                .update(cx, |t, cx| t.set_error(Some(text.into()), cx));
            return;
        }
        if self.uploads.iter().any(|u| !u.done()) {
            self.composer.update(cx, |t, cx| {
                t.set_error(Some("Wait for the files to finish uploading.".into()), cx);
            });
            return;
        }
        let attachments = self
            .uploads
            .drain(..)
            .map(|u| {
                if u.name.ends_with(".png") {
                    Attachment::Image {
                        name: u.name,
                        width: 1440,
                        height: 900,
                    }
                } else {
                    Attachment::File {
                        name: u.name,
                        bytes: u.bytes,
                    }
                }
            })
            .collect();
        let reply_to = match self.mode {
            Mode::Reply(id) => Some(id),
            _ => None,
        };
        let text = self.composer.read(cx).editor().plain_text();
        // Through the session when there is one (the app); a pane on its
        // own (tests, the Gallery) posts at once, or queues while forced
        // offline.
        let session = kizuna_session::session(cx);
        let delivery = if session.is_some() {
            Delivery::Sending
        } else if screen::state(cx) == ScreenState::Offline {
            Delivery::Queued
        } else {
            Delivery::Sent
        };
        let conversation = self.conversation;
        let open = self.current_mut();
        let before = open.log.entries.len();
        let id = open.log.send(blocks, attachments, reply_to, delivery);
        if let Some(session) = session {
            self.post_through(&session, conversation, id, text, cx);
        }
        let open = self.current_mut();
        let added = open.log.entries.len() - before;
        let list = open.list.clone();
        list.update(cx, |l, cx| {
            l.push(added, cx);
            l.jump_to_latest(cx);
        });
        self.mode = Mode::Write;
        self.clear_composer(cx);
        if let Conversation::Thread(parent, root) = self.conversation {
            cx.emit(MessagePaneEvent::Replied(parent, root));
        }
        if let Posting::Slow(secs) = model::posting(self.conversation) {
            self.start_slow(secs, cx);
        }
        cx.notify();
    }

    /// Sends message `id` of `conversation` through `session`.
    fn post_through(
        &mut self,
        session: &Entity<kizuna_session::Session>,
        conversation: Conversation,
        id: Id,
        text: String,
        cx: &mut Context<Self>,
    ) {
        let command = Command::Post {
            conversation: format!("{conversation:?}"),
            text,
        };
        let sent = session.update(cx, |s, cx| s.send(command, cx));
        self.outgoing.insert(sent, (conversation, id));
    }

    /// Retry sending your message `id` (it failed).
    pub fn retry(&mut self, id: Id, cx: &mut Context<Self>) {
        let Some(session) = kizuna_session::session(cx) else {
            return;
        };
        let conversation = self.conversation;
        let Some(m) = self.current_mut().log.message_mut(id) else {
            return;
        };
        if m.delivery != Delivery::Failed {
            return;
        }
        m.delivery = Delivery::Sending;
        let text = m.plain_text();
        self.post_through(&session, conversation, id, text, cx);
        self.changed(id, cx);
    }

    /// The session heard from the server about one of your posts (or the
    /// connection).
    fn session_event(&mut self, event: &SessionEvent, cx: &mut Context<Self>) {
        match event {
            SessionEvent::Queued(sent) => {
                if let Some(&(conversation, id)) = self.outgoing.get(sent) {
                    self.set_delivery(conversation, id, Delivery::Queued, cx);
                }
            }
            SessionEvent::Status(status) if status.is_connected() => {
                // The outbox goes out now.
                let queued: Vec<(Conversation, Id)> = self.outgoing.values().copied().collect();
                for (conversation, id) in queued {
                    let is_queued = self
                        .open
                        .get(&conversation)
                        .and_then(|o| o.log.message(id))
                        .is_some_and(|m| m.delivery == Delivery::Queued);
                    if is_queued {
                        self.set_delivery(conversation, id, Delivery::Sending, cx);
                    }
                }
            }
            SessionEvent::Reply(sent, result) => {
                let Some((conversation, id)) = self.outgoing.remove(sent) else {
                    return;
                };
                if result.is_ok() {
                    self.set_delivery(conversation, id, Delivery::Sent, cx);
                    return;
                }
                self.set_delivery(conversation, id, Delivery::Failed, cx);
                // Too fast: the session says "Slow down" and counts down
                // itself; either way it can be sent again from its actions.
                if !matches!(result, Err(BackendError::RateLimited { .. }))
                    && let Some(session) = kizuna_session::session(cx)
                {
                    session.update(cx, |s, cx| {
                        s.announce(
                            "Your message couldn't be sent. Retry from its actions.",
                            true,
                            cx,
                        );
                    });
                }
            }
            SessionEvent::Status(_)
            | SessionEvent::Welcome(_)
            | SessionEvent::UpdateRequired { .. }
            | SessionEvent::SignedOut(_)
            | SessionEvent::Pushed(_)
            | SessionEvent::Workspaces
            | SessionEvent::Channels { .. }
            | SessionEvent::Messages { .. }
            | SessionEvent::ChannelHead { .. }
            | SessionEvent::Sent { .. }
            | SessionEvent::People => {}
        }
    }

    fn set_delivery(
        &mut self,
        conversation: Conversation,
        id: Id,
        delivery: Delivery,
        cx: &mut Context<Self>,
    ) {
        let Some(open) = self.open.get_mut(&conversation) else {
            return;
        };
        let Some(m) = open.log.message_mut(id) else {
            return;
        };
        if m.delivery == delivery {
            return;
        }
        let was = m.delivery;
        m.delivery = delivery;
        if let Some(position) = open.log.position_of(id) {
            open.list.update(cx, |l, cx| l.remeasure(position, cx));
        }
        // Taken by the server: it goes solid (§7.3).
        if was == Delivery::Sending && delivery == Delivery::Sent && !cx.reduce_motion() {
            let now = cx.background_executor().now();
            self.acked
                .retain(|_, since| now.saturating_duration_since(*since) < ACK_FADE);
            self.acked.insert(id, now);
        }
        cx.notify();
    }

    /// Message `id`'s delivery in the conversation shown (tests).
    #[must_use]
    pub fn delivery(&self, id: Id) -> Option<Delivery> {
        self.log().message(id).map(|m| m.delivery)
    }

    /// How solid message `id` in the conversation shown is drawn (tests).
    #[must_use]
    pub fn opacity(&self, id: Id, cx: &App) -> Option<f32> {
        let now = cx.background_executor().now();
        self.log().message(id).map(|m| self.solidity(m, now).0)
    }

    /// How solid `m` is drawn at `now`, and whether it is still easing:
    /// [`row::PENDING`] on its way, then solid over [`ACK_FADE`] once the
    /// server has it (§7.3).
    fn solidity(&self, m: &model::Message, now: std::time::Instant) -> (f32, bool) {
        match m.delivery {
            Delivery::Sending | Delivery::Queued => (row::PENDING, false),
            Delivery::Sent | Delivery::Failed => {
                self.acked.get(&m.id).map_or((1.0, false), |since| {
                    let t = now.saturating_duration_since(*since).as_secs_f32()
                        / ACK_FADE.as_secs_f32();
                    if t >= 1.0 {
                        (1.0, false)
                    } else {
                        let eased = motion::EASE_STANDARD.at(t);
                        (row::PENDING + (1.0 - row::PENDING) * eased, true)
                    }
                })
            }
        }
    }

    fn clear_composer(&mut self, cx: &mut Context<Self>) {
        self.composer.update(cx, |t, cx| {
            t.set_error(None, cx);
            t.update_editor(cx, kizuna_rich_text::Editor::clear);
        });
    }

    /// Slow mode: counts down `secs` before you may send here again.
    fn start_slow(&mut self, secs: u32, cx: &mut Context<Self>) {
        self.slow = Some((self.conversation, secs));
        self.ticking = Some(cx.spawn(async move |pane, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let more = pane
                    .update(cx, |p, cx| {
                        let left = match &mut p.slow {
                            Some((_, left)) => {
                                *left = left.saturating_sub(1);
                                *left
                            }
                            None => 0,
                        };
                        if left == 0 {
                            p.slow = None;
                            p.composer.update(cx, |t, cx| t.set_error(None, cx));
                        }
                        cx.notify();
                        left > 0
                    })
                    .unwrap_or(false);
                if !more {
                    break;
                }
            }
        }));
    }

    // ── drawing ────────────────────────────────────────────────────────

    /// The header: the conversation's name and topic, members, pins, call
    /// and details.
    pub fn header(&mut self, chrome: Chrome, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let keys = |id: &str, cx: &App| registry::display(cx, id).map(SharedString::from);
        let (title, topic, members, pins) = match self.conversation {
            Conversation::Channel(id) => {
                let ch = mock::channel_by_id(id);
                (
                    format!("# {}", ch.name),
                    ch.topic.to_owned(),
                    Some(ch.members),
                    Some(u32::try_from(self.log().pinned().len()).unwrap_or(0)),
                )
            }
            Conversation::Dm(id) => {
                let dm = mock::dm_by_id(id);
                let topic = match dm.with {
                    [one] => {
                        let p = mock::person_by_id(one);
                        format!("{} · {}", p.title, p.pronouns)
                    }
                    many => format!("Group of {}", many.len() + 1),
                };
                let members =
                    (dm.with.len() > 1).then(|| u32::try_from(dm.with.len() + 1).unwrap_or(0));
                (mock::dm_title(dm), topic, members, None)
            }
            Conversation::Thread(..) => return self.thread_header(cx),
        };
        let channels = chrome.compact.then(|| {
            tooltip(
                "tip-channels",
                "Channels",
                keys("shell.toggle-sidebar", cx),
                &self.channels_button,
                icon_button(
                    "show-channels",
                    Icon::Hash,
                    "Channels",
                    &self.channels_button,
                    &theme,
                )
                .aria_expanded(chrome.sidebar_open)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(MessagePaneEvent::ShowChannels))),
            )
        });
        // "👥 14" on screen, "Members, 14" to screen readers and tests.
        let count_button = |id: &'static str,
                            handle: &FocusHandle,
                            ic: Icon,
                            n: u32,
                            label: String,
                            event: MessagePaneEvent,
                            cx: &mut Context<Self>| {
            button(id, n.to_string(), ButtonStyle::Ghost, handle, &theme)
                .compact()
                .leading_icon(ic)
                .spoken(label)
                .debug_selector(move || id.into())
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(event.clone())))
        };
        let members = members.map(|n| {
            count_button(
                "header-members",
                &self.members_button,
                Icon::Users,
                n,
                format!("Members, {n}"),
                MessagePaneEvent::ShowMembers,
                cx,
            )
        });
        let pins = pins.filter(|n| *n > 0).map(|n| {
            count_button(
                "header-pins",
                &self.pins_button,
                Icon::Pin,
                n,
                format!("Pinned messages, {n}"),
                MessagePaneEvent::ShowPins,
                cx,
            )
        });
        let call = tooltip(
            "tip-call",
            "Calls are coming later",
            None,
            &self.call_button,
            icon_button(
                "header-call",
                Icon::Phone,
                "Start a call",
                &self.call_button,
                &theme,
            )
            .disabled(true),
        );
        let details = tooltip(
            "tip-details",
            "Channel details",
            keys("shell.toggle-right-panel", cx),
            &self.details_button,
            icon_button(
                "show-details",
                Icon::Info,
                "Channel details",
                &self.details_button,
                &theme,
            )
            .aria_expanded(chrome.details_open)
            .toggled(chrome.details_open)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(MessagePaneEvent::ToggleDetails))),
        );
        screen::header("channel-title", title, 1, &theme)
            .debug_selector(|| "channel-header".into())
            .when_some(channels, |h, b| h.leading(b))
            .subtitle("channel-topic", topic)
            .children(members)
            .children(pins)
            .child(call)
            .child(details)
            .child(screen::marker("messaging.header", cx))
            .into_any_element()
    }

    /// A thread's header: "Thread", where it is, and a close button.
    fn thread_header(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let place = match self.conversation {
            Conversation::Thread(model::Parent::Post(_), _) => {
                format!("#{}", model::FORUM)
            }
            other => other.title(),
        };
        let replies = self.log().replies();
        let title = if let Conversation::Thread(model::Parent::Post(id), _) = self.conversation {
            mock::forum_post(id).title.to_owned()
        } else {
            "Thread".to_owned()
        };
        let keys = registry::display(cx, "kit.dismiss").map(SharedString::from);
        screen::header("thread-title", title, 2, &theme)
            .debug_selector(|| "thread-header".into())
            .child(screen::marker("messaging.thread-panel", cx))
            .child(
                text::readable(
                    "thread-place",
                    format!(
                        "{place} · {}",
                        if replies == 1 {
                            "1 reply".to_owned()
                        } else {
                            format!("{replies} replies")
                        }
                    ),
                    text::muted,
                    &theme,
                )
                .flex_none()
                .max_w(px(220.0))
                .truncate(),
            )
            .child(tooltip(
                "tip-close-thread",
                "Close thread",
                keys,
                &self.close_button,
                icon_button(
                    "close-thread",
                    Icon::X,
                    "Close thread",
                    &self.close_button,
                    &theme,
                )
                .on_click(cx.listener(|_, _, _, cx| cx.emit(MessagePaneEvent::Close))),
            ))
            .into_any_element()
    }

    /// The message list in the app's screen state, with the list's keys.
    pub fn messages(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let list = self.current().list.clone();
        let title = self.conversation.title();
        div()
            .key_context(LIST)
            .size_full()
            .on_action(cx.listener(|p, _: &MessageActions, w, cx| {
                p.on_active(w, cx, |p, id, w, cx| p.open_actions(id, None, w, cx));
            }))
            .on_action(cx.listener(|p, _: &OpenContextMenu, w, cx| {
                p.on_active(w, cx, |p, id, w, cx| p.open_actions(id, None, w, cx));
            }))
            .on_action(cx.listener(|p, _: &ReplyToMessage, w, cx| {
                p.on_active(w, cx, Self::reply);
            }))
            .on_action(cx.listener(|p, _: &ReplyInThread, w, cx| {
                p.on_active(w, cx, |p, id, _, cx| p.open_thread(id, cx));
            }))
            .on_action(cx.listener(|p, _: &EditMessage, w, cx| {
                p.on_active(w, cx, Self::edit);
            }))
            .on_action(cx.listener(|p, _: &ReactToMessage, w, cx| {
                p.on_active(w, cx, |p, id, w, cx| p.open_reactions(id, None, w, cx));
            }))
            .on_action(cx.listener(|p, _: &PinMessage, w, cx| {
                p.on_active(w, cx, |p, id, _, cx| p.toggle_pin(id, cx));
            }))
            .on_action(cx.listener(|p, _: &DeleteMessage, w, cx| {
                p.on_active(w, cx, Self::delete);
            }))
            // Esc: back to writing.
            .on_action(cx.listener(|p, _: &Dismiss, w, cx| {
                if p.can_post() {
                    p.focus_composer(w, cx);
                } else {
                    cx.propagate();
                }
            }))
            .child(
                screen::frame("messaging.list", "messages", cx)
                    .empty(
                        Icon::MessagesSquare,
                        "No messages yet",
                        format!("This is the start of {title}. Say hello!"),
                    )
                    .denied(format!(
                        "You don't have access to {title}. Ask an admin to add you."
                    ))
                    // Cached: typing in the composer, or the pointer over
                    // the sidebar, doesn't lay out the messages again.
                    .child(list.cached(StyleRefinement::default().size_full())),
            )
            .into_any_element()
    }

    /// Who is typing, then the composer (or why you can't post).
    pub fn composer_area(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let state = screen::state(cx);
        let typing = self.typing(window, cx);
        let body: AnyElement = match model::posting(self.conversation) {
            Posting::Closed(why) => card::well(&theme)
                .id("composer-closed")
                .debug_selector(|| "composer-closed".into())
                .role(Role::Status)
                .aria_label(why)
                .flex_row()
                .items_center()
                .child(icon::icon(Icon::Lock, c.text_muted))
                .child(text::secondary(why, &theme))
                .into_any_element(),
            _ if !matches!(
                state,
                ScreenState::Populated
                    | ScreenState::Empty
                    | ScreenState::Offline
                    | ScreenState::Reconnecting
            ) =>
            {
                div().into_any_element()
            }
            posting => self.writer(posting, state, window, cx),
        };
        div()
            .flex()
            .flex_col()
            .px(px(space::S4))
            .pt(px(space::S1))
            .pb(px(space::S1))
            // Esc leaves replying or editing.
            .on_action(cx.listener(|p, _: &Dismiss, _, cx| {
                if !p.cancel_mode(cx) {
                    cx.propagate();
                }
            }))
            .child(body)
            // Under the composer, in line with the text you write.
            .child(div().pl(px(space::S6)).child(typing))
            .child(screen::marker("messaging.typing", cx))
            .child(screen::marker("messaging.composer", cx))
            .into_any_element()
    }

    /// "Mei Chen is typing…" with three dots in a wave; an empty line when
    /// nobody is, so nothing jumps.
    fn typing(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors;
        let line = div().h(px(20.0)).flex().items_center().gap(px(space::S1_5));
        let Some(text) = model::typing_text(model::typing(self.conversation)) else {
            return line.into_any_element();
        };
        let phase = motion::loop_phase(motion::LOOP, window, cx);
        let dots = (0..3).map(|i| {
            #[allow(clippy::cast_precision_loss)]
            let t = (phase - i as f32 * 0.125).rem_euclid(1.0);
            let wave = (t * std::f32::consts::TAU).sin().max(0.0);
            div()
                .size(px(4.0))
                .rounded_full()
                .bg(c.text_muted)
                .opacity(0.3 + 0.7 * wave)
                .mt(px(-2.0 * wave))
        });
        line.id("typing")
            .debug_selector(|| "typing".into())
            .role(Role::Status)
            .aria_label(text.clone())
            .child(div().flex().items_center().gap(px(2.0)).children(dots))
            .child(text::caption(text, cx.theme()))
            .into_any_element()
    }

    fn writer(
        &mut self,
        posting: Posting,
        state: ScreenState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let c = theme.colors;
        let banner = match self.mode {
            Mode::Write => None,
            Mode::Reply(id) => self.log().message(id).map(|m| {
                let who = mock::person_by_id(m.author).name;
                (
                    Icon::Reply,
                    format!("Replying to {who}"),
                    Some(m.plain_text()),
                    "composer-reply",
                )
            }),
            Mode::Edit(_) => Some((
                Icon::Pencil,
                "Editing your message".to_owned(),
                None,
                "composer-edit",
            )),
        };
        let banner = banner.map(|(ic, title, quote, selector)| {
            focus::name(&self.cancel_button, "button:Cancel", cx);
            div()
                .id(selector)
                .debug_selector(move || selector.into())
                .role(Role::Status)
                .aria_label(title.clone())
                .flex()
                .items_center()
                .gap(px(space::S2))
                .px(px(space::S3))
                .py(px(space::S1_5))
                .border_b_1()
                .border_color(c.border_subtle)
                .child(icon::icon(ic, c.accent_text))
                .child(text::strong(title, &theme).flex_none())
                .child(
                    text::muted(quote.unwrap_or_default(), &theme)
                        .flex_1()
                        .min_w_0()
                        .truncate(),
                )
                .child(text::caption("Esc to cancel", &theme))
                .child(
                    icon_button(
                        "cancel-mode",
                        Icon::X,
                        "Cancel",
                        &self.cancel_button,
                        &theme,
                    )
                    .compact()
                    .on_click(cx.listener(|p, _, w, cx| {
                        p.cancel_mode(cx);
                        p.focus_composer(w, cx);
                    })),
                )
        });
        let uploads = (!self.uploads.is_empty()).then(|| {
            div()
                .id("uploads")
                .debug_selector(|| "uploads".into())
                .role(Role::List)
                .aria_label("Attachments")
                .flex()
                .flex_wrap()
                .gap(px(space::S2))
                .px(px(space::S3))
                .pt(px(space::S2))
                .children(self.uploads.iter().enumerate().map(|(i, u)| {
                    let state = if u.done() {
                        model::size_text(u.bytes)
                    } else {
                        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                        let pct = (u.progress * 100.0).round() as u32;
                        format!("Uploading {pct} %")
                    };
                    let name = u.name.clone();
                    focus::name_with(&u.remove, || format!("button:Remove {name}"), cx);
                    card::well(&theme)
                        .id(("upload", i))
                        .debug_selector(move || format!("upload-{i}"))
                        .role(Role::ListItem)
                        .aria_label(format!("{name}, {state}"))
                        .flex_row()
                        .items_center()
                        .w(px(220.0))
                        .child(icon::icon(Icon::File, c.text_secondary))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(space::S0_5))
                                .child(text::strong(name.clone(), &theme).truncate())
                                .child(if u.done() {
                                    text::caption(state, &theme).into_any_element()
                                } else {
                                    progress(
                                        ("upload-progress", i),
                                        format!("Uploading {name}"),
                                        Some(u.progress),
                                    )
                                    .into_any_element()
                                }),
                        )
                        .child(
                            icon_button(
                                ("remove-upload", i),
                                Icon::X,
                                format!("Remove {name}"),
                                &u.remove,
                                &theme,
                            )
                            .compact()
                            .on_click(cx.listener(move |p, _, w, cx| p.remove_upload(i, w, cx))),
                        )
                }))
        });
        let slow = match posting {
            Posting::Slow(secs) => {
                let left = self.slow_left();
                let text = if left > 0 {
                    format!("Slow mode · {}", countdown(left.into()))
                } else {
                    format!("Slow mode · one message every {secs} s")
                };
                Some(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(space::S1))
                        .child(icon::icon(
                            Icon::Clock,
                            if left > 0 { c.warning } else { c.text_muted },
                        ))
                        .child(
                            live_line(
                                "slow-mode",
                                text,
                                if left > 0 {
                                    Tone::Warning
                                } else {
                                    Tone::Neutral
                                },
                                &theme,
                            )
                            .debug_selector(|| "slow-mode".into()),
                        ),
                )
            }
            _ => None,
        };
        let waiting = match state {
            ScreenState::Offline => Some((
                "Offline: messages are queued",
                "Offline: messages are queued and sent when you're back.",
            )),
            ScreenState::Reconnecting => Some((
                "Reconnecting: messages are queued",
                "Reconnecting: messages are queued and sent when the connection is back.",
            )),
            _ => None,
        };
        let offline = waiting.map(|(text, label)| {
            div()
                .flex()
                .items_center()
                .gap(px(space::S1))
                .child(icon::icon(Icon::CloudOff, c.warning))
                .child(
                    live_line("composer-offline", text, Tone::Warning, &theme)
                        .debug_selector(|| "composer-offline".into())
                        .aria_label(label),
                )
        });
        let keys = |id: &str, cx: &App| registry::display(cx, id).map(SharedString::from);
        let attach = div().debug_selector(|| "attach".into()).child(tooltip(
            "tip-attach",
            "Attach a file",
            None,
            &self.attach_button,
            icon_button(
                "attach",
                Icon::Paperclip,
                "Attach a file",
                &self.attach_button,
                &theme,
            )
            .compact()
            .on_click(cx.listener(|p, _, w, cx| p.attach(w, cx))),
        ));
        let emoji = div()
            .relative()
            .child(tooltip(
                "tip-emoji",
                "Emoji",
                None,
                &self.emoji_button,
                icon_button("emoji", Icon::Smile, "Emoji", &self.emoji_button, &theme)
                    .compact()
                    .on_click(cx.listener(|p, _, _, cx| p.open_emoji(cx))),
            ))
            .child(self.emoji_at.track());
        let editing = matches!(self.mode, Mode::Edit(_));
        let send_label = if editing { "Save" } else { "Send" };
        let send = tooltip(
            "tip-send",
            send_label,
            keys("kit.submit", cx),
            &self.send_button,
            icon_button(
                "send",
                if editing {
                    Icon::Check
                } else {
                    Icon::SendHorizontal
                },
                send_label,
                &self.send_button,
                &theme,
            )
            .compact()
            .fg(c.accent_text)
            .on_click(cx.listener(|p, _, w, cx| p.send(w, cx))),
        );
        // The card is the field's frame: it lifts and rings in the accent
        // while you write (design language §9, "focused composer").
        let writing = self
            .composer
            .read(cx)
            .focus_handle()
            .contains_focused(window, cx);
        field_frame("composer", writing, &theme)
            .debug_selector(|| "composer".into())
            .children(banner)
            .children(uploads)
            .child(div().pt(px(space::S1)).child(self.composer.clone()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S1))
                    .pl(px(space::S4))
                    .pr(px(space::S2))
                    .pb(px(space::S1_5))
                    .child(attach)
                    .child(emoji)
                    .child(div().flex_1())
                    .children(offline)
                    .children(slow)
                    .child(send),
            )
            .into_any_element()
    }

    /// Menus and dialogs: render them last in the window.
    pub fn overlays(&self) -> Vec<AnyElement> {
        self.menu
            .render()
            .into_iter()
            .chain(self.dialog.render())
            .collect()
    }
}

impl Focusable for MessagePane {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.list().focus_handle(cx)
    }
}

/// "Message #design", "Message Mei Chen"; in a thread, "Reply…".
fn placeholder(conversation: Conversation) -> String {
    if conversation.is_thread() {
        "Reply…".to_owned()
    } else {
        format!("Message {}", conversation.title())
    }
}

fn emoji_items() -> Vec<MenuItem> {
    EMOJI
        .iter()
        .map(|(e, name)| MenuItem::new(*e, *name).glyph(*e))
        .collect()
}

/// Draws row `position` of `conversation` for the list.
fn draw_row(
    pane: &WeakEntity<MessagePane>,
    list: &WeakEntity<VirtualList>,
    conversation: Conversation,
    position: usize,
    window: &mut Window,
    cx: &mut App,
) -> Row {
    let empty = || Row {
        space_before: 0.0,
        label: SharedString::default(),
        element: div().into_any_element(),
    };
    let Some(entity) = pane.upgrade() else {
        return empty();
    };
    let p = entity.read(cx);
    let Some(open) = p.open.get(&conversation) else {
        return empty();
    };
    let keyboard = list.upgrade().is_some_and(|l| {
        let l = l.read(cx);
        l.active() == Some(position) && l.focus_handle(cx).is_focused(window)
    });
    let hovered = open
        .log
        .message_at(position)
        .is_some_and(|m| p.hovered == Some(m.id));
    let now = cx.background_executor().now();
    let (opacity, easing) = open
        .log
        .message_at(position)
        .map_or((1.0, false), |m| p.solidity(m, now));
    if easing {
        window.request_animation_frame();
    }
    let look = row::Look {
        opacity,
        toolbar: keyboard || hovered,
        thread: conversation.is_thread(),
        offline: matches!(
            screen::state(cx),
            ScreenState::Offline | ScreenState::Reconnecting
        ),
    };
    row::row(&open.log, position, &look, pane, cx.theme())
}

/// The composer's text as message blocks.
fn from_fragment(fragment: &Fragment) -> Vec<Block> {
    use kizuna_rich_text::Inline as Rich;
    use kizuna_rich_text::schema::Block as RichBlock;
    let mut blocks: Vec<Block> = Vec::new();
    for line in &fragment.lines {
        if let RichBlock::Code { lang } = &line.block {
            let text = line.plain_text();
            if let Some(Block::Code { text: t, .. }) = blocks.last_mut() {
                t.push('\n');
                t.push_str(&text);
            } else {
                blocks.push(Block::Code {
                    lang: lang.clone(),
                    text,
                });
            }
            continue;
        }
        let inlines: Vec<Inline> = line
            .inlines
            .iter()
            .map(|i| match i {
                Rich::Text { text, marks } => {
                    if marks.code {
                        Inline::Code(text.clone())
                    } else if let Some(url) = &marks.link {
                        Inline::Link {
                            text: text.clone(),
                            url: url.clone(),
                        }
                    } else if marks.bold {
                        Inline::Bold(text.clone())
                    } else {
                        Inline::Text(text.clone())
                    }
                }
                Rich::Mention(m) => mock::PEOPLE.iter().find(|p| p.id == m.id).map_or_else(
                    || Inline::Text(format!("@{}", m.label)),
                    |p| Inline::Mention(p.id),
                ),
            })
            .collect();
        blocks.push(Block::Paragraph(inlines));
    }
    // No empty lines at either end.
    let empty = |b: &Block| match b {
        Block::Paragraph(i) => i
            .iter()
            .all(|i| matches!(i, Inline::Text(t) if t.trim().is_empty())),
        Block::Code { text, .. } => text.trim().is_empty(),
    };
    while blocks.last().is_some_and(empty) {
        blocks.pop();
    }
    while blocks.first().is_some_and(empty) {
        blocks.remove(0);
    }
    blocks
}

/// Message blocks as composer text (editing).
fn to_fragment(blocks: &[Block]) -> Fragment {
    use kizuna_rich_text::schema::Block as RichBlock;
    let mut lines = Vec::new();
    for block in blocks {
        match block {
            Block::Paragraph(inlines) => {
                let mut line = Line::new(RichBlock::Paragraph);
                for i in inlines {
                    match i {
                        Inline::Text(t) => line.push_text(t, &Marks::default()),
                        Inline::Bold(t) => line.push_text(
                            t,
                            &Marks {
                                bold: true,
                                ..Marks::default()
                            },
                        ),
                        Inline::Code(t) => line.push_text(
                            t,
                            &Marks {
                                code: true,
                                ..Marks::default()
                            },
                        ),
                        Inline::Link { text, url } => line.push_text(
                            text,
                            &Marks {
                                link: Some(url.clone()),
                                ..Marks::default()
                            },
                        ),
                        Inline::Mention(id) => {
                            line.push_mention(Mention::user(*id, mock::person_by_id(id).name));
                        }
                    }
                }
                lines.push(line);
            }
            Block::Code { lang, text } => {
                for l in text.lines() {
                    let mut line = Line::new(RichBlock::Code { lang: lang.clone() });
                    line.push_text(l, &Marks::default());
                    lines.push(line);
                }
            }
        }
    }
    Fragment { lines }
}

#[cfg(test)]
mod tests;
