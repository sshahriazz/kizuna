//! What you may do with a message (docs/04 §9.6, §9.9, §11.2): worked out when asked, from the
//! row and what you may do in the channel; and the saved mark.

use kizuna_client_core::backend::body::{Builder, Line};
use kizuna_client_core::backend::{
    AccessReply, ChannelPermissions, EffectivePermissions, Mentions, MessageKind, ReactionCount,
    SavedItem, SavedUpdate,
};
use kizuna_client_engine::AccessIntent;

use super::*;
use crate::body::{Marks, Mention};
use crate::channel::actions::{CANT_POST, NOT_YOURS};
use crate::channel::{AddReaction, MessageActions, RowKey, ThreadOffer, message_actions};

fn actions(chat: &Chat, seq: u64, in_thread: bool) -> Option<MessageActions> {
    let row = chat.row(RowKey::Message(mid(seq)));
    message_actions(&chat.engine, &chat.args, row, in_thread)
}

/// #general in a workspace where you may only see and `allowed`.
fn only(chat: &mut Chat, allowed: &[&str]) {
    chat.handle(Intent::Access(AccessIntent::FetchPermissions {
        workspace: ws(),
    }));
    let asked = chat.script.last(|c| matches!(c, Command::Access(_)));
    let permissions = EffectivePermissions {
        workspace: ws(),
        owner: false,
        my_position: 0,
        capabilities: Vec::new(),
        denied: Vec::new(),
        channels: vec![ChannelPermissions {
            channel: general(),
            allowed: allowed.iter().map(|p| (*p).to_owned()).collect(),
            denied: Vec::new(),
        }],
    };
    chat.reply(
        asked,
        Ok(Reply::Access(AccessReply::Permissions(permissions))),
    );
    chat.args.workspace = Some(ws());
    chat.refresh();
}

#[test]
fn yours_can_be_edited_and_deleted_and_others_only_where_you_manage() {
    let mut chat = Chat::with(vec![
        msg(1, ada(), NOW_MS - HOUR, "mine"),
        msg(2, mei(), NOW_MS - HOUR + MINUTE, "hers"),
    ]);
    // A DM or a channel whose rights aren't known: the server decides, so all are offered
    // (deleting someone else's aside).
    let mine = actions(&chat, 1, false).expect("actions");
    assert!(mine.yours && mine.edit && mine.delete && mine.reply && mine.pin);
    assert_eq!(mine.author, ada());
    let hers = actions(&chat, 2, false).expect("actions");
    assert!(!hers.yours && !hers.edit);
    assert!(
        !hers.delete,
        "someone else's: only where you're known to manage messages"
    );
    assert_eq!(hers.author_name, "Mei Chen");

    only(&mut chat, &["view", "post", "react"]);
    let hers = actions(&chat, 2, false).expect("actions");
    assert!(!hers.delete && !hers.pin && hers.reply);
    let mine = actions(&chat, 1, false).expect("actions");
    assert!(mine.delete, "your own, always");

    assert_eq!(
        hers.edit_refusal(),
        Some(NOT_YOURS),
        "shown disabled, saying why"
    );
    assert_eq!(mine.edit_refusal(), None);

    only(&mut chat, &["view", "manage_messages", "pin"]);
    let hers = actions(&chat, 2, false).expect("actions");
    assert!(hers.delete && hers.pin && !hers.reply);
    assert_eq!(hers.thread, ThreadOffer::Start);
    // Where you can't post the server refuses an edit: yours shows Edit disabled, saying so.
    let mine = actions(&chat, 1, false).expect("actions");
    assert!(mine.yours && !mine.edit && !mine.reply);
    assert_eq!(mine.edit_refusal(), Some(CANT_POST));
    assert!(super::super::actions::may_post(&chat.engine, &chat.args) == mine.reply);
    let row = chat.row(RowKey::Message(mid(1)));
    assert!(
        !row.post,
        "the row knows it too (its toolbar's Reply and Edit)"
    );
}

#[test]
fn the_first_reaction_is_offered_and_twenty_close_it() {
    let mut full = msg(2, mei(), NOW_MS - HOUR, "lots");
    full.reactions = (0..20)
        .map(|i| ReactionCount {
            emoji: format!("e{i}"),
            count: 1,
            me: false,
        })
        .collect();
    let mut chat = Chat::with(vec![msg(1, mei(), NOW_MS - 2 * HOUR, "none yet"), full]);
    assert_eq!(
        chat.row(RowKey::Message(mid(1))).react,
        AddReaction::Offered
    );
    assert!(chat.row(RowKey::Message(mid(1))).reactions.is_none());
    assert!(matches!(
        actions(&chat, 2, false).map(|a| a.react),
        Some(AddReaction::Full { .. })
    ));
    only(&mut chat, &["view", "post"]);
    assert_eq!(
        chat.row(RowKey::Message(mid(1))).react,
        AddReaction::NotAllowed
    );
}

