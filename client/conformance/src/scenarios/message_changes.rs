//! Messaging's commands that change a message: editing, deleting and its
//! earlier words; reactions and who reacted (pins: `pins`).

use kizuna_client_core::backend::{
    ChannelId, ErrorCode, HistoryAnchor, MessageId, MessageKind, MessagingCommand, MessagingReply,
    Push, ReactionCount, Reactors, ReactorsQuery, Revisions, RevisionsQuery,
};
use kizuna_contract_messaging::{self as messaging, edits, reactions};

use super::{general_of_a_team, say, subscribe, unknown};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "edit_message",
        covers: &[edits::EDIT_MESSAGE],
        run: edit_message,
    },
    Scenario {
        name: "delete_message",
        covers: &[edits::DELETE_MESSAGE],
        run: delete_message,
    },
    Scenario {
        name: "fetch_revisions",
        covers: &[edits::FETCH_REVISIONS],
        run: fetch_revisions,
    },
    Scenario {
        name: "add_reaction",
        covers: &[reactions::ADD_REACTION],
        run: add_reaction,
    },
    Scenario {
        name: "remove_reaction",
        covers: &[reactions::REMOVE_REACTION],
        run: remove_reaction,
    },
    Scenario {
        name: "fetch_reactions",
        covers: &[reactions::FETCH_REACTIONS],
        run: fetch_reactions,
    },
];

/// A new team's #general, subscribed to, with the person's "hi" in it
/// (its post heard already).
pub(super) fn hi_in_general(w: &mut dyn World) -> Result<(ChannelId, MessageId), Failure> {
    let general = general_of_a_team(w)?;
    w.me().messaging(subscribe(vec![general]))?;
    let hi = say(w, general, "hi")?;
    w.me().expect_push("message_posted", |p| match p {
        Push::MessagePosted(m, _) if m.id == hi => Some(()),
        _ => None,
    })?;
    Ok((general, hi))
}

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

fn edit_message(w: &mut dyn World) -> Result<(), Failure> {
    let (general, hi) = hi_in_general(w)?;
    let edited = w.me().messaging(edit(general, hi, "  hi there "))?;
    let (seq, at) = want!(
        edited,
        MessagingReply::Edited { changed: true, seq, edited_at_ms } => (seq, edited_at_ms)
    );
    same!(seq, 2, "the edit takes the channel's next seq");
    let now = w.me().expect_push("message_edited", |p| match p {
        Push::MessageEdited(m) if m.id == hi => Some(m.clone()),
        _ => None,
    })?;
    same!(
        (now.text(), now.seq, now.edited_at_ms),
        (Some("hi there"), 1, Some(at)),
        "heard as it is now, in its place"
    );
    same!(
        w.me().messaging(edit(general, hi, "hi there"))?,
        MessagingReply::Edited {
            changed: false,
            seq: 0,
            edited_at_ms: 0
        },
        "the same words: unchanged"
    );
    w.me().expect_quiet("message_edited again", |p| {
        matches!(p, Push::MessageEdited(_))
    })?;
    w.me().refused(
        edit(general, hi, " \n "),
        ErrorCode::Invalid,
        messaging::EMPTY_BODY,
    )?;
    w.me().refused(
        edit(general, unknown(), "x"),
        ErrorCode::NotFound,
        messaging::NO_SUCH_MESSAGE,
    )?;
    w.me().refused(
        edit(unknown(), hi, "x"),
        ErrorCode::Forbidden,
        edits::CANNOT_EDIT,
    )
}

