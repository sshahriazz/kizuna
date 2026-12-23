//! #general open in the main pane with a message of Aiko's and one of yours, and its composer:
//! what the composer's own tests start from, and what they ask of it.

#![allow(dead_code)]

pub mod drafts;

use gpui::{Bounds, Entity, Pixels, TestAppContext, VisualTestContext, px, size};
use kizuna_client_core::backend::media::{FileState, MediaFile, UploadTicket, upload_path};
use kizuna_client_core::backend::{ApiError, Body, ErrorCode, MediaCommand, MediaReply};
use kizuna_client_engine::MediaIntent;
use kizuna_client_view::composer::Mode;
use kizuna_desktop::shell::{Place, Shell};
use kizuna_feature_composer::ComposerView;
use kizuna_session::{
    Channel, ChatMessage, Command, CommandId, Event, History, IdentityCommand, IdentityReply,
    Intent, MessageKind, MessagingCommand, MessagingReply, PersonId, Profile, Push, Reply, Session,
    Status,
};

use crate::support::world::{channel, connected, id, shell, shell_window};
use crate::support::{NOW_MS, TestServer, poke, snapshot};

const MINUTE: i64 = 60_000;

/// Ada, the signed-in person (`support::signed_in`).
pub fn ada() -> PersonId {
    "00000000-0000-7000-8000-000000000001".parse().unwrap()
}

/// Message `name`, number `seq` of #general, by `author`.
pub fn said(name: &str, seq: u64, author: PersonId, words: &str) -> ChatMessage {
    let minutes = i64::try_from(seq).unwrap() * MINUTE;
    let kind = MessageKind::Text(Body::plain(words));
    let at = NOW_MS - 10 * MINUTE + minutes;
    ChatMessage::new(id("general"), id(name), seq, author, kind, at)
}

/// Aiko asks (`m1`), you answer (`m2`).
pub fn messages() -> Vec<ChatMessage> {
    vec![
        said("m1", 1, id("aiko"), "Is the build green?"),
        said("m2", 2, ada(), "First words"),
    ]
}

/// What a test talks to.
pub struct Desk {
    pub server: TestServer,
    pub session: Entity<Session>,
    pub shell: Entity<Shell>,
    pub composer: Entity<ComposerView>,
}

/// [`open_with`] the two messages of [`messages`].
pub fn open(cx: &mut TestAppContext) -> (Desk, &mut VisualTestContext) {
    open_with(messages(), cx)
}

/// #general open with `messages`, the field focused.
pub fn open_with(
    messages: Vec<ChatMessage>,
    cx: &mut TestAppContext,
) -> (Desk, &mut VisualTestContext) {
    let (view, server, session, cx) = shell_window(cx);
    cx.simulate_resize(size(px(1600.0), px(1000.0)));
    let shell = shell(&view, cx);
    let composer = shell.read_with(cx, |s, _| s.composer().clone());
    let desk = Desk {
        server,
        session,
        shell,
        composer,
    };
    let last_seq = messages.last().map_or(0, |m| m.seq);
    let history = History {
        last_seq,
        messages,
        more_before: false,
        more_after: false,
        quoted: Vec::new(),
        threads: Vec::new(),
        saved: Vec::new(),
        followed: Vec::new(),
    };
    let page = |c: &Command| {
        matches!(c, Command::Messaging(MessagingCommand::FetchHistory { channel, .. })
            if *channel == id("general"))
    };
    desk.answer(page, MessagingReply::History(history), cx);
    let people =
        |c: &Command| matches!(c, Command::Identity(IdentityCommand::FetchProfiles { .. }));
    if desk.server.sent(people).is_some() {
        let profiles = vec![
            Profile::new(ada(), "ada", "Ada"),
            Profile::new(id("aiko"), "aiko", "Aiko Tanaka"),
        ];
        desk.answer(people, IdentityReply::Profiles(profiles), cx);
    }
    desk.focus(cx);
    (desk, cx)
}

impl Desk {
    /// The server answers the last command `which` picks.
    pub fn answer(
        &self,
        which: impl Fn(&Command) -> bool,
        reply: impl Into<Reply>,
        cx: &mut VisualTestContext,
    ) {
        let asked = self.server.sent(which).expect("the command went");
        self.say(Event::Reply(asked, Ok(reply.into())), cx);
    }

    /// What the server says, taken in.
    pub fn say(&self, event: Event, cx: &mut VisualTestContext) {
        self.server.say(event);
        poke(&self.session, cx);
    }

    pub fn push(&self, push: Push, cx: &mut VisualTestContext) {
        self.say(Event::Pushed(push), cx);
    }

    pub fn offline(&self, cx: &mut VisualTestContext) {
        self.say(Event::Status(Status::Offline), cx);
    }

    /// The connection is back.
    pub fn online(&self, cx: &mut VisualTestContext) {
        self.say(Event::Status(connected(10)), cx);
    }

    /// #general, changed by `change`, as the server lists it now.
    pub fn general(&self, change: impl FnOnce(&mut Channel), cx: &mut VisualTestContext) {
        let mut general = channel("acme", "general", 0);
        change(&mut general);
        self.push(Push::ChannelJoined(general), cx);
    }

