//! A message's whole shape, sends with options, edits, reactions and pins
//! in and out of the wire (C22).

use kizuna_client_core::backend::{
    ChatMessage, LinkCard, MessageGone, MessageKind, MessageRevision, MessagingCommand,
    MessagingReply, NewPost, Pin, PinChange, ReactionChange, ReactionCount, Reactors,
    ReactorsQuery, Revisions, RevisionsQuery, SendOptions,
};
use kizuna_contract_envelope::Message as _;
use kizuna_contract_messaging::{self as messaging, edits, link_cards, pins, reactions};

use super::*;

pub(super) const GENERAL: [u8; 16] = [1; 16];
pub(super) const MESSAGE: [u8; 16] = [3; 16];
pub(super) const OTHER: [u8; 16] = [4; 16];
pub(super) const THREAD: [u8; 16] = [6; 16];
pub(super) const ADA: [u8; 16] = [9; 16];

pub(super) fn said(seq: u64) -> messaging::ChatMessage {
    messaging::ChatMessage {
        channel_id: GENERAL.to_vec(),
        id: MESSAGE.to_vec(),
        seq,
        author_id: ADA.to_vec(),
        kind: messaging::MessageKind::Default.into(),
        body: Some(messaging::Body {
            text: "hi".into(),
            rich: None,
        }),
        created_at_ms: 1_700,
        ..messaging::ChatMessage::default()
    }
}

pub(super) fn kept(seq: u64) -> ChatMessage {
    ChatMessage::new(
        id(&GENERAL),
        id(&MESSAGE),
        seq,
        id(&ADA),
        MessageKind::Text("hi".into()),
        1_700,
    )
}

pub(super) fn cmd(command: MessagingCommand) -> Command {
    Command::Messaging(command)
}

#[test]
fn a_message_carries_its_reply_mentions_reactions_thread_and_cards() {
    let wire_message = messaging::ChatMessage {
        kind: messaging::MessageKind::Reply.into(),
        reply_to_id: OTHER.to_vec(),
        mention_user_ids: vec![ADA.to_vec()],
        mention_here: true,
        reactions: vec![messaging::ReactionCount {
            emoji: "👍".into(),
            count: 2,
            me: true,
        }],
        edited_at_ms: 1_800,
        thread_id: THREAD.to_vec(),
        pinned: true,
        link_cards: vec![link_cards::LinkCard {
            url: "https://kizuna.example".into(),
            site: "Kizuna".into(),
            title: "Home".into(),
            description: String::new(),
        }],
        ..said(7)
    };
    let mut expected = kept(7);
    expected.reply_to = Some(id(&OTHER));
    expected.mentions.people = vec![id(&ADA)];
    expected.mentions.here = true;
    expected.reactions = vec![ReactionCount {
        emoji: "👍".into(),
        count: 2,
        me: true,
    }];
    expected.edited_at_ms = Some(1_800);
    expected.thread = Some(id(&THREAD));
    expected.pinned = true;
    expected.link_cards = vec![LinkCard {
        url: "https://kizuna.example".into(),
        site: "Kizuna".into(),
        title: "Home".into(),
        description: String::new(),
    }];
    let quoted = messaging::ChatMessage {
        id: OTHER.to_vec(),
        ..said(5)
    };
    let mut original = kept(5);
    original.id = id(&OTHER);
    let posted = messaging::MessagePosted {
        message: Some(wire_message),
        quoted: Some(quoted),
    };
    assert_eq!(
        pushed(messaging::MESSAGE_POSTED, &posted.encode_to_vec()),
        Some(Push::MessagePosted(
            Box::new(expected),
            Some(Box::new(original))
        ))
    );
    // A tombstone, and "pinned a message".
    let gone = messaging::ChatMessage {
        deleted: true,
        body: None,
        ..said(8)
    };
    let pinned = messaging::ChatMessage {
        kind: messaging::MessageKind::System.into(),
        body: None,
        system: Some(messaging::SystemEvent {
            event: Some(messaging::system_event::Event::Pinned(
                messaging::SystemPinned {
                    message_id: OTHER.to_vec(),
                },
            )),
        }),
        ..said(9)
    };
    let post = |m| messaging::MessagePosted {
        message: Some(m),
        quoted: None,
    };
    assert!(matches!(
        pushed(messaging::MESSAGE_POSTED, &post(gone).encode_to_vec()),
        Some(Push::MessagePosted(m, None)) if m.kind == MessageKind::Deleted
    ));
    assert!(matches!(
        pushed(messaging::MESSAGE_POSTED, &post(pinned).encode_to_vec()),
        Some(Push::MessagePosted(m, None))
            if m.kind == MessageKind::Pinned { message: id(&OTHER) }
    ));
}