fn delete_message(w: &mut dyn World) -> Result<(), Failure> {
    let (general, hi) = hi_in_general(w)?;
    same!(
        w.me().messaging(delete(general, hi))?,
        MessagingReply::Deleted {
            changed: true,
            seq: 2
        },
        "deleted, as the channel's next seq"
    );
    w.me().expect_push("message_deleted", |p| match p {
        Push::MessageDeleted(gone) if gone.channel == general && gone.message == hi => Some(()),
        _ => None,
    })?;
    same!(
        w.me().messaging(delete(general, hi))?,
        MessagingReply::Deleted {
            changed: false,
            seq: 0
        },
        "deleted already: unchanged"
    );
    w.me().expect_quiet("message_deleted again", |p| {
        matches!(p, Push::MessageDeleted(_))
    })?;
    let page = w.me().messaging(MessagingCommand::FetchHistory {
        channel: general,
        anchor: HistoryAnchor::Latest,
        limit: 10,
    })?;
    let page = want!(page, MessagingReply::History(h) => h);
    same!(
        page.messages
            .iter()
            .map(|m| (m.id, m.kind.clone()))
            .collect::<Vec<_>>(),
        [(hi, MessageKind::Deleted)],
        "a tombstone in its place"
    );
    w.me().refused(
        edit(general, hi, "back"),
        ErrorCode::NotFound,
        messaging::NO_SUCH_MESSAGE,
    )?;
    w.me().refused(
        delete(general, unknown()),
        ErrorCode::NotFound,
        messaging::NO_SUCH_MESSAGE,
    )?;
    w.me().refused(
        delete(unknown(), hi),
        ErrorCode::Forbidden,
        edits::CANNOT_DELETE,
    )
}

fn revisions(
    w: &mut dyn World,
    (channel, message): (ChannelId, MessageId),
    before: Option<u32>,
    limit: u32,
) -> Result<Revisions, Failure> {
    let page = w
        .me()
        .messaging(MessagingCommand::FetchRevisions(RevisionsQuery {
            channel,
            message,
            before,
            limit,
        }))?;
    Ok(want!(page, MessagingReply::Revisions(r) => r))
}

/// A page's (number, words), in order.
fn words(page: &Revisions) -> Vec<(u32, Option<&str>)> {
    page.revisions
        .iter()
        .map(|r| (r.revision, r.text.as_deref()))
        .collect()
}

