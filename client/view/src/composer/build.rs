//! Building the [`ComposerModel`] from the engine's reads (its topics only).

use kizuna_client_core::backend::{Channel, ChannelKind, ChatMessage, MessageId, MessageKind};
use kizuna_client_engine::Engine;

use super::{ComposerArgs, ComposerModel, ContextBar, Mode, StatusKind, StatusLine, tiles, words};
use crate::dms;

/// The placeholder, also the field's name: "Message #design" in a channel,
/// "Write your post…" in a forum, "Message Aiko" in a DM ([`Topic::Dms`]),
/// "Reply…" in a thread ([`Topic::Threads`]) or a forum post's.
///
/// [`Topic::Dms`]: kizuna_client_engine::Topic::Dms
/// [`Topic::Threads`]: kizuna_client_engine::Topic::Threads
/// [`Topic::Forum`]: kizuna_client_engine::Topic::Forum
fn placeholder(engine: &Engine, args: &ComposerArgs, channel: Option<&Channel>) -> String {
    if let Some(channel) = channel {
        // A forum takes a new post's first message only (S16).
        if channel.kind == ChannelKind::Forum {
            return words::WRITE_POST.to_owned();
        }
        return words::placeholder(Some(&channel.name));
    }
    // A thread, or a forum post's (S16, [`Topic::Forum`] of its forum).
    if engine.thread(args.channel).is_some() || engine.forums().post(args.channel).is_some() {
        return words::REPLY.to_owned();
    }
    engine.dms().get(args.channel).map_or_else(
        || words::placeholder(None),
        |dm| words::placeholder_dm(&dms::title(engine, dm)),
    )
}

/// The channel as its workspace's list has it ([`Topic::Channels`]).
///
/// [`Topic::Channels`]: kizuna_client_engine::Topic::Channels
fn channel<'e>(engine: &'e Engine, args: &ComposerArgs) -> Option<&'e Channel> {
    args.workspace
        .and_then(|workspace| engine.channels().get(workspace))
        .and_then(|list| list.channels.iter().find(|c| c.id == args.channel))
}

/// The loaded message `id` of the channel ([`Topic::Messages`]).
///
/// [`Topic::Messages`]: kizuna_client_engine::Topic::Messages
fn message<'e>(engine: &'e Engine, args: &ComposerArgs, id: MessageId) -> Option<&'e ChatMessage> {
    let channel = match args.mode {
        Mode::Edit(_) => args.edit_in.unwrap_or(args.channel),
        _ => args.channel,
    };
    engine.messages().get(channel).iter().find(|m| m.id == id)
}

/// A message that has words to reply to or change: not deleted, not a
/// system line, not unreadable.
const fn has_words(message: &ChatMessage) -> bool {
    matches!(message.kind, MessageKind::Text(_))
}

pub(super) fn build(engine: &Engine, args: &ComposerArgs) -> ComposerModel {
    let channel = channel(engine, args);
    let name = channel.map(|c| c.name.as_str());
    // Until the list has the channel, it is taken as open to post: the
    // server refuses what it must, and the strip never flashes in.
    let read_only = channel
        .filter(|c| !c.can_post)
        .map(|_| words::read_only(name));

    let (context, mode_gone) = context(engine, args);
    let uploads = engine.uploads();
    let tiles = tiles::tiles(uploads, args.channel);
    let has_files = !uploads.ready_files(args.channel).is_empty();

    ComposerModel {
        placeholder: placeholder(engine, args, channel),
        read_only,
        context,
        mode_gone,
        send_label: if matches!(args.mode, Mode::Edit(_)) {
            words::SAVE
        } else {
            words::SEND
        },
        tiles,
        has_files,
        settled: uploads.settled(args.channel),
        status: status(engine, args),
        last_mine: last_mine(engine, args),
    }
}

/// The reply or edit bar, and whether the message it names is gone.
fn context(engine: &Engine, args: &ComposerArgs) -> (Option<ContextBar>, bool) {
    let target = match args.mode {
        Mode::Write => return (None, false),
        Mode::Reply(id) | Mode::Edit(id) => message(engine, args, id).filter(|m| has_words(m)),
    };
    let Some(target) = target else {
        return (None, true);
    };
    let bar = match args.mode {
        Mode::Edit(_) => ContextBar::Edit {
            label: words::EDITING.to_owned(),
        },
        _ => {
            let name = engine.people().name(target.author_id);
            ContextBar::Reply {
                label: words::replying_to(&name),
                name,
            }
        }
    };
    (Some(bar), false)
}

/// Slow mode's countdown, else offline, else nothing.
fn status(engine: &Engine, args: &ComposerArgs) -> Option<StatusLine> {
    let slow = engine
        .messages()
        .slow_mode_ends(args.channel)
        .map(|ends| ends.saturating_duration_since(args.now))
        .filter(|left| !left.is_zero())
        // Whole seconds, rounded up: "1 s" until it is over.
        .map(|left| left.as_secs() + u64::from(left.subsec_nanos() > 0));
    if let Some(seconds) = slow {
        return Some(StatusLine {
            kind: StatusKind::Slow,
            text: words::slow(seconds),
            spoken: words::slow_spoken(seconds),
            seconds,
        });
    }
    (!engine.status().is_connected()).then(|| StatusLine {
        kind: StatusKind::Offline,
        text: words::OFFLINE.to_owned(),
        spoken: words::OFFLINE.to_owned(),
        seconds: 0,
    })
}

/// Your newest message in the window with words (↑ edits it).
fn last_mine(engine: &Engine, args: &ComposerArgs) -> Option<MessageId> {
    let me = engine.me()?;
    engine
        .messages()
        .get(args.channel)
        .iter()
        .rev()
        .find(|m| m.author_id == me && has_words(m))
        .map(|m| m.id)
}
