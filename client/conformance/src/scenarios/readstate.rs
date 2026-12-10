//! Read state's commands (C23): marking read, every conversation's
//! position and mention count, and the inbox a mention lands in (with the
//! pushes that tell the person: their count, the notification, the
//! alert).

use kizuna_client_core::backend::readstate::limits;
use kizuna_client_core::backend::{
    ChannelId, ErrorCode, InboxCounts, MessageId, MessagingReply, Notification, NotificationKind,
    NotificationTarget, NotificationsPage, NotificationsQuery, Push, ReadMark, ReadState,
    ReadStateCommand, ReadStatePush, ReadStateReply, Reply, WorkspaceId, WorkspaceKind,
};
use kizuna_contract_messaging::mentions::user_token;
use kizuna_contract_readstate as readstate;

use super::{channel_named, channels, create, invite_link, numbered, send, unknown};
use crate::Failure;
use crate::world::{Person, World};
use crate::{Scenario, ensure, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "mark_read",
        covers: &[readstate::MARK_READ],
        run: mark_read,
    },
    Scenario {
        name: "fetch_read_states",
        covers: &[readstate::FETCH_READ_STATES],
        run: fetch_read_states,
    },
    Scenario {
        name: "fetch_notifications",
        covers: &[readstate::FETCH_NOTIFICATIONS],
        run: fetch_notifications,
    },
    Scenario {
        name: "set_notifications_read",
        covers: &[readstate::SET_NOTIFICATIONS_READ],
        run: set_notifications_read,
    },
];

/// Read state's answer to `command`.
pub(super) fn ask(w: &mut dyn World, command: ReadStateCommand) -> Result<ReadStateReply, Failure> {
    let reply = w.me().reply(command)?;
    Ok(want!(reply, Reply::ReadState(r) => r))
}

/// A new team of the person's and its #general.
fn general(w: &mut dyn World) -> Result<(WorkspaceId, ChannelId), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let general = channel_named(&channels(w, team.id)?, "general")?;
    Ok((team.id, general))
}

/// The person says `text` in `channel`: the message's id and seq.
fn said(w: &mut dyn World, channel: ChannelId, text: &str) -> Result<(MessageId, u64), Failure> {
    let sent = w.me().messaging(send(channel, text))?;
    Ok(want!(sent, MessagingReply::MessageSent { id, seq, .. } => (id, seq)))
}

fn mark(channel: ChannelId, seq: u64) -> ReadMark {
    ReadMark { channel, seq }
}

/// A state moved: channel, position, the message it names, and the
/// mentions left.
type Moved = (ChannelId, u64, Option<MessageId>, u32);

/// The states `marks` moved.
fn marked(w: &mut dyn World, marks: Vec<ReadMark>) -> Result<Vec<Moved>, Failure> {
    let moved = ask(w, ReadStateCommand::MarkRead { marks })?;
    let moved = want!(moved, ReadStateReply::Marked(s) => s);
    Ok(moved
        .iter()
        .map(|s| {
            (
                s.channel,
                s.last_read_seq,
                s.last_read_message,
                s.mention_count,
            )
        })
        .collect())
}

/// Every conversation's state in `workspace` (`None`: everywhere).
fn states(w: &mut dyn World, workspace: Option<WorkspaceId>) -> Result<Vec<ReadState>, Failure> {
    let fetched = ask(w, ReadStateCommand::FetchReadStates { workspace })?;
    Ok(want!(fetched, ReadStateReply::ReadStates(s) => s))
}

/// `channel`'s state among `states`.
fn of(states: &[ReadState], channel: ChannelId) -> Result<ReadState, Failure> {
    states
        .iter()
        .find(|s| s.channel == channel)
        .copied()
        .ok_or_else(|| Failure::new(format!("no state for {channel} in {states:?}")))
}

