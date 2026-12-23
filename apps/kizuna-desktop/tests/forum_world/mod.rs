//! The forum tests' world: #ideas, a forum in "acme" with six tags, and its first page as the
//! server answers it (a pinned post by Noah, then two more), the pinned post's messages, and
//! the keys that reach the cards (`tests/forum.rs`).

#![allow(dead_code)] // each test binary uses its own part of this

use gpui::{Entity, VisualTestContext};
use kizuna_client_core::backend::{
    AccessCommand, AccessReply, Body, ChannelPermissions, EffectivePermissions, ForumCursor,
    ForumPage, ForumPost, ForumTag, ForumTagId, LastMessage, Thread,
};
use kizuna_desktop::shell::{Place, Shell};
use kizuna_session::{
    ChannelKind, ChatMessage, Command, ConversationCommand, ConversationReply, Event, History,
    MessageKind, MessagingCommand, MessagingReply, PersonId, Profile, Push, Reply, Session,
};
use kizuna_ui_kit::a11y::Snapshot;
use kizuna_ui_kit::focus;

use crate::support::world::{channel, id};
use crate::support::{NOW_MS, TestServer, poke};

pub const MINUTE: i64 = 60_000;

/// The pinned post's title (its card's roving focus is named after it).
pub const SEARCH: &str = "Search as you type";

pub fn focused(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|window, cx| focus::focused_name(window, cx).map(|n| n.to_string()))
}

/// Whether any node's name `matches`.
pub fn labelled(tree: &Snapshot, matches: impl Fn(&str) -> bool) -> bool {
    tree.root
        .walk()
        .into_iter()
        .any(|(_, n)| n.label.as_deref().is_some_and(&matches))
}

pub fn noah() -> PersonId {
    id("noah")
}

pub fn tag_id(name: &str) -> ForumTagId {
    id(&format!("tag-{name}"))
}

/// The forum's tags, in its order.
pub fn tags() -> Vec<ForumTag> {
    ["Design", "Performance", "Bug", "Docs", "Mobile", "Web"]
        .iter()
        .zip(0..)
        .map(|(name, position)| ForumTag {
            id: tag_id(name),
            channel: id("ideas"),
            name: (*name).into(),
            emoji: if *name == "Design" {
                "🎨".into()
            } else {
                String::new()
            },
            position,
        })
        .collect()
}

/// Post `name` titled `title` by Noah, last active `ago_min` minutes ago.
pub fn post(name: &str, title: &str, ago_min: i64) -> ForumPost {
    let at = NOW_MS - ago_min * MINUTE;
    ForumPost {
        thread: Thread {
            id: id(name),
            channel: id("ideas"),
            root: None,
            workspace: Some(id("acme")),
            created_by: Some(noah()),
            created_at_ms: at,
            following: false,
        },
        title: title.into(),
        tags: Vec::new(),
        pinned_at_ms: None,
        reply_count: 1,
        last_activity_ms: at,
        votes: 2,
        recent_authors: vec![noah()],
        last_message_seq: 2,
        first: Some(LastMessage {
            id: id(&format!("first-{name}")),
            author: noah(),
            text: format!("About {}", title.to_lowercase()),
            created_at_ms: at,
            unreadable: false,
        }),
    }
}

/// The first page: the pinned post, then two more, none after.
pub fn page() -> ForumPage {
    let mut pinned = post("search", SEARCH, 3);
    pinned.pinned_at_ms = Some(1);
    pinned.tags = vec![tag_id("Design"), tag_id("Performance")];
    pinned.reply_count = 23;
    pinned.votes = 41;
    ForumPage {
        posts: vec![
            pinned,
            post("dark", "Dark mode", 60),
            post("export", "Export to PDF", 180),
        ],
        tags: tags(),
        next: None::<ForumCursor>,
    }
}

/// Post `n` of a long forum, `n` minutes since it was last active.
pub fn numbered(n: i64) -> ForumPost {
    post(&format!("post{n}"), &format!("Post number {n}"), n)
}