#[test]
fn a_send_carries_a_reply_a_thread_copy_or_a_post_and_may_be_held() {
    let send = cmd(MessagingCommand::SendMessage {
        channel: id(&GENERAL),
        text: "hi".into(),
        options: SendOptions {
            reply_to: Some(id(&OTHER)),
            also_to_channel: true,
            new_post: Some(NewPost {
                title: "Plans".into(),
                tags: vec![id(&THREAD)],
            }),
            files: Vec::new(),
            formatted: None,
        },
    });
    let asked: messaging::SendMessage = sent(&send, messaging::SEND_MESSAGE);
    assert_eq!(asked.reply_to_id, OTHER);
    assert!(asked.also_to_channel);
    assert!(asked.attachment_ids.is_empty(), "no files");
    assert_eq!(
        asked.new_post,
        Some(messaging::NewForumPost {
            title: "Plans".into(),
            tag_ids: vec![THREAD.to_vec()],
        })
    );
    // A new post: where it went, and slow mode's next time.
    let post = messaging::MessageSent {
        id: MESSAGE.to_vec(),
        seq: 1,
        created_at_ms: 1_700,
        channel_id: THREAD.to_vec(),
        next_post_at_ms: 31_700,
        held: false,
    };
    assert_eq!(
        result(&send, yes(messaging::MESSAGE_SENT_TYPE, &post)),
        Ok(Reply::Messaging(MessagingReply::MessageSent {
            id: id(&MESSAGE),
            seq: 1,
            created_at_ms: 1_700,
            channel: id(&THREAD),
            next_post_at_ms: Some(31_700),
        }))
    );
    let held = messaging::MessageSent {
        seq: 0,
        held: true,
        ..post
    };
    assert_eq!(
        result(&send, yes(messaging::MESSAGE_SENT_TYPE, &held)),
        Ok(Reply::Messaging(MessagingReply::MessageHeld {
            id: id(&MESSAGE),
            created_at_ms: 1_700,
        }))
    );
}

#[test]
fn edits_deletes_and_earlier_words() {
    let edit = cmd(MessagingCommand::EditMessage {
        channel: id(&GENERAL),
        message: id(&MESSAGE),
        text: "hello".into(),
        formatted: None,
    });
    let asked: messaging::EditMessage = sent(&edit, edits::EDIT_MESSAGE);
    assert_eq!(asked.body.map(|b| b.text).as_deref(), Some("hello"));
    let done = messaging::Edited {
        changed: true,
        seq: 12,
        edited_at_ms: 1_900,
    };
    assert_eq!(
        result(&edit, yes(edits::EDITED_TYPE, &done)),
        Ok(Reply::Messaging(MessagingReply::Edited {
            changed: true,
            seq: 12,
            edited_at_ms: 1_900,
        }))
    );
    let delete = cmd(MessagingCommand::DeleteMessage {
        channel: id(&GENERAL),
        message: id(&MESSAGE),
    });
    let _: messaging::DeleteMessage = sent(&delete, edits::DELETE_MESSAGE);
    let gone = messaging::Deleted {
        changed: false,
        seq: 13,
    };
    assert_eq!(
        result(&delete, yes(edits::DELETED_TYPE, &gone)),
        Ok(Reply::Messaging(MessagingReply::Deleted {
            changed: false,
            seq: 13,
        }))
    );
    let earlier = cmd(MessagingCommand::FetchRevisions(RevisionsQuery {
        channel: id(&GENERAL),
        message: id(&MESSAGE),
        before: Some(3),
        limit: 0,
    }));
    let asked: messaging::FetchRevisions = sent(&earlier, edits::FETCH_REVISIONS);
    assert_eq!(asked.before_revision, 3);
    let page = messaging::Revisions {
        revisions: vec![
            messaging::Revision {
                revision: 2,
                body: Some(messaging::Body {
                    text: "helo".into(),
                    rich: None,
                }),
                replaced_at_ms: 1_850,
                unreadable: false,
            },
            messaging::Revision {
                revision: 1,
                body: None,
                replaced_at_ms: 1_800,
                unreadable: true,
            },
        ],
        more: false,
    };
    assert_eq!(
        result(&earlier, yes(edits::REVISIONS_TYPE, &page)),
        Ok(Reply::Messaging(MessagingReply::Revisions(Revisions {
            revisions: vec![
                MessageRevision {
                    revision: 2,
                    text: Some("helo".into()),
                    replaced_at_ms: 1_850,
                },
                MessageRevision {
                    revision: 1,
                    text: None,
                    replaced_at_ms: 1_800,
                },
            ],
            more: false,
        })))
    );
    let now = messaging::MessageEdited {
        message: Some(said(7)),
    };
    assert_eq!(
        pushed(edits::MESSAGE_EDITED, &now.encode_to_vec()),
        Some(Push::MessageEdited(Box::new(kept(7))))
    );
    let deleted = messaging::MessageDeleted {
        channel_id: GENERAL.to_vec(),
        message_id: MESSAGE.to_vec(),
    };
    assert_eq!(
        pushed(edits::MESSAGE_DELETED, &deleted.encode_to_vec()),
        Some(Push::MessageDeleted(MessageGone {
            channel: id(&GENERAL),
            message: id(&MESSAGE),
        }))
    );
}