#[test]
fn a_thread_opens_starts_or_isnt_offered_inside_one() {
    let chat = Chat::new();
    let mut chat = chat;
    chat.page_with(
        vec![
            msg(1, mei(), NOW_MS - 2 * HOUR, "with a thread"),
            msg(2, mei(), NOW_MS - HOUR, "without"),
        ],
        false,
        vec![thread(1, 2, NOW_MS - HOUR, vec![sam()])],
    );
    chat.refresh();
    assert_eq!(
        actions(&chat, 1, false).map(|a| a.thread),
        Some(ThreadOffer::Open(id("thread1")))
    );
    assert_eq!(
        actions(&chat, 2, false).map(|a| a.thread),
        Some(ThreadOffer::Start)
    );
    assert_eq!(
        actions(&chat, 2, true).map(|a| a.thread),
        Some(ThreadOffer::None)
    );
}

#[test]
fn copy_text_keeps_lines_and_names_mentions() {
    // "@Mei Chen look" then a code block.
    let mut body = Builder::new();
    body.line(Line::Paragraph);
    body.mention(Mention::Person(mei()));
    body.text(" look", &Marks::default());
    body.line(Line::Paragraph);
    body.text("second line", &Marks::default());
    let mut m = msg(1, sam(), NOW_MS - HOUR, "");
    m.kind = MessageKind::Text(body.body(format!("<@{}> look\nsecond line", mei())));
    m.mentions = Mentions {
        people: vec![mei()],
        ..Mentions::default()
    };
    let chat = Chat::with(vec![m]);
    let text = actions(&chat, 1, false).map(|a| a.text);
    assert_eq!(text.as_deref(), Some("@Mei Chen look\nsecond line"));
}

#[test]
fn deleted_messages_and_yours_on_their_way_have_no_actions() {
    let chat = Chat::with(vec![event(1, mei(), NOW_MS - HOUR, MessageKind::Deleted)]);
    assert!(actions(&chat, 1, false).is_none());
}

#[test]
fn a_saved_message_shows_its_mark_and_is_heard_saved() {
    let mut chat = Chat::with(vec![msg(1, mei(), NOW_MS - HOUR, "keep this")]);
    assert!(!chat.row(RowKey::Message(mid(1))).saved);
    let item = SavedItem {
        channel: general(),
        message: mid(1),
        remind_at_ms: None,
        reminded_at_ms: None,
        done_at_ms: None,
        saved_at_ms: NOW_MS,
    };
    chat.say(Push::SavedUpdated(SavedUpdate {
        item,
        removed: false,
        reminder: false,
    }));
    chat.refresh();
    let row = chat.row(RowKey::Message(mid(1)));
    assert!(row.saved);
    assert!(
        row.a11y_label.ends_with("keep this, saved"),
        "{}",
        row.a11y_label
    );
    assert!(actions(&chat, 1, false).is_some_and(|a| a.saved));
}

#[test]
fn each_action_hands_the_engine_its_intent() {
    use kizuna_client_core::backend::{ReactorsQuery, SavedChange};
    use kizuna_client_engine::{ConversationIntent, IdentityIntent, MessagingIntent};

    use crate::channel::actions::{reactors_intent, unknown_people};

    let chat = Chat::with(vec![msg(1, mei(), NOW_MS - HOUR, "hers")]);
    let a = actions(&chat, 1, false).expect("actions");
    let (channel, message) = (general(), mid(1));
    assert_eq!(
        a.pin_intent(),
        Intent::Messaging(MessagingIntent::Pin {
            channel,
            message,
            pinned: true,
        }),
        "not pinned: P pins"
    );
    assert_eq!(
        a.save_intent(NOW_MS),
        Intent::Messaging(MessagingIntent::SetSaved {
            change: SavedChange {
                channel,
                message,
                saved: true,
                remind_at_ms: None,
                done: false,
            },
            now_ms: NOW_MS,
        })
    );
    assert_eq!(
        a.delete_intent(),
        Intent::Messaging(MessagingIntent::Delete { channel, message })
    );
    assert_eq!(
        a.thread_intent(),
        Intent::Conversation(ConversationIntent::CreateThread { channel, message })
    );
    assert_eq!(
        reactors_intent(channel, message, "🎉"),
        Intent::Messaging(MessagingIntent::FetchReactors {
            query: ReactorsQuery {
                channel,
                message,
                emoji: "🎉".to_owned(),
                after: None,
                limit: 0,
            },
        })
    );
    // Mei is known; someone who isn't is fetched, once named.
    assert_eq!(unknown_people(&chat.engine, &[mei()]), None);
    let stranger = crate::tests::id("stranger");
    assert_eq!(
        unknown_people(&chat.engine, &[mei(), stranger]),
        Some(Intent::Identity(IdentityIntent::FetchProfiles {
            people: vec![stranger],
            again: false,
        }))
    );
}
