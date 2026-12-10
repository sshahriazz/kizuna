//! Messaging's commands: subscribing to channels, sending, pages of
//! history, and what changed since (resync).

use kizuna_client_core::backend::{
    ChannelCursor, ChannelDelta, ChannelDeltas, ChannelId, ErrorCode, History, HistoryAnchor,
    MessagingCommand, MessagingReply, Push, Reply,
};
use kizuna_contract_messaging as messaging;

use super::{general_of_a_team, numbered, say, send, subscribe, unknown};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "subscribe_channels",
        covers: &[messaging::SUBSCRIBE_CHANNELS],
        run: subscribe_channels,
    },
    Scenario {
        name: "send_message",
        covers: &[messaging::SEND_MESSAGE],
        run: send_message,
    },
    Scenario {
        name: "fetch_history",
        covers: &[messaging::FETCH_HISTORY],
        run: fetch_history,
    },
    Scenario {
        name: "fetch_channel_deltas",
        covers: &[messaging::FETCH_CHANNEL_DELTAS],
        run: fetch_channel_deltas,
    },
];

fn subscribe_channels(w: &mut dyn World) -> Result<(), Failure> {
    let general = general_of_a_team(w)?;
    let nobody: ChannelId = unknown();
    same!(
        w.me()
            .messaging(subscribe(vec![general, general, nobody]))?,
        MessagingReply::Subscribed {
            channels: vec![general],
            refused: vec![nobody],
        },
        "#general once; the unknown one refused"
    );
    let too_many: Vec<ChannelId> = (1..=messaging::SUBSCRIBE_MAX + 1).map(numbered).collect();
    w.me().refused(
        subscribe(too_many),
        ErrorCode::Invalid,
        messaging::TOO_MANY_CHANNELS,
    )
}

fn send_message(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let general = general_of_a_team(w)?;
    w.me().messaging(subscribe(vec![general]))?;
    let hello = send(general, "  hello  ");
    let (command, answer) = w.me().ask_with_id(hello.clone())?;
    let (sent, seq) = want!(
        answer,
        Ok(Reply::Messaging(MessagingReply::MessageSent { id, seq, .. })) => (id, seq)
    );
    same!(seq, 1, "the channel's first message");
    // The sender's own subscribed connection hears it, and the head.
    let posted = w.me().expect_push("message_posted", |p| match p {
        Push::MessagePosted(m, _) if m.id == sent => Some(m.clone()),
        _ => None,
    })?;
    same!(
        (
            posted.channel_id,
            posted.seq,
            posted.author_id,
            posted.text()
        ),
        (general, 1, me, Some("hello")),
        "posted, trimmed"
    );
    let head = w.me().expect_push("channel_head_advanced", |p| match p {
        Push::ChannelHeadAdvanced(h) if h.channel_id == general => Some(h.clone()),
        _ => None,
    })?;
    same!(
        (head.last_seq, head.last_message_id),
        (1, Some(sent)),
        "#general moved on"
    );
    // The same command again (its idempotency key): the same message,
    // posted once.
    let again = w.me().ask_again(command, hello)?;
    let (again_id, again_seq) = want!(
        again,
        Ok(Reply::Messaging(MessagingReply::MessageSent { id, seq, .. })) => (id, seq)
    );
    same!((again_id, again_seq), (sent, 1), "sent again: the same");
    w.me().expect_quiet("message_posted again", |p| {
        matches!(p, Push::MessagePosted(..))
    })?;
    w.me().refused(
        send(general, " \n "),
        ErrorCode::Invalid,
        messaging::EMPTY_BODY,
    )?;
    // The body is checked before the channel.
    w.me().refused(
        send(unknown(), ""),
        ErrorCode::Invalid,
        messaging::EMPTY_BODY,
    )?;
    w.me().refused(
        send(unknown(), "hi"),
        ErrorCode::Forbidden,
        messaging::CANNOT_POST,
    )
}

/// A page of `channel`'s history.
fn history(
    w: &mut dyn World,
    channel: ChannelId,
    anchor: HistoryAnchor,
    limit: u32,
) -> Result<History, Failure> {
    let page = w.me().messaging(MessagingCommand::FetchHistory {
        channel,
        anchor,
        limit,
    })?;
    Ok(want!(page, MessagingReply::History(h) => h))
}

/// A page's texts, in order.
fn texts(page: &History) -> Vec<&str> {
    page.messages.iter().filter_map(|m| m.text()).collect()
}

