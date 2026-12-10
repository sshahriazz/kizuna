//! Sending beyond a plain message (C22): DMs, replies with their quote,
//! thread replies and their copies, forum posts, slow mode and held words,
//! as the server answers them.

use std::time::Duration;

use kizuna_contract_conversation::forums;

use super::conversation::theirs;
use super::*;
use crate::backend::messaging::limits;
use crate::backend::{ForumQuery, HeldQuery, MessageId, NewPost, Push, SendOptions, messages};
use crate::mock::{ME_ID, person_id};
use crate::time::Moment;

/// A mock and its clock: each command a second after the last (under the
/// send limit), answered a round trip later.
pub(super) struct Run {
    pub(super) b: MockBackend,
    t: Moment,
}

impl Run {
    pub(super) fn new() -> Self {
        Self {
            b: MockBackend::connected(),
            t: Moment::ZERO,
        }
    }

    /// Moves the clock on by `by`.
    pub(super) fn wait(&mut self, by: Duration) {
        self.t += by;
    }

    /// `command`'s answer and what was pushed with it.
    pub(super) fn go(
        &mut self,
        command: impl Into<Command>,
    ) -> (Result<Reply, BackendError>, Vec<Push>) {
        self.t += Duration::from_secs(1);
        let id = self.b.send(command.into(), self.t);
        let mut reply = None;
        let mut pushes = Vec::new();
        for event in answered(self.b.poll(self.t + BASE_RTT)) {
            match event {
                Event::Reply(got, result) if got == id => reply = Some(result),
                Event::Pushed(push) => pushes.push(push),
                _ => {}
            }
        }
        (reply.expect("an answer"), pushes)
    }

    /// `command`'s messaging answer (a failed test otherwise).
    pub(super) fn ok(&mut self, command: impl Into<Command>) -> MessagingReply {
        match self.go(command).0 {
            Ok(Reply::Messaging(reply)) => reply,
            other => panic!("an answer, got {other:?}"),
        }
    }

    /// The channel named `name` of `workspace`.
    pub(super) fn channel(&mut self, workspace: WorkspaceId, name: &str) -> ChannelId {
        fetch(&mut self.b, workspace)
            .channel_named(name)
            .map(|c| c.id)
            .expect("the channel")
    }
}

pub(super) fn send(channel: ChannelId, text: &str, options: SendOptions) -> MessagingCommand {
    MessagingCommand::SendMessage {
        channel,
        text: text.into(),
        options,
    }
}

pub(super) fn subscribe(channels: Vec<ChannelId>) -> MessagingCommand {
    MessagingCommand::SubscribeChannels { channels }
}

/// A send's message, seq and channel.
pub(super) fn sent(reply: MessagingReply) -> (MessageId, u64, ChannelId) {
    match reply {
        MessagingReply::MessageSent {
            id, seq, channel, ..
        } => (id, seq, channel),
        other => panic!("sent, got {other:?}"),
    }
}

fn messaging(result: Result<Reply, BackendError>) -> MessagingReply {
    match result {
        Ok(Reply::Messaging(reply)) => reply,
        other => panic!("a messaging answer, got {other:?}"),
    }
}

fn new_post(title: &str) -> SendOptions {
    SendOptions {
        new_post: Some(NewPost {
            title: title.into(),
            tags: Vec::new(),
        }),
        ..SendOptions::default()
    }
}

/// Slows `channel` of someone else's `workspace` (their Admins would).
fn slow(b: &mut MockBackend, workspace: WorkspaceId, channel: ChannelId, seconds: u32) {
    let structure = b.channels.get_mut(&workspace).expect("its channels");
    for (c, _) in &mut structure.channels {
        if c.id == channel {
            c.slowmode_seconds = seconds;
        }
    }
}

