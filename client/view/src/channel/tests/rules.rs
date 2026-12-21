//! The crate's rules on the channel's models: built whole as a
//! [`ViewModel`] (the same model the view keeps), rebuilt only when a
//! topic they name moves, and a window of rows, never the whole channel.
//! The typing line too.

use kizuna_client_core::backend::Typing;

use super::*;
use crate::channel::{ChannelModel, TypingArgs, TypingModel};
use crate::{Memo, Refresh, ViewModel};

#[test]
fn built_whole_it_is_the_model_the_view_keeps() {
    let chat = Chat::with(many(30, 4, MINUTE, NOW_MS - HOUR));
    let memo = Memo::<ChannelModel>::new(&chat.engine, chat.args.clone());
    assert_eq!(memo.model(), chat.view.model());
}

#[test]
fn only_its_topics_rebuild_it() {
    let mut chat = Chat::with(many(3, 1, MINUTE, NOW_MS - HOUR));
    let mut memo = Memo::<ChannelModel>::new(&chat.engine, chat.args.clone());

    // Another channel opened: its topics, not these.
    chat.handle(Intent::OpenChannel {
        channel: id("random"),
    });
    assert_eq!(memo.refresh(&chat.engine, &chat.args), Refresh::Current);

    // Someone typing: not this model's.
    chat.say(Push::TypingStarted(Typing {
        channel: general(),
        person: mei(),
        expires_in: Duration::from_secs(6),
    }));
    assert_eq!(memo.refresh(&chat.engine, &chat.args), Refresh::Current);

    // A message: its channel's messages.
    chat.post(msg(4, sam(), NOW_MS, "new"));
    assert_eq!(memo.refresh(&chat.engine, &chat.args), Refresh::Changed);
    // A name: people.
    chat.say(Push::ProfileUpdated(Profile::new(sam(), "sam", "Sam O.")));
    assert_eq!(memo.refresh(&chat.engine, &chat.args), Refresh::Changed);
    // Viewing it: read states (nothing unread, so no divider shows).
    let viewing = ReadStateIntent::Viewing {
        channel: Some(general()),
    };
    chat.handle(Intent::ReadState(viewing));
    assert_eq!(memo.refresh(&chat.engine, &chat.args), Refresh::Same);
    assert_eq!(memo.builds(), 4);
}

#[test]
fn a_change_outside_the_window_redraws_nothing() {
    let mut chat = Chat::new();
    chat.args.window = Window::new(0, 4);
    chat.page(many(10, 2, MINUTE, NOW_MS - HOUR), false);
    let mut memo = Memo::<ChannelModel>::new(&chat.engine, chat.args.clone());
    assert_eq!(memo.model().rows.rows.len(), 4);
    assert_eq!(memo.model().rows.total, 12, "the top, a day, ten messages");
    chat.say(Push::ReactionAdded(
        kizuna_client_core::backend::ReactionChange {
            channel: general(),
            message: mid(9),
            emoji: "👀".into(),
            person: sam(),
            count: 1,
        },
    ));
    assert_eq!(memo.refresh(&chat.engine, &chat.args), Refresh::Same);
}

#[test]
fn a_workspace_channel_reads_its_names_and_access_too() {
    let mut chat = Chat::new();
    let topics = ChannelModel::topics(&chat.engine, &chat.args);
    assert_eq!(
        topics.len(),
        8,
        "messages, people, read states, connection, saved, file saves, downloads, and the DMs \
         (no workspace: a DM's empty state names it)"
    );
    chat.named();
    let topics = ChannelModel::topics(&chat.engine, &chat.args);
    assert!(!topics.contains(&kizuna_client_engine::Topic::Dms));
    assert!(topics.contains(&kizuna_client_engine::Topic::Channels(ws())));
    assert!(topics.contains(&kizuna_client_engine::Topic::Access(ws())));
}

#[test]
fn the_typing_line_names_who_else_is_typing() {
    let mut chat = Chat::with(Vec::new());
    let typing = |chat: &mut Chat, person| {
        chat.say(Push::TypingStarted(Typing {
            channel: general(),
            person,
            expires_in: Duration::from_secs(6),
        }));
    };
    let line = |chat: &Chat| {
        let args = TypingArgs {
            channel: general(),
            now: chat.moment(),
        };
        TypingModel::build(&chat.engine, &args).text
    };
    assert_eq!(line(&chat), None);
    typing(&mut chat, ada());
    assert_eq!(line(&chat), None, "you are left out");
    typing(&mut chat, mei());
    assert_eq!(line(&chat).as_deref(), Some("Mei Chen is typing…"));
    typing(&mut chat, sam());
    assert_eq!(
        line(&chat).as_deref(),
        Some("Mei Chen and Sam Okafor are typing…")
    );
    // The same line in pieces, the names apart (the line sets them in their weight).
    let args = TypingArgs {
        channel: general(),
        now: chat.moment(),
    };
    let pieces: Vec<(String, bool)> = TypingModel::build(&chat.engine, &args)
        .pieces
        .into_iter()
        .map(|p| (p.text, p.name))
        .collect();
    assert_eq!(
        pieces,
        [
            ("Mei Chen".to_owned(), true),
            (" and ".to_owned(), false),
            ("Sam Okafor".to_owned(), true),
            (" are typing…".to_owned(), false),
        ]
    );
    typing(&mut chat, id("kai"));
    assert_eq!(line(&chat).as_deref(), Some("Several people are typing…"));
    let later = TypingArgs {
        channel: general(),
        now: chat.moment() + Duration::from_secs(7),
    };
    assert_eq!(
        TypingModel::build(&chat.engine, &later).text,
        None,
        "expired"
    );
}