fn mark_read(w: &mut dyn World) -> Result<(), Failure> {
    let (team, general) = general(w)?;
    let (_, one) = said(w, general, "One")?;
    let (two_id, two) = said(w, general, "Two")?;
    let none = marked(w, Vec::new())?;
    ensure!(none.is_empty(), "no marks moved {none:?}");
    let many = (0..=limits::MARKS_MAX)
        .map(|n| mark(numbered(n), 1))
        .collect();
    w.me().refused(
        ReadStateCommand::MarkRead { marks: many },
        ErrorCode::Invalid,
        limits::TOO_MANY_MARKS,
    )?;
    // Read up to the first: it moves, naming no message (not the newest).
    same!(
        marked(w, vec![mark(general, one)])?,
        vec![(general, one, None, 0)],
        "read up to the first"
    );
    let again = marked(w, vec![mark(general, one)])?;
    ensure!(again.is_empty(), "the same mark again moved {again:?}");
    // Past the newest: up to it, which it names; one nobody can see, and a
    // nearer mark of the same one, change nothing.
    let asked = vec![
        mark(general, two + 100),
        mark(unknown(), 5),
        mark(general, one),
    ];
    same!(
        marked(w, asked)?,
        vec![(general, two, Some(two_id), 0)],
        "clamped to the newest"
    );
    same!(
        of(&states(w, Some(team))?, general)?.last_read_seq,
        two,
        "kept"
    );
    // The other sessions hear what moved; the one that asked has it.
    w.me().expect_quiet("its own marks", |p| {
        matches!(p, Push::ReadState(ReadStatePush::ReadStates(_)))
    })
}

fn fetch_read_states(w: &mut dyn World) -> Result<(), Failure> {
    let (team, general) = general(w)?;
    let fresh = of(&states(w, None)?, general)?;
    same!(
        (fresh.workspace, fresh.last_read_seq, fresh.mention_count),
        (Some(team), 0, 0),
        "a new #general"
    );
    // Never read, with a message since they joined: read up to where they
    // joined (nothing then).
    let (_, one) = said(w, general, "One")?;
    same!(
        of(&states(w, None)?, general)?.last_read_seq,
        0,
        "never read"
    );
    marked(w, vec![mark(general, one)])?;
    let mine = states(w, Some(team))?;
    same!(of(&mine, general)?.last_read_seq, one, "read once marked");
    ensure!(
        mine.iter().all(|s| s.workspace == Some(team)),
        "only the asked workspace's: {mine:?}"
    );
    let theirs = states(w, Some(unknown()))?;
    ensure!(theirs.is_empty(), "a workspace they aren't in: {theirs:?}");
    Ok(())
}

/// A new team's #general, where someone who just joined mentions the
/// person; what the person hears: their count, the notification, and the
/// alert, each checked.
fn mentioned(w: &mut dyn World) -> Result<(WorkspaceId, ChannelId, Notification), Failure> {
    let (team, general) = general(w)?;
    let link = invite_link(w, team)?;
    let them: Person = w.mentions_me(team, &link.code, general)?;
    let counted = w.me().expect_push("the mention counted", |p| match p {
        Push::ReadState(ReadStatePush::ReadStates(s)) => {
            s.iter().find(|s| s.channel == general).copied()
        }
        _ => None,
    })?;
    same!(
        (
            counted.workspace,
            counted.last_read_seq,
            counted.mention_count
        ),
        (Some(team), 0, 1),
        "the count"
    );
    let told = w.me().expect_push("the notification", |p| match p {
        Push::ReadState(ReadStatePush::NotificationCreated(n)) => Some((**n).clone()),
        _ => None,
    })?;
    let text = format!("Over to you, {}.", user_token(w.my_id().as_bytes()));
    same!(
        (
            told.kind,
            told.workspace,
            told.channel,
            told.actor,
            told.read
        ),
        (
            NotificationKind::Mention,
            Some(team),
            general,
            them.id,
            false
        ),
        "the notification"
    );
    same!(told.text, text, "its text");
    let alert = w.me().expect_push("the alert", |p| match p {
        Push::ReadState(ReadStatePush::Alert(a)) => Some((**a).clone()),
        _ => None,
    })?;
    same!(
        (
            alert.channel,
            alert.message,
            alert.seq,
            alert.actor,
            alert.notification,
            alert.urgent
        ),
        (
            Some(general),
            Some(told.message),
            counted.last_mention_seq,
            Some(them.id),
            Some(told.id),
            false
        ),
        "the alert"
    );
    Ok((team, general, told))
}

