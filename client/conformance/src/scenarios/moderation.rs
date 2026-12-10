//! Messaging's commands for moderators and around the composer: held
//! messages and their review, typing, a workspace's numbers, and search.

use kizuna_client_core::backend::{
    ChannelId, DirectoryCommand, DirectoryReply, ErrorCode, HeldId, HeldMessage, HeldPage,
    HeldQuery, HeldStatus, MessagingCommand, MessagingReply, Push, SearchQuery, WorkspaceId,
    WorkspaceKind, WorkspaceStats,
};
use kizuna_contract_directory as directory;
use kizuna_contract_messaging::{self as messaging, held, search, stats, typing};

use super::{
    channel_named, channels, create, general_of_a_team, joined_theirs, say, send, subscribe,
    unknown,
};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, ensure, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "fetch_held_messages",
        covers: &[held::FETCH_HELD_MESSAGES],
        run: fetch_held_messages,
    },
    Scenario {
        name: "review_held_message",
        covers: &[held::REVIEW_HELD_MESSAGE],
        run: review_held_message,
    },
    Scenario {
        name: "start_typing",
        covers: &[typing::START_TYPING],
        run: start_typing,
    },
    Scenario {
        name: "fetch_workspace_stats",
        covers: &[stats::FETCH_WORKSPACE_STATS],
        run: fetch_workspace_stats,
    },
    Scenario {
        name: "search_messages",
        covers: &[search::SEARCH_MESSAGES],
        run: search_messages,
    },
];

/// The word someone else's team holds messages for.
const LISTED: &str = "darn";

/// Someone else's team that holds messages with [`LISTED`], joined by the
/// person (a member: screened); its #general, and two of the person's
/// messages held there.
fn held_twice(w: &mut dyn World) -> Result<(WorkspaceId, ChannelId, [HeldId; 2]), Failure> {
    let theirs = w.their_workspace(WorkspaceKind::Team)?;
    w.hold_words(&theirs, &[LISTED])?;
    let joined = w.me().directory(DirectoryCommand::AcceptInvite {
        code: theirs.code.clone(),
    })?;
    want!(joined, DirectoryReply::Joined(_) => ());
    let general = channel_named(&channels(w, theirs.workspace)?, "general")?;
    let mut held = Vec::new();
    for text in ["well darn", "darn again"] {
        let kept = w.me().messaging(send(general, text))?;
        held.push(want!(kept, MessagingReply::MessageHeld { id, .. } => id));
    }
    let held: [HeldId; 2] = held
        .try_into()
        .map_err(|_| Failure::new("two held messages"))?;
    Ok((theirs.workspace, general, held))
}

fn queue(workspace: WorkspaceId) -> MessagingCommand {
    MessagingCommand::FetchHeldMessages(HeldQuery {
        workspace,
        after: None,
        limit: 0,
    })
}

fn page(w: &mut dyn World, query: HeldQuery) -> Result<HeldPage, Failure> {
    let got = w
        .me()
        .messaging(MessagingCommand::FetchHeldMessages(query))?;
    Ok(want!(got, MessagingReply::HeldPage(p) => p))
}

fn fetch_held_messages(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let (workspace, general, [first, second]) = held_twice(w)?;
    w.me()
        .refused(queue(workspace), ErrorCode::Forbidden, held::NO_REVIEW)?;
    w.make_admin(workspace, me)?;
    let all = page(
        w,
        HeldQuery {
            workspace,
            after: None,
            limit: 0,
        },
    )?;
    same!(
        (
            all.held.iter().map(|h| h.id).collect::<Vec<_>>(),
            all.more,
            all.total
        ),
        (vec![first, second], false, 2),
        "both, oldest first"
    );
    let one = all
        .held
        .first()
        .ok_or_else(|| Failure::new("no held message"))?;
    same!(
        (
            one.workspace,
            one.channel,
            one.author,
            one.text.as_deref(),
            one.matched.as_str(),
            one.status,
            one.decided_by,
            one.message
        ),
        (
            workspace,
            general,
            me,
            Some("well darn"),
            LISTED,
            HeldStatus::Pending,
            None,
            None
        ),
        "waiting for review, with why"
    );
    let rest = page(
        w,
        HeldQuery {
            workspace,
            after: Some(first),
            limit: 1,
        },
    )?;
    same!(
        (
            rest.held.iter().map(|h| h.id).collect::<Vec<_>>(),
            rest.more
        ),
        (vec![second], false),
        "after the first"
    );
    w.me()
        .refused(queue(unknown()), ErrorCode::Forbidden, held::NO_REVIEW)
}

fn review(id: HeldId, approve: bool, reason: &str) -> MessagingCommand {
    MessagingCommand::ReviewHeldMessage {
        id,
        approve,
        reason: reason.into(),
    }
}

fn decided(w: &mut dyn World, command: MessagingCommand) -> Result<HeldMessage, Failure> {
    let got = w.me().messaging(command)?;
    Ok(*want!(got, MessagingReply::Held(h) => h))
}