fn fetch_history(w: &mut dyn World) -> Result<(), Failure> {
    let general = general_of_a_team(w)?;
    let empty = history(w, general, HistoryAnchor::Latest, 10)?;
    same!(
        (empty.messages.len(), empty.last_seq),
        (0, 0),
        "a new channel"
    );
    for text in ["one", "two", "three"] {
        w.me().messaging(send(general, text))?;
    }
    let latest = history(w, general, HistoryAnchor::Latest, 2)?;
    same!(
        (
            texts(&latest),
            latest.more_before,
            latest.more_after,
            latest.last_seq
        ),
        (vec!["two", "three"], true, false, 3),
        "the newest two"
    );
    let before = history(w, general, HistoryAnchor::Before(2), 10)?;
    same!(
        (texts(&before), before.more_before, before.more_after),
        (vec!["one"], false, true),
        "before 2"
    );
    let after = history(w, general, HistoryAnchor::After(1), 10)?;
    same!(texts(&after), ["two", "three"], "after 1");
    let around = history(w, general, HistoryAnchor::AroundSeq(99), 2)?;
    same!(
        texts(&around),
        ["two", "three"],
        "around a seq past the end: the last"
    );
    w.me().refused(
        MessagingCommand::FetchHistory {
            channel: general,
            anchor: HistoryAnchor::AroundId(unknown()),
            limit: 10,
        },
        ErrorCode::NotFound,
        messaging::NO_SUCH_MESSAGE,
    )?;
    w.me().refused(
        MessagingCommand::FetchHistory {
            channel: unknown(),
            anchor: HistoryAnchor::Latest,
            limit: 10,
        },
        ErrorCode::Forbidden,
        messaging::CANNOT_READ,
    )
}

fn cursor(channel: ChannelId, last_seq: u64, open: bool) -> ChannelCursor {
    ChannelCursor {
        channel,
        last_seq,
        open,
    }
}

fn deltas(w: &mut dyn World, cursors: Vec<ChannelCursor>) -> Result<ChannelDeltas, Failure> {
    let got = w
        .me()
        .messaging(MessagingCommand::FetchChannelDeltas { cursors })?;
    Ok(want!(got, MessagingReply::Deltas(d) => d))
}

/// A delta's head (where it is now), its new messages' words and its
/// changed ones' words, and whether to load afresh.
fn summed(d: &ChannelDelta) -> (u64, Vec<&str>, Vec<&str>, bool) {
    (
        d.head.last_seq,
        d.messages.iter().filter_map(|m| m.text()).collect(),
        d.updated.iter().filter_map(|m| m.text()).collect(),
        d.reload,
    )
}

fn fetch_channel_deltas(w: &mut dyn World) -> Result<(), Failure> {
    let general = general_of_a_team(w)?;
    let nobody: ChannelId = unknown();
    same!(
        deltas(w, vec![cursor(general, 0, true)])?,
        ChannelDeltas::default(),
        "a channel never written in: left out"
    );
    let one = say(w, general, "one")?;
    for text in ["two", "three"] {
        say(w, general, text)?;
    }
    let got = deltas(w, vec![cursor(general, 1, true), cursor(nobody, 0, true)])?;
    same!(
        (
            got.channels.iter().map(summed).collect::<Vec<_>>(),
            got.refused
        ),
        (vec![(3, vec!["two", "three"], vec![], false)], vec![nobody]),
        "what came after 1; the unknown one refused"
    );
    w.me().messaging(MessagingCommand::EditMessage {
        channel: general,
        message: one,
        text: "one!".into(),
    })?;
    let got = deltas(w, vec![cursor(general, 3, true)])?;
    same!(
        got.channels.iter().map(summed).collect::<Vec<_>>(),
        [(4, vec![], vec!["one!"], false)],
        "an older message changed: as it is now"
    );
    let closed = deltas(w, vec![cursor(general, 0, false)])?;
    same!(
        closed.channels.iter().map(summed).collect::<Vec<_>>(),
        [(4, vec![], vec![], false)],
        "a closed channel: its head alone"
    );
    same!(
        deltas(w, vec![cursor(general, 4, true)])?,
        ChannelDeltas::default(),
        "up to date: left out"
    );
    let too_many = (1..=messaging::DELTAS_CURSORS_MAX + 1)
        .map(|n| cursor(numbered(n), 0, false))
        .collect();
    w.me().refused(
        MessagingCommand::FetchChannelDeltas { cursors: too_many },
        ErrorCode::Invalid,
        messaging::TOO_MANY_CHANNELS,
    )
}
