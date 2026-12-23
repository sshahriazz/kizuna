//! A message fetched on its own (G13): kept with the originals; gone for
//! good when the server says so; failed until asked again or the
//! connection comes back; and changed in place as reactions, edits and
//! deletes come, as a loaded one is.

use kizuna_client_core::backend::{
    ApiError, ErrorCode, MessageGone, ReactionChange, ReactionCount, messages,
};

use super::*;

fn page_of(m: ChatMessage) -> Result<Reply, BackendError> {
    Ok(Reply::Messaging(MessagingReply::History(History {
        messages: vec![m],
        more_before: true,
        more_after: true,
        last_seq: 9,
        ..History::default()
    })))
}

/// Asks for `name` of #general on its own as command `asked`.
fn ask(s: &mut Messages, name: &str, asked: CommandId) {
    assert!(s.want_message(ch("general"), id(name)));
    let [(channel, message)] = s.take_singles()[..] else {
        panic!("one wanted")
    };
    s.asked_single(asked, channel, message);
}

#[test]
fn a_message_not_there_is_gone_and_a_failed_one_is_wanted_again_after_a_reconnect() {
    let mut s = Messages::default();
    ask(&mut s, "m7", 1);
    assert_eq!(s.single(id("m7")), Some(Single::Asking));
    assert!(!s.want_message(ch("general"), id("m7")), "on its way");
    let not_found = Err(ApiError::new(ErrorCode::NotFound, messages::CANNOT_READ).into());
    s.replied(1, &not_found);
    assert_eq!(s.single(id("m7")), Some(Single::Gone));
    assert!(
        s.take_changed().contains_key(&ch("general")),
        "its readers look"
    );
    assert!(!s.want_message(ch("general"), id("m7")), "never again");

    ask(&mut s, "m8", 2);
    let down = Err(ApiError::new(ErrorCode::Unavailable, "down").into());
    s.replied(2, &down);
    assert_eq!(s.single(id("m8")), Some(Single::Failed));
    s.reconnected();
    assert_eq!(s.single(id("m8")), None, "may be wanted again");
    assert_eq!(s.single(id("m7")), Some(Single::Gone), "still gone");
    ask(&mut s, "m8", 3);
    s.replied(3, &page_of(message("general", "m8", 8)));
    assert!(s.quoted(id("m8")).is_some());
    assert_eq!(s.single(id("m8")), None, "loaded");
}

#[test]
fn a_message_kept_on_its_own_changes_as_reactions_edits_and_deletes_come() {
    let mut s = Messages::default();
    s.set_me(Some(me()));
    ask(&mut s, "m7", 1);
    s.replied(1, &page_of(message("general", "m7", 7)));
    s.take_changed();
    s.pushed(&Push::ReactionAdded(ReactionChange {
        channel: ch("general"),
        message: id("m7"),
        emoji: "👍".into(),
        person: me(),
        count: 1,
    }));
    assert_eq!(
        s.quoted(id("m7")).map(|m| m.reactions.clone()),
        Some(vec![ReactionCount {
            emoji: "👍".into(),
            count: 1,
            me: true,
        }])
    );
    assert!(
        s.take_changed().contains_key(&ch("general")),
        "its readers look"
    );
    let mut edited = message("general", "m7", 7);
    edited.kind = MessageKind::Text("better".into());
    // The server's copy has the count; who "me" is it doesn't say.
    edited.reactions = vec![ReactionCount {
        emoji: "👍".into(),
        count: 1,
        me: false,
    }];
    s.pushed(&Push::MessageEdited(Box::new(edited)));
    let kept = s.quoted(id("m7")).unwrap();
    assert_eq!(kept.text(), Some("better"));
    assert!(kept.reactions[0].me, "events don't say: kept");
    s.pushed(&Push::MessageDeleted(MessageGone {
        channel: ch("general"),
        message: id("m7"),
    }));
    assert!(matches!(
        s.quoted(id("m7")).map(|m| &m.kind),
        Some(MessageKind::Deleted)
    ));
}