fn review_held_message(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let (workspace, general, [kept, dropped]) = held_twice(w)?;
    w.me().refused(
        review(kept, true, ""),
        ErrorCode::Forbidden,
        held::NO_REVIEW,
    )?;
    w.make_admin(workspace, me)?;
    w.me().messaging(subscribe(vec![general]))?;
    let approved = decided(w, review(kept, true, ""))?;
    same!(
        (
            approved.status,
            approved.decided_by,
            approved.decided_at_ms.is_some(),
            approved.message.is_some()
        ),
        (HeldStatus::Approved, Some(me), true, true),
        "approved: posted"
    );
    // The author (the person) hears it was decided; the channel, the post.
    w.me().expect_push("held_message_updated", |p| match p {
        Push::HeldMessageUpdated(h) if h.id == kept => Some(h.status),
        _ => None,
    })?;
    let posted = w.me().expect_push("message_posted", |p| match p {
        Push::MessagePosted(m, _) if Some(m.id) == approved.message => {
            Some((m.author_id, m.text().map(str::to_owned)))
        }
        _ => None,
    })?;
    same!(
        posted,
        (me, Some("well darn".into())),
        "posted as its author's"
    );
    let rejected = decided(w, review(dropped, false, " spam "))?;
    same!(
        (rejected.status, rejected.reason.as_str(), rejected.message),
        (HeldStatus::Rejected, "spam", None),
        "rejected, with why"
    );
    w.me().refused(
        review(kept, false, ""),
        ErrorCode::Invalid,
        held::REVIEWED_ALREADY,
    )?;
    w.me().refused(
        review(unknown(), true, ""),
        ErrorCode::Forbidden,
        held::NO_REVIEW,
    )
}

fn start_typing(w: &mut dyn World) -> Result<(), Failure> {
    let general = general_of_a_team(w)?;
    w.me().messaging(subscribe(vec![general]))?;
    let typing = |channel| MessagingCommand::StartTyping { channel };
    same!(
        w.me().messaging(typing(general))?,
        MessagingReply::Typed,
        "heard"
    );
    same!(
        w.me().messaging(typing(general))?,
        MessagingReply::Typed,
        "again at once: answered the same"
    );
    // Others hear it; never the one typing.
    w.me()
        .expect_quiet("typing_started", |p| matches!(p, Push::TypingStarted(_)))?;
    w.me().refused(
        typing(unknown()),
        ErrorCode::Forbidden,
        messaging::CANNOT_POST,
    )
}

fn numbers(workspace: WorkspaceId) -> MessagingCommand {
    MessagingCommand::FetchWorkspaceStats { workspace }
}

fn fetch_workspace_stats(w: &mut dyn World) -> Result<(), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let got = w.me().messaging(numbers(team.id))?;
    let got = want!(got, MessagingReply::WorkspaceStats(s) => s);
    same!(
        WorkspaceStats { as_of_ms: 0, ..got },
        WorkspaceStats {
            workspace: team.id,
            messages_this_week: 0,
            channel_count: 2,
            member_count: 1,
            as_of_ms: 0,
        },
        "a new team: #general and #random, its owner, no messages"
    );
    let theirs = joined_theirs(w, WorkspaceKind::Team)?;
    w.me()
        .refused(numbers(theirs.id), ErrorCode::Forbidden, stats::NO_STATS)?;
    w.me().refused(
        numbers(unknown()),
        ErrorCode::Forbidden,
        directory::NOT_A_MEMBER,
    )
}

fn find(query: &str) -> MessagingCommand {
    MessagingCommand::SearchMessages(SearchQuery {
        query: query.into(),
        workspace: None,
        limit: 0,
        cursor: String::new(),
    })
}

fn search_messages(w: &mut dyn World) -> Result<(), Failure> {
    if !w.searches() {
        // A server without a search index refuses every search alike.
        return w
            .me()
            .refused(find("hello"), ErrorCode::Unavailable, search::SEARCH_DOWN);
    }
    let general = general_of_a_team(w)?;
    let hello = say(w, general, "hello world")?;
    say(w, general, "goodbye")?;
    let found = w.me().messaging(find("hello"))?;
    let found = want!(found, MessagingReply::Matches(m) => m);
    same!(
        (
            found
                .hits
                .iter()
                .map(|h| (h.message.id, h.channel))
                .collect::<Vec<_>>(),
            found.next_cursor.clone()
        ),
        (vec![(hello, general)], None),
        "the one with the word"
    );
    ensure!(
        found.hits.iter().all(|h| h.snippet.contains("hello")),
        "the word in its snippet: {found:?}"
    );
    w.me()
        .refused(find("  "), ErrorCode::Invalid, search::NOTHING_TO_FIND)?;
    let long = "x".repeat(search::QUERY_MAX + 1);
    w.me()
        .refused(find(&long), ErrorCode::Invalid, search::QUERY_TOO_LONG)
}