    pub fn focus(&self, cx: &mut VisualTestContext) {
        self.composer
            .update_in(cx, |c, window, cx| c.focus(window, cx));
        cx.run_until_parked();
    }

    /// Whether the field has the keys.
    pub fn focused(&self, cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| {
            let field = self.composer.read(cx).focus_handle(cx);
            field.is_focused(window)
        })
    }

    pub fn go(&self, channel: &str, cx: &mut VisualTestContext) {
        let nav = self.shell.read_with(cx, |s, _| s.nav().clone());
        nav.update(cx, |n, cx| n.open(Place::Channel(id(channel)), cx));
        cx.run_until_parked();
    }

    /// The field's words.
    pub fn words(&self, cx: &mut VisualTestContext) -> String {
        self.composer
            .read_with(cx, |c, cx| c.editor().read(cx).editor().plain_text())
    }

    pub fn mode(&self, cx: &mut VisualTestContext) -> Mode {
        self.composer.read_with(cx, |c, _| c.mode())
    }

    /// The open list's options, the highlighted one marked `>`.
    pub fn options(&self, cx: &mut VisualTestContext) -> Vec<String> {
        self.composer
            .read_with(cx, |c, cx| c.editor().read(cx).popup_options())
    }

    /// The commands sent that `which` picks, whole.
    pub fn commands(&self, which: impl Fn(&Command) -> bool) -> Vec<Command> {
        let ids: Vec<CommandId> = self.server.all_sent(which);
        ids.into_iter()
            .filter_map(|id| self.server.command(id))
            .collect()
    }

    /// The messages sent.
    pub fn sends(&self) -> Vec<Command> {
        self.commands(is_send)
    }

    /// The files in #general's tray that began, by name, in order.
    pub fn files(&self, cx: &mut VisualTestContext) -> Vec<String> {
        self.session.read_with(cx, |s, _| {
            let files = s.uploads().in_channel(id("general"));
            files.map(|u| u.filename.clone()).collect()
        })
    }

    /// Every file begun is let begin by the server, and its bytes go (as the session's sender
    /// reports it).
    pub fn uploaded(&self, cx: &mut VisualTestContext) {
        self.tickets(cx);
        let going: Vec<_> = self.session.read_with(cx, |s, _| {
            let files = s.uploads().in_channel(id("general"));
            files
                .map(|u| (u.id, u.filename.clone()))
                .collect::<Vec<_>>()
        });
        for (upload, name) in going {
            let done = MediaIntent::UploadFinished {
                upload,
                result: Ok(file(&name)),
            };
            self.session.update(cx, |s, cx| {
                s.handle(Intent::Media(done), cx);
            });
        }
        cx.run_until_parked();
        // Their previews are refused: each file goes without.
        for asked in self.server.all_sent(is_preview) {
            let no = ApiError::new(ErrorCode::Forbidden, "No.");
            self.say(Event::Reply(asked, Err(no.into())), cx);
        }
    }

    /// The server lets every file asked about begin.
    pub fn tickets(&self, cx: &mut VisualTestContext) {
        for asked in self.server.all_sent(is_begin) {
            let Some(Command::Media(MediaCommand::BeginUpload { filename, .. })) =
                self.server.command(asked)
            else {
                continue;
            };
            let file = id(&filename);
            let ticket = UploadTicket {
                file,
                path: upload_path(file),
                token: "secret".into(),
                expires_at_ms: i64::MAX,
            };
            let begun = Reply::Media(MediaReply::UploadBegun(ticket));
            self.say(Event::Reply(asked, Ok(begun)), cx);
        }
    }

    /// Whether the screen says `words` anywhere a screen reader reads.
    pub fn reads(&self, words: &str, cx: &mut VisualTestContext) -> bool {
        let tree = snapshot(cx);
        let nodes = tree.root.walk().into_iter();
        nodes
            .filter_map(|(_, n)| n.label.as_deref())
            .any(|l| l.contains(words))
    }
}

pub fn is_send(c: &Command) -> bool {
    matches!(c, Command::Messaging(MessagingCommand::SendMessage { .. }))
}

pub fn is_begin(c: &Command) -> bool {
    matches!(c, Command::Media(MediaCommand::BeginUpload { .. }))
}

pub fn is_preview(c: &Command) -> bool {
    matches!(c, Command::Media(MediaCommand::BeginPreview(_)))
}

pub fn is_edit(c: &Command) -> bool {
    matches!(c, Command::Messaging(MessagingCommand::EditMessage { .. }))
}

/// `filename` as the server keeps it.
pub fn file(filename: &str) -> MediaFile {
    MediaFile {
        id: id(filename),
        channel: Some(id("general")),
        state: FileState::Ready,
        filename: filename.into(),
        content_type: "application/pdf".into(),
        size_bytes: 9,
        width: 0,
        height: 0,
        duration_ms: 0,
        blurhash: String::new(),
        preview: None,
        preview_of: None,
        picture: None,
    }
}

/// Where what `selector` names was drawn, in window coordinates.
pub fn place(selector: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} isn't drawn"))
}