#[test]
fn reactions_and_pins() {
    let add = cmd(MessagingCommand::AddReaction {
        channel: id(&GENERAL),
        message: id(&MESSAGE),
        emoji: "🎉".into(),
    });
    let asked: messaging::AddReaction = sent(&add, reactions::ADD_REACTION);
    assert_eq!(asked.emoji, "🎉");
    let remove = cmd(MessagingCommand::RemoveReaction {
        channel: id(&GENERAL),
        message: id(&MESSAGE),
        emoji: "🎉".into(),
    });
    let _: messaging::RemoveReaction = sent(&remove, reactions::REMOVE_REACTION);
    let reacted = messaging::Reacted {
        changed: true,
        seq: 14,
        count: 3,
    };
    assert_eq!(
        result(&remove, yes(reactions::REACTED_TYPE, &reacted)),
        Ok(Reply::Messaging(MessagingReply::Reacted {
            changed: true,
            seq: 14,
            count: 3,
        }))
    );
    let who = cmd(MessagingCommand::FetchReactions(ReactorsQuery {
        channel: id(&GENERAL),
        message: id(&MESSAGE),
        emoji: "🎉".into(),
        after: Some(id(&ADA)),
        limit: 10,
    }));
    let asked: messaging::FetchReactions = sent(&who, reactions::FETCH_REACTIONS);
    assert_eq!(asked.after_principal_id, ADA);
    let page = messaging::Reactors {
        principal_ids: vec![ADA.to_vec()],
        more: true,
    };
    assert_eq!(
        result(&who, yes(reactions::REACTORS_TYPE, &page)),
        Ok(Reply::Messaging(MessagingReply::Reactors(Reactors {
            people: vec![id(&ADA)],
            more: true,
        })))
    );
    let change = messaging::ReactionChanged {
        channel_id: GENERAL.to_vec(),
        message_id: MESSAGE.to_vec(),
        emoji: "🎉".into(),
        principal_id: ADA.to_vec(),
        count: 1,
    };
    let expected = ReactionChange {
        channel: id(&GENERAL),
        message: id(&MESSAGE),
        emoji: "🎉".into(),
        person: id(&ADA),
        count: 1,
    };
    assert_eq!(
        pushed(reactions::REACTION_ADDED, &change.encode_to_vec()),
        Some(Push::ReactionAdded(expected.clone()))
    );
    assert_eq!(
        pushed(reactions::REACTION_REMOVED, &change.encode_to_vec()),
        Some(Push::ReactionRemoved(expected))
    );

    let pin = cmd(MessagingCommand::PinMessage {
        channel: id(&GENERAL),
        message: id(&MESSAGE),
    });
    let _: pins::PinMessage = sent(&pin, pins::PIN_MESSAGE);
    let unpin = cmd(MessagingCommand::UnpinMessage {
        channel: id(&GENERAL),
        message: id(&MESSAGE),
    });
    let _: pins::UnpinMessage = sent(&unpin, pins::UNPIN_MESSAGE);
    let done = pins::Pinned {
        changed: true,
        seq: 15,
        pin_count: 2,
    };
    assert_eq!(
        result(&pin, yes(pins::PINNED_TYPE, &done)),
        Ok(Reply::Messaging(MessagingReply::Pinned {
            changed: true,
            seq: 15,
            pin_count: 2,
        }))
    );
    let list = cmd(MessagingCommand::FetchPins {
        channel: id(&GENERAL),
    });
    let _: pins::FetchPins = sent(&list, pins::FETCH_PINS);
    let page = pins::Pins {
        pins: vec![pins::Pin {
            message: Some(said(7)),
            pinned_by: Vec::new(),
            pinned_at_ms: 1_950,
        }],
    };
    assert_eq!(
        result(&list, yes(pins::PINS_TYPE, &page)),
        Ok(Reply::Messaging(MessagingReply::Pins(vec![Pin {
            message: kept(7),
            pinned_by: None,
            pinned_at_ms: 1_950,
        }])))
    );
    let changed = pins::PinChanged {
        channel_id: GENERAL.to_vec(),
        message_id: MESSAGE.to_vec(),
        principal_id: ADA.to_vec(),
        pin_count: 2,
        seq: 15,
    };
    assert_eq!(
        pushed(pins::MESSAGE_UNPINNED, &changed.encode_to_vec()),
        Some(Push::MessageUnpinned(PinChange {
            channel: id(&GENERAL),
            message: id(&MESSAGE),
            person: id(&ADA),
            pin_count: 2,
            seq: 15,
        }))
    );
}

#[test]
fn a_send_carries_its_files_and_may_have_no_words() {
    const NOTES: [u8; 16] = [7; 16];
    const PHOTO: [u8; 16] = [8; 16];
    let send = cmd(MessagingCommand::SendMessage {
        channel: id(&GENERAL),
        text: String::new(),
        options: SendOptions {
            files: vec![id(&NOTES), id(&PHOTO)],
            ..SendOptions::default()
        },
    });
    let asked: messaging::SendMessage = sent(&send, messaging::SEND_MESSAGE);
    assert_eq!(asked.attachment_ids, [NOTES.to_vec(), PHOTO.to_vec()]);
    assert_eq!(asked.body.map(|b| b.text), Some(String::new()));
}