/// Slice 7.2: a reply's original must be in the channel and comes with
/// it; a DM takes sends as a channel does and starts empty.
#[test]
fn replies_quote_their_original_and_dms_take_sends() {
    let mut r = Run::new();
    let mine = make(&mut r.b, "Acme", WorkspaceKind::Team);
    theirs(&mut r.b, &mine, 2, 3);
    let general = r.channel(mine.id, "general");
    r.ok(subscribe(vec![general]));
    let (first, _, _) = sent(r.ok(say(general, "Lunch?")));
    assert_eq!(
        r.go(send(general, "Yes", SendOptions::reply_to(foreign_id(3))))
            .0,
        refused(ErrorCode::NotFound, messages::NO_SUCH_MESSAGE)
    );
    let (got, pushes) = r.go(send(general, "Yes", SendOptions::reply_to(first)));
    let (reply, seq, at) = sent(messaging(got));
    assert_eq!(at, general);
    let [
        Push::MessagePosted(m, Some(quoted)),
        Push::ChannelHeadAdvanced(head),
    ] = pushes.as_slice()
    else {
        panic!("the reply with its original: {pushes:?}")
    };
    assert_eq!(
        (m.id, m.reply_to, quoted.id, quoted.text()),
        (reply, Some(first), first, Some("Lunch?"))
    );
    assert_eq!((head.last_message_seq, head.pin_count), (seq, 0));

    let Ok(Reply::Conversation(ConversationReply::Dm(dm))) = r
        .go(ConversationCommand::OpenDm {
            people: vec![person_id("mei")],
        })
        .0
    else {
        panic!("a DM")
    };
    r.ok(subscribe(vec![general, dm.channel]));
    let (got, pushes) = r.go(say(dm.channel, "Hi Mei"));
    let (id, seq, at) = sent(messaging(got));
    assert_eq!((seq, at), (1, dm.channel), "a new DM starts empty");
    assert!(
        matches!(
            pushes.as_slice(),
            [Push::MessagePosted(m, None), Push::ChannelHeadAdvanced(h)]
                if m.id == id && m.author_id == ME_ID && h.workspace_id.is_none()
        ),
        "{pushes:?}"
    );
    let Ok(Reply::Conversation(ConversationReply::Dms(page))) = r
        .go(ConversationCommand::FetchDms(
            crate::backend::DmQuery::default(),
        ))
        .0
    else {
        panic!("DMs")
    };
    let last = page.dms.first().and_then(|d| d.last_message.as_ref());
    assert_eq!(last.map(|m| m.text.as_str()), Some("Hi Mei"));
}

/// Slice 9.3: a reply in a thread moves its summary on, and may go to
/// the channel too, marked as from the thread.
#[test]
fn thread_replies_move_the_summary_and_may_go_to_the_channel() {
    let mut r = Run::new();
    let mine = make(&mut r.b, "Acme", WorkspaceKind::Team);
    let general = r.channel(mine.id, "general");
    r.ok(subscribe(vec![general]));
    let (root, root_seq, _) = sent(r.ok(say(general, "Plans?")));
    let (got, pushes) = r.go(ConversationCommand::CreateThread {
        channel: general,
        message: root,
    });
    let Ok(Reply::Conversation(ConversationReply::Thread(thread))) = got else {
        panic!("a thread: {got:?}")
    };
    assert!(
        matches!(
            pushes.as_slice(),
            [Push::ThreadStarted(s)]
                if s.message == root && s.thread == thread.id && s.seq == root_seq + 1
        ),
        "{pushes:?}"
    );

    let (got, pushes) = r.go(say(thread.id, "Friday"));
    let (_, seq, at) = sent(messaging(got));
    assert_eq!((seq, at), (1, thread.id));
    let [Push::ChannelHeadAdvanced(_), Push::ThreadUpdated(summary)] = pushes.as_slice() else {
        panic!("the thread's head and summary: {pushes:?}")
    };
    assert_eq!(
        (
            summary.root,
            summary.reply_count,
            summary.recent_authors.as_slice()
        ),
        (root, 1, [ME_ID].as_slice())
    );

    let also = SendOptions {
        also_to_channel: true,
        ..SendOptions::default()
    };
    let (_, pushes) = r.go(send(thread.id, "Or Monday", also));
    let copy = pushes.iter().find_map(|p| match p {
        Push::MessagePosted(m, _) if m.channel_id == general => Some(m),
        _ => None,
    });
    assert_eq!(
        copy.map(|m| (m.text(), m.from_thread)),
        Some((Some("Or Monday"), Some(thread.id))),
        "{pushes:?}"
    );
}