/// A long forum's page: posts `from..to`, more after them if `more`.
pub fn page_of(range: std::ops::Range<i64>, more: bool) -> ForumPage {
    let posts: Vec<ForumPost> = range.map(numbered).collect();
    let next = posts.last().filter(|_| more).map(|last| ForumCursor {
        pinned: false,
        key: last.last_activity_ms,
        post: last.thread.id,
    });
    ForumPage {
        posts,
        tags: tags(),
        next,
    }
}

/// Every forum fetch sent, in order.
pub fn fetches(server: &TestServer) -> Vec<kizuna_session::CommandId> {
    server.all_sent(|c| {
        matches!(
            c,
            Command::Conversation(ConversationCommand::FetchForumPosts(_))
        )
    })
}

/// The server says what the person may do in #ideas: view and post, and manage it if
/// `manage`.
pub fn permissions(
    manage: bool,
    server: &TestServer,
    session: &Entity<Session>,
    cx: &mut VisualTestContext,
) {
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::Access(AccessCommand::FetchEffectivePermissions { .. })
            )
        })
        .expect("the shell asked what you may do");
    let mut allowed = vec!["view".to_owned(), "post".to_owned()];
    if manage {
        allowed.push("manage".to_owned());
    }
    let mine = EffectivePermissions {
        workspace: id("acme"),
        owner: false,
        my_position: 1,
        capabilities: Vec::new(),
        denied: Vec::new(),
        channels: vec![ChannelPermissions {
            channel: id("ideas"),
            allowed,
            denied: Vec::new(),
        }],
    };
    let reply = Reply::Access(AccessReply::Permissions(mine));
    server.say(Event::Reply(asked, Ok(reply)));
    poke(session, cx);
}

/// Who Noah is; #ideas, a forum, made in "acme".
pub fn forum(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    server.say(Event::Pushed(Push::ProfileUpdated(Profile::new(
        noah(),
        "noah",
        "Noah Williams",
    ))));
    let mut ideas = channel("acme", "ideas", 2);
    ideas.kind = ChannelKind::Forum;
    server.say(Event::Pushed(Push::ChannelCreated(ideas)));
    poke(session, cx);
}

/// Opens #ideas (its grid shows and asks for its first page). Takes no snapshot.
pub fn open_ideas(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let nav = shell.read_with(cx, |s, _| s.nav().clone());
    nav.update(cx, |n, cx| n.open(Place::Channel(id("ideas")), cx));
    cx.run_until_parked();
}

/// The last forum fetch, if one went.
pub fn fetch(server: &TestServer) -> Option<kizuna_session::CommandId> {
    server.sent(|c| {
        matches!(
            c,
            Command::Conversation(ConversationCommand::FetchForumPosts(_))
        )
    })
}

/// The server answers the last forum fetch with `page`.
pub fn answer(
    server: &TestServer,
    session: &Entity<Session>,
    page: ForumPage,
    cx: &mut VisualTestContext,
) {
    let asked = fetch(server).expect("the forum asked for its posts");
    server.say(Event::Reply(
        asked,
        Ok(Reply::Conversation(ConversationReply::ForumPosts(page))),
    ));
    poke(session, cx);
}

/// The pinned post's messages, when its panel asked for them: Noah's first, then a reply.
pub fn answer_post(server: &TestServer, session: &Entity<Session>, cx: &mut VisualTestContext) {
    let asked = server
        .sent(|c| {
            matches!(
                c,
                Command::Messaging(MessagingCommand::FetchHistory { channel, .. })
                    if *channel == id("search")
            )
        })
        .expect("the post asked for its messages");
    let message = |name: &str, seq: u64, words: &str, ago: i64| {
        let kind = MessageKind::Text(Body::plain(words));
        ChatMessage::new(
            id("search"),
            id(name),
            seq,
            noah(),
            kind,
            NOW_MS - ago * MINUTE,
        )
    };
    let history = History {
        messages: vec![
            message("first-search", 1, "About search as you type", 30),
            message("r1", 2, "Results as each letter goes in.", 3),
        ],
        more_before: false,
        more_after: false,
        last_seq: 2,
        quoted: Vec::new(),
        threads: Vec::new(),
        saved: Vec::new(),
        followed: Vec::new(),
    };
    server.say(Event::Reply(
        asked,
        Ok(Reply::Messaging(MessagingReply::History(history))),
    ));
    poke(session, cx);
}