fn inbox(w: &mut dyn World, query: NotificationsQuery) -> Result<NotificationsPage, Failure> {
    let fetched = ask(w, ReadStateCommand::FetchNotifications(query))?;
    Ok(want!(fetched, ReadStateReply::Notifications(page) => page))
}

/// `mentions` unread mentions, nothing else.
fn mentions(mentions: u32) -> InboxCounts {
    InboxCounts {
        all: mentions,
        mentions,
        ..InboxCounts::default()
    }
}

fn fetch_notifications(w: &mut dyn World) -> Result<(), Failure> {
    let (_, general, told) = mentioned(w)?;
    let page = inbox(w, NotificationsQuery::default())?;
    same!(page.notifications, vec![told.clone()], "the inbox");
    same!((page.more, page.unread), (false, mentions(1)), "its counts");
    let replies = inbox(
        w,
        NotificationsQuery {
            kind: Some(NotificationKind::Reply),
            ..NotificationsQuery::default()
        },
    )?;
    same!(
        (replies.notifications, replies.unread),
        (Vec::new(), mentions(1)),
        "the replies tab"
    );
    let older = inbox(
        w,
        NotificationsQuery {
            before: Some(told.id),
            limit: 1,
            ..NotificationsQuery::default()
        },
    )?;
    same!(
        (older.notifications, older.more),
        (Vec::new(), false),
        "none older"
    );
    let counted = of(&states(w, None)?, general)?;
    same!(counted.mention_count, 1, "the count, fetched");
    Ok(())
}

fn set_read(
    w: &mut dyn World,
    target: NotificationTarget,
    read: bool,
) -> Result<Option<InboxCounts>, Failure> {
    let set = ask(w, ReadStateCommand::SetNotificationsRead { target, read })?;
    let updated = want!(set, ReadStateReply::NotificationsUpdated(u) => u);
    same!(updated.read, read, "echoed");
    Ok(updated.unread)
}

fn set_notifications_read(w: &mut dyn World) -> Result<(), Failure> {
    let (_, general, told) = mentioned(w)?;
    let none = ReadStateCommand::SetNotificationsRead {
        target: NotificationTarget::Ids(Vec::new()),
        read: true,
    };
    w.me()
        .refused(none, ErrorCode::Invalid, limits::ONE_TARGET)?;
    let many = ReadStateCommand::SetNotificationsRead {
        target: NotificationTarget::Ids((0..=limits::NOTIFICATION_IDS_MAX).map(numbered).collect()),
        read: true,
    };
    w.me()
        .refused(many, ErrorCode::Invalid, limits::TOO_MANY_NOTIFICATIONS)?;
    same!(
        set_read(w, NotificationTarget::Ids(vec![told.id]), true)?,
        Some(mentions(0)),
        "read"
    );
    let page = inbox(w, NotificationsQuery::default())?;
    same!(
        page.notifications
            .iter()
            .map(|n| n.read)
            .collect::<Vec<_>>(),
        vec![true],
        "shown read"
    );
    same!(
        set_read(w, NotificationTarget::Channel(general), false)?,
        Some(mentions(1)),
        "the conversation's, unread"
    );
    same!(
        set_read(w, NotificationTarget::All, true)?,
        Some(mentions(0)),
        "every one, read"
    );
    // The other sessions hear; the one that asked has the answer.
    w.me().expect_quiet("its own change", |p| {
        matches!(p, Push::ReadState(ReadStatePush::NotificationsUpdated(_)))
    })
}
