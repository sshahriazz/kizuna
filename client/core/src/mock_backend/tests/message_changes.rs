//! Changes to sent messages (C22): edits with their earlier words,
//! deletes, reactions and who reacted, pins, and the resync that catches
//! up on them, as the server answers them.

use super::conversation::theirs;
use super::sending::{Run, sent, subscribe};
use super::*;
use crate::backend::messaging::limits;
use crate::backend::{
    ChannelCursor, ChannelDeltas, HistoryAnchor, MessageGone, MessageId, MessageKind, Push,
    ReactionChange, ReactionCount, ReactorsQuery, RevisionsQuery, messages,
};
use crate::mock::{ME_ID, person_id};

fn edit(channel: ChannelId, message: MessageId, text: &str) -> MessagingCommand {
    MessagingCommand::EditMessage {
        channel,
        message,
        text: text.into(),
        formatted: None,
    }
}

fn delete(channel: ChannelId, message: MessageId) -> MessagingCommand {
    MessagingCommand::DeleteMessage { channel, message }
}

fn react(add: bool, channel: ChannelId, message: MessageId, emoji: &str) -> MessagingCommand {
    let emoji = emoji.to_owned();
    if add {
        MessagingCommand::AddReaction {
            channel,
            message,
            emoji,
        }
    } else {
        MessagingCommand::RemoveReaction {
            channel,
            message,
            emoji,
        }
    }
}

fn pin(pin: bool, channel: ChannelId, message: MessageId) -> MessagingCommand {
    if pin {
        MessagingCommand::PinMessage { channel, message }
    } else {
        MessagingCommand::UnpinMessage { channel, message }
    }
}

fn revisions(channel: ChannelId, message: MessageId, before: Option<u32>) -> MessagingCommand {
    MessagingCommand::FetchRevisions(RevisionsQuery {
        channel,
        message,
        before,
        limit: 1,
    })
}

/// `channel`'s newest page.
fn latest(r: &mut Run, channel: ChannelId) -> Vec<crate::backend::ChatMessage> {
    match r.ok(MessagingCommand::FetchHistory {
        channel,
        anchor: HistoryAnchor::Latest,
        limit: 50,
    }) {
        MessagingReply::History(page) => page.messages,
        other => panic!("history, got {other:?}"),
    }
}