/// Slice 9.5: a forum takes a new post's first message only; the post
/// starts with it and the forum hears of it.
#[test]
fn a_forum_takes_new_posts_started_by_their_first_message() {
    let mut r = Run::new();
    let mine = make(&mut r.b, "Acme", WorkspaceKind::Team);
    let general = r.channel(mine.id, "general");
    let Ok(Reply::Conversation(ConversationReply::ChannelCreated(forum))) = r
        .go(with(mine.id, "ideas", ChannelKind::Forum, false, ""))
        .0
    else {
        panic!("a forum")
    };
    let forum = forum.id;
    r.ok(subscribe(vec![general, forum]));
    assert_eq!(
        r.go(say(forum, "Hi")).0,
        refused(ErrorCode::Invalid, forums::START_A_POST)
    );
    assert_eq!(
        r.go(send(general, "Hi", new_post("Idea"))).0,
        refused(ErrorCode::Invalid, forums::NOT_A_FORUM)
    );
    assert_eq!(
        r.go(send(forum, "Hi", new_post("  "))).0,
        refused(ErrorCode::Invalid, forums::NO_TITLE)
    );
    let (got, pushes) = r.go(send(forum, "Dark mode, please", new_post("Dark mode")));
    let (first, seq, post) = sent(messaging(got));
    assert!(post != forum && seq == 1, "the post's own channel");
    assert!(
        matches!(
            pushes.as_slice(),
            [Push::ChannelHeadAdvanced(h), Push::ForumPostCreated(p)]
                if h.channel_id == post
                    && p.thread.id == post
                    && p.first.as_ref().is_some_and(|m| m.id == first)
        ),
        "{pushes:?}"
    );
    sent(r.ok(say(post, "Agreed")));
    let Ok(Reply::Conversation(ConversationReply::ForumPosts(page))) = r
        .go(ConversationCommand::FetchForumPosts(ForumQuery::first(
            forum,
        )))
        .0
    else {
        panic!("posts")
    };
    let listed = page.posts.iter().find(|p| p.thread.id == post);
    assert_eq!(
        listed.map(|p| (p.title.as_str(), p.reply_count)),
        Some(("Dark mode", 1))
    );
}

/// Slice 10.4: in someone else's workspace slow mode makes the next send
/// wait and held words keep a message for review; the mock person's own
/// workspace (they are its Admin) does neither.
#[test]
fn slow_mode_and_held_words_apply_to_members_not_admins() {
    let mut r = Run::new();
    let mine = make(&mut r.b, "Acme", WorkspaceKind::Team);
    let club = theirs(&mut r.b, &mine, 2, 3);
    let (general, random) = (r.channel(club.id, "general"), r.channel(club.id, "random"));
    slow(&mut r.b, club.id, general, 30);
    let MessagingReply::MessageSent {
        next_post_at_ms, ..
    } = r.ok(say(general, "First"))
    else {
        panic!("sent")
    };
    assert!(next_post_at_ms.is_some());
    assert_eq!(
        r.go(say(general, "Second")).0,
        Err(BackendError::Api(
            ApiError::new(ErrorCode::RateLimited, limits::SLOWED)
                .with_retry_after(Duration::from_secs(29))
        )),
        "a second later: 29 s to go"
    );
    r.wait(Duration::from_secs(29));
    sent(r.ok(say(general, "Second")));

    let own = r.channel(mine.id, "general");
    slow(&mut r.b, mine.id, own, 30);
    for text in ["One", "Two"] {
        let MessagingReply::MessageSent {
            next_post_at_ms, ..
        } = r.ok(say(own, text))
        else {
            panic!("sent")
        };
        assert_eq!(next_post_at_ms, None, "Admins aren't slowed");
    }

    r.b.hold_words(&["spoiler"]);
    r.ok(subscribe(vec![random]));
    let (got, pushes) = r.go(say(random, "a spoiler here"));
    assert!(
        matches!(
            got,
            Ok(Reply::Messaging(MessagingReply::MessageHeld { .. }))
        ),
        "{got:?}"
    );
    assert!(pushes.is_empty(), "nobody sees it yet: {pushes:?}");
    assert_eq!(
        r.go(MessagingCommand::FetchHeldMessages(HeldQuery {
            workspace: club.id,
            after: None,
            limit: 0,
        }))
        .0,
        refused(ErrorCode::Forbidden, limits::NO_REVIEW),
        "a member doesn't review"
    );
    let Ok(Reply::Conversation(ConversationReply::ChannelCreated(forum))) = r
        .go(with(club.id, "ideas", ChannelKind::Forum, false, ""))
        .0
    else {
        panic!("a forum")
    };
    assert_eq!(
        r.go(send(forum.id, "no spoiler", new_post("Ending"))).0,
        refused(ErrorCode::Invalid, limits::BLOCKED),
        "a post can't wait for review"
    );
    sent(r.ok(say(own, "my spoiler")));
}