fn fetch_revisions(w: &mut dyn World) -> Result<(), Failure> {
    let (general, hi) = hi_in_general(w)?;
    same!(
        revisions(w, (general, hi), None, 0)?,
        Revisions::default(),
        "never edited: none"
    );
    for text in ["hello", "hello!"] {
        w.me().messaging(edit(general, hi, text))?;
    }
    let all = revisions(w, (general, hi), None, 0)?;
    same!(
        (words(&all), all.more),
        (vec![(2, Some("hello")), (1, Some("hi"))], false),
        "the earlier words, newest first"
    );
    let newest = revisions(w, (general, hi), None, 1)?;
    same!(
        (words(&newest), newest.more),
        (vec![(2, Some("hello"))], true),
        "a page of one"
    );
    let older = revisions(w, (general, hi), Some(2), 1)?;
    same!(
        (words(&older), older.more),
        (vec![(1, Some("hi"))], false),
        "before revision 2"
    );
    let asked = |channel, message| {
        MessagingCommand::FetchRevisions(RevisionsQuery {
            channel,
            message,
            before: None,
            limit: 0,
        })
    };
    w.me().refused(
        asked(general, unknown()),
        ErrorCode::NotFound,
        messaging::NO_SUCH_MESSAGE,
    )?;
    w.me().refused(
        asked(unknown(), hi),
        ErrorCode::Forbidden,
        messaging::CANNOT_READ,
    )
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

const UNCHANGED: MessagingReply = MessagingReply::Reacted {
    changed: false,
    seq: 0,
    count: 0,
};

/// `channel`'s newest message's reactions.
fn reactions_on(w: &mut dyn World, channel: ChannelId) -> Result<Vec<ReactionCount>, Failure> {
    let page = w.me().messaging(MessagingCommand::FetchHistory {
        channel,
        anchor: HistoryAnchor::Latest,
        limit: 1,
    })?;
    let page = want!(page, MessagingReply::History(h) => h);
    Ok(page
        .messages
        .last()
        .map(|m| m.reactions.clone())
        .unwrap_or_default())
}

fn add_reaction(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let (general, hi) = hi_in_general(w)?;
    same!(
        w.me().messaging(react(true, general, hi, "👍"))?,
        MessagingReply::Reacted {
            changed: true,
            seq: 2,
            count: 1
        },
        "the first 👍"
    );
    let heard = w.me().expect_push("reaction_added", |p| match p {
        Push::ReactionAdded(r) if r.message == hi => Some(r.clone()),
        _ => None,
    })?;
    same!(
        (
            heard.channel,
            heard.emoji.as_str(),
            heard.person,
            heard.count
        ),
        (general, "👍", me, 1),
        "heard"
    );
    same!(
        w.me().messaging(react(true, general, hi, "👍"))?,
        UNCHANGED,
        "twice: unchanged"
    );
    w.me().expect_quiet("reaction_added again", |p| {
        matches!(p, Push::ReactionAdded(_))
    })?;
    same!(
        reactions_on(w, general)?,
        [ReactionCount {
            emoji: "👍".into(),
            count: 1,
            me: true
        }],
        "on the message, the person's"
    );
    w.me().refused(
        react(true, general, hi, "x"),
        ErrorCode::Invalid,
        reactions::NOT_AN_EMOJI,
    )?;
    w.me().refused(
        react(true, general, unknown(), "👍"),
        ErrorCode::NotFound,
        messaging::NO_SUCH_MESSAGE,
    )?;
    w.me().refused(
        react(true, unknown(), hi, "👍"),
        ErrorCode::Forbidden,
        reactions::CANNOT_REACT,
    )
}

fn remove_reaction(w: &mut dyn World) -> Result<(), Failure> {
    let (general, hi) = hi_in_general(w)?;
    w.me().messaging(react(true, general, hi, "🎉"))?;
    same!(
        w.me().messaging(react(false, general, hi, "🎉"))?,
        MessagingReply::Reacted {
            changed: true,
            seq: 3,
            count: 0
        },
        "taken back"
    );
    w.me().expect_push("reaction_removed", |p| match p {
        Push::ReactionRemoved(r) if r.message == hi && r.emoji == "🎉" => Some(r.count),
        _ => None,
    })?;
    same!(
        w.me().messaging(react(false, general, hi, "🎉"))?,
        UNCHANGED,
        "not there: unchanged"
    );
    same!(reactions_on(w, general)?, [], "none left");
    w.me().refused(
        react(false, unknown(), hi, "🎉"),
        ErrorCode::Forbidden,
        reactions::CANNOT_REACT,
    )
}

fn reactors(
    w: &mut dyn World,
    (channel, message): (ChannelId, MessageId),
    emoji: &str,
) -> Result<Reactors, Failure> {
    let page = w
        .me()
        .messaging(MessagingCommand::FetchReactions(ReactorsQuery {
            channel,
            message,
            emoji: emoji.into(),
            after: None,
            limit: 0,
        }))?;
    Ok(want!(page, MessagingReply::Reactors(r) => r))
}

fn fetch_reactions(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let (general, hi) = hi_in_general(w)?;
    w.me().messaging(react(true, general, hi, "👍"))?;
    same!(
        reactors(w, (general, hi), "👍")?,
        Reactors {
            people: vec![me],
            more: false
        },
        "who: the person"
    );
    same!(
        reactors(w, (general, hi), "🎉")?,
        Reactors::default(),
        "an emoji nobody chose"
    );
    let asked = |channel, emoji: &str| {
        MessagingCommand::FetchReactions(ReactorsQuery {
            channel,
            message: hi,
            emoji: emoji.into(),
            after: None,
            limit: 0,
        })
    };
    w.me().refused(
        asked(general, "x"),
        ErrorCode::Invalid,
        reactions::NOT_AN_EMOJI,
    )?;
    w.me().refused(
        asked(unknown(), "👍"),
        ErrorCode::Forbidden,
        messaging::CANNOT_READ,
    )
}