/// Slice 7.1: an edit keeps the words before it; a delete leaves a
/// tombstone; each takes the channel's next seq, and resync brings back
/// what changed.
#[test]
fn edits_keep_earlier_words_deletes_leave_a_tombstone_and_resync_finds_both() {
    let mut r = Run::new();
    let mine = make(&mut r.b, "Acme", WorkspaceKind::Team);
    r.b.set_history(2);
    let general = r.channel(mine.id, "general");
    r.ok(subscribe(vec![general]));
    let others = latest(&mut r, general)
        .first()
        .map(|m| (m.id, m.author_id))
        .expect("the starting history");
    assert_ne!(others.1, ME_ID);
    let (id, seq, _) = sent(r.ok(say(general, "Helo")));
    assert_eq!(seq, 3);

    let (got, pushes) = r.go(edit(general, id, "Hello"));
    assert!(
        matches!(
            got,
            Ok(Reply::Messaging(MessagingReply::Edited {
                changed: true,
                seq: 4,
                ..
            }))
        ),
        "{got:?}"
    );
    assert!(
        matches!(
            pushes.as_slice(),
            [Push::MessageEdited(m)] if m.text() == Some("Hello") && m.edited_at_ms.is_some()
        ),
        "{pushes:?}"
    );
    assert!(matches!(
        r.ok(edit(general, id, "Hello")),
        MessagingReply::Edited {
            changed: false,
            seq: 0,
            edited_at_ms: 0
        }
    ));
    r.ok(edit(general, id, "Hello!"));
    let words = |reply| match reply {
        MessagingReply::Revisions(page) => (
            page.revisions
                .iter()
                .map(|r| (r.revision, r.text.clone()))
                .collect::<Vec<_>>(),
            page.more,
        ),
        other => panic!("revisions, got {other:?}"),
    };
    assert_eq!(
        words(r.ok(revisions(general, id, None))),
        (vec![(2, Some("Hello".to_owned()))], true),
        "newest first, a page of one"
    );
    assert_eq!(
        words(r.ok(revisions(general, id, Some(2)))),
        (vec![(1, Some("Helo".to_owned()))], false)
    );
    assert_eq!(
        r.go(edit(general, others.0, "Mine now")).0,
        refused(ErrorCode::Forbidden, limits::CANNOT_EDIT)
    );
    assert_eq!(
        r.go(edit(general, foreign_id(9), "Hi")).0,
        refused(ErrorCode::NotFound, messages::NO_SUCH_MESSAGE)
    );

    let (got, pushes) = r.go(delete(general, id));
    assert_eq!(
        got,
        Ok(Reply::Messaging(MessagingReply::Deleted {
            changed: true,
            seq: 6
        }))
    );
    assert_eq!(
        pushes,
        [Push::MessageDeleted(MessageGone {
            channel: general,
            message: id
        })]
    );
    assert!(matches!(
        r.ok(delete(general, id)),
        MessagingReply::Deleted { changed: false, .. }
    ));
    assert_eq!(
        r.go(revisions(general, id, None)).0,
        refused(ErrorCode::NotFound, messages::NO_SUCH_MESSAGE),
        "its earlier words went with it"
    );
    // An Admin deletes anyone's.
    assert!(matches!(
        r.ok(delete(general, others.0)),
        MessagingReply::Deleted {
            changed: true,
            seq: 7
        }
    ));
    let page = latest(&mut r, general);
    let kinds: Vec<_> = page.iter().map(|m| (m.seq, m.kind.clone())).collect();
    assert_eq!(
        kinds.first().map(|k| &k.1),
        Some(&MessageKind::Deleted),
        "{kinds:?}"
    );
    assert_eq!(kinds.last(), Some(&(3, MessageKind::Deleted)));

    let cursor = |last_seq, open| ChannelCursor {
        channel: general,
        last_seq,
        open,
    };
    let unseen = ChannelCursor {
        channel: foreign_id(7),
        last_seq: 0,
        open: true,
    };
    let MessagingReply::Deltas(ChannelDeltas {
        channels,
        refused: hidden,
        ..
    }) = r.ok(MessagingCommand::FetchChannelDeltas {
        cursors: vec![cursor(3, true), unseen, cursor(7, true)],
    })
    else {
        panic!("deltas")
    };
    assert_eq!(hidden, [foreign_id(7)]);
    let [delta] = channels.as_slice() else {
        panic!("one channel moved on (the other is up to date): {channels:?}")
    };
    let updated: Vec<_> = delta.updated.iter().map(|m| m.id).collect();
    assert_eq!(
        (delta.head.last_seq, delta.messages.len(), updated),
        (7, 0, vec![others.0, id]),
        "no new messages; two changed"
    );
    let MessagingReply::Deltas(closed) = r.ok(MessagingCommand::FetchChannelDeltas {
        cursors: vec![cursor(3, false)],
    }) else {
        panic!("deltas")
    };
    assert!(
        closed
            .channels
            .iter()
            .all(|d| d.updated.is_empty() && d.messages.is_empty()),
        "a closed channel: its head only"
    );
}

