//! The mock reads no clock and owns its randomness: wall times come from
//! the caller's `now`, ids and invite codes from a seeded generator.

use std::time::Duration;

use crate::time::Moment;

use super::*;
use crate::backend::{IdentityCommand, IdentityReply, Invite};
use crate::mock_backend::MOCK_EPOCH_MS;

/// Sends `command` at `at` and returns its answer.
fn answer_at(b: &mut MockBackend, command: Command, at: Moment) -> Result<Reply, BackendError> {
    let id = b.send(command, at);
    match answered(b.poll(at + BASE_RTT)).pop() {
        Some(Event::Reply(got, result)) if got == id => result,
        other => panic!("an answer, got {other:?}"),
    }
}

fn make_at(b: &mut MockBackend, at: Moment) -> Workspace {
    let Ok(Reply::Directory(DirectoryReply::WorkspaceCreated(w))) = answer_at(
        b,
        Command::Directory(DirectoryCommand::CreateWorkspace {
            name: "Acme".into(),
            kind: WorkspaceKind::Team,
        }),
        at,
    ) else {
        panic!("made")
    };
    w
}

fn invite_at(b: &mut MockBackend, workspace: WorkspaceId, at: Moment) -> Invite {
    let Ok(Reply::Directory(DirectoryReply::Invite(invite))) = answer_at(
        b,
        Command::Directory(DirectoryCommand::CreateInvite {
            workspace,
            expires_in_s: 1_800,
            max_uses: 0,
        }),
        at,
    ) else {
        panic!("an invite")
    };
    invite
}

fn invites_at(b: &mut MockBackend, workspace: WorkspaceId, at: Moment) -> Vec<Invite> {
    let Ok(Reply::Directory(DirectoryReply::Invites(list))) = answer_at(
        b,
        Command::Directory(DirectoryCommand::FetchInvites { workspace }),
        at,
    ) else {
        panic!("the list")
    };
    list
}

#[test]
fn the_wall_clock_moves_with_the_callers_time() {
    const WALL: i64 = 1_000_000_000_000;
    let t = Moment::ZERO;
    let mut b = MockBackend::connected().with_wall_clock(WALL);
    let w = make_at(&mut b, t);
    assert_eq!((w.created_at_ms, w.joined_at_ms), (WALL, WALL));
    let Ok(Reply::Conversation(ConversationReply::ChannelCreated(made))) = answer_at(
        &mut b,
        text(w.id, "later", None),
        t + Duration::from_secs(5),
    ) else {
        panic!("made")
    };
    assert_eq!(made.created_at_ms, WALL + 5_000);
}

/// A host clock that says a fixed, far-off time (a stand-in for the
/// computer's, which keeps going while a monotonic clock sleeps).
fn host_clock() -> i64 {
    1_900_000_000_000
}

#[test]
fn a_host_clock_is_read_at_each_command() {
    let t = Moment::ZERO;
    let mut b = MockBackend::connected()
        .with_wall_clock(1_000)
        .with_wall_clock_source(host_clock);
    let w = make_at(&mut b, t);
    assert_eq!(w.created_at_ms, host_clock());
    let invite = invite_at(&mut b, w.id, t + Duration::from_secs(3_600));
    assert_eq!(invite.expires_at_ms, Some(host_clock() + 1_800_000));
}

#[test]
fn without_a_wall_clock_the_mock_starts_at_its_epoch() {
    let mut b = MockBackend::connected();
    assert_eq!(make_at(&mut b, Moment::ZERO).created_at_ms, MOCK_EPOCH_MS);

    // Made at `t`: its first moment is `t`, whenever commands arrive.
    let t = Moment::ZERO;
    let mut b = MockBackend::new(t);
    b.poll(t + CONNECT);
    let w = make_at(&mut b, t + Duration::from_secs(2));
    assert_eq!(w.created_at_ms, MOCK_EPOCH_MS + 2_000);
}

#[test]
fn invites_expire_on_the_mocks_clock() {
    let t = Moment::ZERO;
    let mut b = MockBackend::connected();
    let w = make_at(&mut b, t);
    let made = invite_at(&mut b, w.id, t);
    assert_eq!(made.expires_at_ms, Some(MOCK_EPOCH_MS + 1_800_000));
    assert_eq!(invites_at(&mut b, w.id, t), vec![made]);
    let gone = t + Duration::from_secs(1_801);
    assert_eq!(invites_at(&mut b, w.id, gone), vec![]);
}

#[test]
fn sessions_count_back_from_the_mocks_clock() {
    const WALL: i64 = 1_800_000_000_000;
    let mut b = MockBackend::connected().with_wall_clock(WALL);
    assert_eq!(
        answer_at(
            &mut b,
            Command::Identity(IdentityCommand::FetchSessions),
            Moment::ZERO
        ),
        Ok(Reply::Identity(IdentityReply::Sessions(
            crate::mock::device_sessions(WALL)
        )))
    );
}

/// Workspace, channel and invite ids and the invite's code, from a fresh
/// mock given the same calls (as text).
fn made_by(b: &mut MockBackend, t: Moment) -> [String; 4] {
    let w = make_at(b, t);
    let Ok(Reply::Conversation(ConversationReply::ChannelCreated(channel))) =
        answer_at(b, text(w.id, "plans", None), t)
    else {
        panic!("made")
    };
    let invite = invite_at(b, w.id, t);
    [
        w.id.to_string(),
        channel.id.to_string(),
        invite.code,
        invite.workspace_id.to_string(),
    ]
}

#[test]
fn the_same_calls_give_the_same_ids() {
    let t = Moment::ZERO;
    let first = made_by(&mut MockBackend::connected(), t);
    let again = made_by(&mut MockBackend::connected(), t + Duration::from_secs(60));
    assert_eq!(first, again);
    assert_ne!(first[0], first[1], "each draw is new");
    for n in 1..=5 {
        assert!(
            !first.contains(&foreign_id::<Workspace>(n).to_string()),
            "never a test's id"
        );
    }
}

#[test]
fn a_refused_channel_draws_no_id() {
    let t = Moment::ZERO;
    let channel_id = |refused_first: bool| {
        let mut b = MockBackend::connected();
        let w = make_at(&mut b, t);
        if refused_first {
            assert_eq!(
                answer_at(&mut b, text(w.id, "general", None), t),
                refused(
                    ErrorCode::Invalid,
                    &kizuna_contract_conversation::channel_taken("general")
                )
            );
        }
        let Ok(Reply::Conversation(ConversationReply::ChannelCreated(made))) =
            answer_at(&mut b, text(w.id, "plans", None), t)
        else {
            panic!("made")
        };
        made.id
    };
    assert_eq!(channel_id(true), channel_id(false));
}