/// F6 to the main pane, then Tab until `name` has focus.
pub fn tab_to(name: &str, cx: &mut VisualTestContext) {
    for _ in 0..30 {
        if focused(cx).as_deref() == Some(name) {
            return;
        }
        cx.simulate_keystrokes("tab");
        cx.run_until_parked();
    }
    panic!("Tab never reached {name}: {:?}", focused(cx));
}

/// F6 until the main pane holds focus.
pub fn to_main(shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    for _ in 0..4 {
        if crate::support::world::region(shell, cx) == Some("main") {
            return;
        }
        cx.simulate_keystrokes("f6");
        cx.run_until_parked();
    }
    panic!("F6 never reached the main pane");
}

/// F6 to the main pane, Tab to New post and Enter: the new post's panel (focus on Title).
pub fn open_new_post(
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
) -> Entity<kizuna_feature_forum::NewPostPanel> {
    to_main(shell, cx);
    tab_to("button:New post", cx);
    crate::support::activate(cx, "enter");
    shell
        .read_with(cx, |s, _| s.new_post_panel().cloned())
        .expect("the new post shows")
}

/// The new post's composer (S5's): focused, `words` typed, Enter.
pub fn write_and_send(
    panel: &Entity<kizuna_feature_forum::NewPostPanel>,
    words: &str,
    cx: &mut VisualTestContext,
) {
    let composer = panel
        .read_with(cx, |p, cx| {
            kizuna_desktop::shell::composer_of(p.composer(), cx)
        })
        .expect("S5's composer");
    composer.update_in(cx, |c, window, cx| c.focus(window, cx));
    cx.run_until_parked();
    cx.simulate_input(words);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

/// The last message sent to #ideas, if one went.
pub fn post_sent(server: &TestServer) -> Option<kizuna_session::CommandId> {
    server.sent(|c| {
        matches!(
            c,
            Command::Messaging(MessagingCommand::SendMessage { channel, .. })
                if *channel == id("ideas")
        )
    })
}

/// The server answers the post sent as `asked`: made (its first message in its own thread's
/// channel), or refused with `why`.
pub fn answer_post_sent(
    server: &TestServer,
    session: &Entity<Session>,
    asked: kizuna_session::CommandId,
    refused: Option<&str>,
    cx: &mut VisualTestContext,
) {
    let reply = match refused {
        None => Ok(Reply::Messaging(MessagingReply::MessageSent {
            id: id("first-new"),
            seq: 1,
            created_at_ms: NOW_MS,
            channel: id("new-post"),
            next_post_at_ms: None,
        })),
        Some(why) => Err(kizuna_client_core::backend::ApiError::new(
            kizuna_client_core::backend::ErrorCode::Forbidden,
            why,
        )
        .into()),
    };
    server.say(Event::Reply(asked, reply));
    poke(session, cx);
}

/// The query the last forum fetch asked.
pub fn asked(server: &TestServer) -> kizuna_client_core::backend::ForumQuery {
    let sent = fetch(server).and_then(|id| server.command(id));
    match sent {
        Some(Command::Conversation(ConversationCommand::FetchForumPosts(query))) => query,
        other => panic!("no forum fetch went: {other:?}"),
    }
}

/// A window on #ideas with its first page answered.
pub fn ideas_window(
    cx: &mut gpui::TestAppContext,
) -> (
    Entity<Shell>,
    TestServer,
    Entity<Session>,
    &mut VisualTestContext,
) {
    ideas_window_on(page(), cx)
}

/// A window on #ideas with `first` as its first page.
pub fn ideas_window_on(
    first: ForumPage,
    cx: &mut gpui::TestAppContext,
) -> (
    Entity<Shell>,
    TestServer,
    Entity<Session>,
    &mut VisualTestContext,
) {
    let (view, server, session, cx) = crate::support::world::shell_window(cx);
    cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(1200.0)));
    forum(&server, &session, cx);
    let shell = crate::support::world::shell(&view, cx);
    open_ideas(&shell, cx);
    answer(&server, &session, first, cx);
    (shell, server, session, cx)
}