/// Slice 7.3: a reaction counts once per person, says who reacted, and
/// is taken back.
#[test]
fn reactions_count_once_per_person_and_say_who() {
    let mut r = Run::new();
    let mine = make(&mut r.b, "Acme", WorkspaceKind::Team);
    let general = r.channel(mine.id, "general");
    r.ok(subscribe(vec![general]));
    let (id, _, _) = sent(r.ok(say(general, "Ship it")));
    assert_eq!(
        r.go(react(true, general, id, "ok")).0,
        refused(ErrorCode::Invalid, limits::NOT_AN_EMOJI)
    );
    let (got, pushes) = r.go(react(true, general, id, "👍"));
    assert!(
        matches!(
            got,
            Ok(Reply::Messaging(MessagingReply::Reacted {
                changed: true,
                count: 1,
                ..
            }))
        ),
        "{got:?}"
    );
    let change = ReactionChange {
        channel: general,
        message: id,
        emoji: "👍".into(),
        person: ME_ID,
        count: 1,
    };
    assert_eq!(pushes, [Push::ReactionAdded(change.clone())]);
    assert!(matches!(
        r.ok(react(true, general, id, "👍")),
        MessagingReply::Reacted {
            changed: false,
            seq: 0,
            count: 0
        }
    ));
    let mine_now = latest(&mut r, general);
    assert_eq!(
        mine_now.last().map(|m| m.reactions.clone()),
        Some(vec![ReactionCount {
            emoji: "👍".into(),
            count: 1,
            me: true
        }])
    );
    assert_eq!(
        r.ok(MessagingCommand::FetchReactions(ReactorsQuery {
            channel: general,
            message: id,
            emoji: "👍".into(),
            after: None,
            limit: 0,
        })),
        MessagingReply::Reactors(crate::backend::Reactors {
            people: vec![ME_ID],
            more: false
        })
    );
    let (got, pushes) = r.go(react(false, general, id, "👍"));
    assert!(matches!(
        got,
        Ok(Reply::Messaging(MessagingReply::Reacted {
            changed: true,
            count: 0,
            ..
        }))
    ));
    assert_eq!(
        pushes,
        [Push::ReactionRemoved(ReactionChange { count: 0, ..change })]
    );
    assert!(
        latest(&mut r, general)
            .iter()
            .all(|m| m.reactions.is_empty())
    );
}

/// Slice 7.5: those who manage a channel pin (anyone in a DM); a pin is
/// said in the channel and counted on its head.
#[test]
fn pins_are_counted_listed_and_said_in_the_channel() {
    let mut r = Run::new();
    let mine = make(&mut r.b, "Acme", WorkspaceKind::Team);
    let club = theirs(&mut r.b, &mine, 2, 3);
    let general = r.channel(mine.id, "general");
    r.ok(subscribe(vec![general]));
    let (id, _, _) = sent(r.ok(say(general, "The plan")));
    let (got, pushes) = r.go(pin(true, general, id));
    let Ok(Reply::Messaging(MessagingReply::Pinned {
        changed: true,
        seq,
        pin_count: 1,
    })) = got
    else {
        panic!("pinned: {got:?}")
    };
    let [
        Push::MessagePinned(change),
        Push::MessagePosted(said, None),
        Push::ChannelHeadAdvanced(head),
    ] = pushes.as_slice()
    else {
        panic!("the pin, its message and the head: {pushes:?}")
    };
    assert_eq!(
        (change.seq, change.pin_count, change.person),
        (seq, 1, ME_ID)
    );
    assert_eq!(said.kind, MessageKind::Pinned { message: id });
    assert_eq!((head.pin_count, head.last_message_seq), (1, said.seq));
    assert!(matches!(
        r.ok(pin(true, general, id)),
        MessagingReply::Pinned {
            changed: false,
            seq: 0,
            pin_count: 0
        }
    ));
    let MessagingReply::Pins(pins) = r.ok(MessagingCommand::FetchPins { channel: general }) else {
        panic!("pins")
    };
    assert_eq!(
        pins.iter()
            .map(|p| (p.message.id, p.message.pinned, p.pinned_by))
            .collect::<Vec<_>>(),
        [(id, true, Some(ME_ID))]
    );
    let (got, pushes) = r.go(pin(false, general, id));
    assert!(matches!(
        got,
        Ok(Reply::Messaging(MessagingReply::Pinned {
            changed: true,
            pin_count: 0,
            ..
        }))
    ));
    assert!(matches!(pushes.as_slice(), [Push::MessageUnpinned(c)] if c.pin_count == 0));

    let theirs_general = r.channel(club.id, "general");
    let (theirs_id, _, _) = sent(r.ok(say(theirs_general, "Mine")));
    assert_eq!(
        r.go(pin(true, theirs_general, theirs_id)).0,
        refused(ErrorCode::Forbidden, limits::CANNOT_PIN),
        "a member doesn't pin"
    );
    let Ok(Reply::Conversation(ConversationReply::Dm(dm))) = r
        .go(ConversationCommand::OpenDm {
            people: vec![person_id("mei")],
        })
        .0
    else {
        panic!("a DM")
    };
    let (in_dm, _, _) = sent(r.ok(say(dm.channel, "Address")));
    assert!(matches!(
        r.ok(pin(true, dm.channel, in_dm)),
        MessagingReply::Pinned {
            changed: true,
            pin_count: 1,
            ..
        }
    ));
}
