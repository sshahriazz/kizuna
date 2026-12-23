//! Opening where a notification happened (G50, G86): from a conversation's
//! id to its place, or to a sentence saying why not. Never another place.

use kizuna_client_core::backend::{
    ApiError, BackendError, ConversationCommand, DirectoryReply, Dm, DmPage, ErrorCode, Thread,
    WorkspaceKind, WorkspacePolicy,
};
use kizuna_client_engine::ConversationIntent;
use kizuna_client_engine::retry::HOLD_MAX;

use super::workspaces::workspace;
use super::*;
use crate::inbox::opening::{Destination, Need, Opening, Step};
use crate::inbox::{Target, words};

fn to(workspace: Option<WorkspaceId>, conversation: &str) -> Opening {
    Opening::new(Destination {
        workspace,
        conversation: id(conversation),
        message: Some(id("m")),
    })
}

/// Signed in, with [`ws`] in the list of workspaces.
fn member() -> (Engine, Script) {
    let (mut engine, script) = live_engine();
    let team = workspace("team", WorkspaceKind::Team);
    script.say(Event::Pushed(
        kizuna_client_core::backend::Push::WorkspaceCreated(team),
    ));
    engine.poll(now());
    script.take_sent();
    (engine, script)
}

fn go(target: Target) -> Step {
    Step::Go {
        target,
        settled: true,
    }
}

fn stop(why: &str) -> Step {
    Step::Stop(why.to_owned())
}

/// Sends what the opening asks for, as the shell does.
fn sent(engine: &mut Engine, need: Need) {
    let intent = match need {
        Need::Channels(workspace) => Intent::FetchChannels { workspace },
        Need::Dms => Intent::Conversation(ConversationIntent::FetchDms),
        Need::MoreDms => Intent::Conversation(ConversationIntent::FetchMoreDms),
        Need::Thread(thread) => Intent::Conversation(ConversationIntent::LookUpThread { thread }),
    };
    engine.handle(intent, now());
    engine.poll(now());
}

/// The server answers the one lookup on its way.
fn looked_up(engine: &mut Engine, script: &Script, answer: Result<Vec<Thread>, BackendError>) {
    let asked: Vec<CommandId> = script
        .take_sent()
        .into_iter()
        .filter(|(_, c)| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::FetchThreads { .. })
            )
        })
        .map(|(id, _)| id)
        .collect();
    let [asked] = asked[..] else {
        panic!("one lookup: {asked:?}")
    };
    let answer = answer.map(|found| Reply::Conversation(ConversationReply::Threads(found)));
    script.say(Event::Reply(asked, answer));
    engine.poll(now());
}

fn thread(name: &str, parent: &str, workspace: Option<WorkspaceId>) -> Thread {
    Thread {
        id: id(name),
        channel: id(parent),
        root: Some(id("root")),
        workspace,
        created_by: None,
        created_at_ms: 1,
        following: false,
    }
}

fn down(why: &str) -> BackendError {
    ApiError::new(ErrorCode::Unavailable, why)
        .with_retry_after(HOLD_MAX.saturating_mul(2))
        .into()
}

#[test]
fn a_listed_channel_opens_and_asks_nothing() {
    let (mut engine, script) = member();
    let channels = list(Vec::new(), vec![channel("general", None, 0)]);
    load(&mut engine, &script, channels);
    let mut opening = to(Some(ws()), "general");
    let target = Target::Channel {
        workspace: ws(),
        channel: id("general"),
    };
    assert_eq!(opening.step(&engine), go(target));
}

/// G86: a thread nobody here follows, in a workspace not opened yet.
#[test]
fn a_thread_not_followed_is_looked_up_once_and_opens_in_its_channel() {
    let (mut engine, script) = member();
    let mut opening = to(Some(ws()), "t1");
    let need = Need::Channels(ws());
    assert_eq!(opening.step(&engine), Step::Ask(need));
    let channels = list(Vec::new(), vec![channel("design", None, 0)]);
    load(&mut engine, &script, channels);
    script.take_sent();
    let need = Need::Thread(id("t1"));
    assert_eq!(opening.step(&engine), Step::Ask(need));
    sent(&mut engine, need);
    assert_eq!(opening.step(&engine), Step::Wait);
    let found = thread("t1", "design", Some(ws()));
    looked_up(&mut engine, &script, Ok(vec![found]));
    let target = Target::Thread {
        workspace: Some(ws()),
        parent: id("design"),
        thread: id("t1"),
    };
    assert_eq!(opening.step(&engine), go(target));
}

/// Taken out of the channel, it deleted, or never theirs to see: one
/// sentence, and no channel.
#[test]
fn gone_or_not_yours_says_so_and_opens_nothing() {
    let (mut engine, script) = member();
    let channels = list(Vec::new(), vec![channel("general", None, 0)]);
    load(&mut engine, &script, channels);
    script.take_sent();
    let mut opening = to(Some(ws()), "secret");
    let need = Need::Thread(id("secret"));
    assert_eq!(opening.step(&engine), Step::Ask(need));
    sent(&mut engine, need);
    looked_up(&mut engine, &script, Ok(Vec::new()));
    assert_eq!(opening.step(&engine), stop(words::OPEN_GONE));

    // A thread whose channel the person isn't in any more.
    let mut opening = to(Some(ws()), "t2");
    let need = Need::Thread(id("t2"));
    assert_eq!(opening.step(&engine), Step::Ask(need));
    sent(&mut engine, need);
    let found = thread("t2", "secret", Some(ws()));
    looked_up(&mut engine, &script, Ok(vec![found]));
    assert_eq!(opening.step(&engine), stop(words::OPEN_GONE));
}

#[test]
fn a_failed_lookup_gives_the_servers_reason() {
    let (mut engine, script) = member();
    load(&mut engine, &script, list(Vec::new(), Vec::new()));
    script.take_sent();
    let mut opening = to(Some(ws()), "t1");
    let need = Need::Thread(id("t1"));
    assert_eq!(opening.step(&engine), Step::Ask(need));
    sent(&mut engine, need);
    looked_up(&mut engine, &script, Err(down("The server is busy.")));
    let why = "Couldn't open it. The server is busy.";
    assert_eq!(opening.step(&engine), stop(why));
}

#[test]
fn a_workspace_left_says_so() {
    let (mut engine, script) = live_engine();
    let mut opening = to(Some(ws()), "general");
    assert_eq!(opening.step(&engine), Step::Wait, "the list isn't in yet");
    let Outcome::Sent(asked) = engine.handle(Intent::RefreshWorkspaces, now()) else {
        panic!("a fetch is always sent")
    };
    let none = DirectoryReply::MyWorkspaces {
        workspaces: Vec::new(),
        policy: WorkspacePolicy {
            admins_only: false,
            may_create: true,
        },
    };
    script.say(Event::Reply(asked, Ok(Reply::Directory(none))));
    engine.poll(now());
    assert_eq!(opening.step(&engine), stop(words::OPEN_NOT_IN_WORKSPACE));
}

/// Without a connection what is known opens; the rest says why. While one
/// is on its way nothing is asked yet.
#[test]
fn offline_opens_what_is_known_and_says_why_for_the_rest() {
    let (mut engine, script) = member();
    let channels = list(Vec::new(), vec![channel("general", None, 0)]);
    load(&mut engine, &script, channels);
    script.connection(Status::Offline);
    engine.poll(now());
    assert!(matches!(
        to(Some(ws()), "general").step(&engine),
        Step::Go { .. }
    ));
    let mut opening = to(Some(ws()), "t1");
    assert_eq!(opening.step(&engine), stop(words::OPEN_OFFLINE));
    script.connection(Status::Connecting);
    engine.poll(now());
    let mut opening = to(Some(ws()), "t1");
    assert_eq!(opening.step(&engine), Step::Wait);
    script.connection(Status::Connected {
        rtt: Duration::from_millis(10),
    });
    engine.poll(now());
    assert!(matches!(opening.step(&engine), Step::Ask(_)));
}

/// The server answers the DM list's page on its way.
fn dms(engine: &mut Engine, script: &Script, names: &[&str], more: bool) {
    let asked = script
        .take_sent()
        .into_iter()
        .rfind(|(_, c)| {
            matches!(
                c,
                Command::Conversation(ConversationCommand::FetchDms { .. })
            )
        })
        .map(|(id, _)| id)
        .expect("a page of DMs asked for");
    let dms = names
        .iter()
        .zip((0..).map(|i| 1_000 - i))
        .map(|(name, activity_ms)| Dm {
            channel: id(name),
            participants: vec![id("mei")],
            created_by: None,
            created_at_ms: 1,
            last_seq: 0,
            last_message: None,
            activity_ms,
            group: false,
            name: String::new(),
        })
        .collect();
    let page = DmPage { dms, more };
    script.say(Event::Reply(
        asked,
        Ok(Reply::Conversation(ConversationReply::Dms(page))),
    ));
    engine.poll(now());
}

/// A DM, one on a later page, and one the person left.
#[test]
fn a_dm_is_found_in_the_list_page_by_page() {
    let (mut engine, script) = member();
    let mut opening = to(None, "dm-old");
    assert_eq!(opening.step(&engine), Step::Ask(Need::Dms));
    sent(&mut engine, Need::Dms);
    assert_eq!(opening.step(&engine), Step::Wait);
    dms(&mut engine, &script, &["dm-mei"], true);
    let target = Target::Dm {
        channel: id("dm-mei"),
    };
    assert_eq!(to(None, "dm-mei").step(&engine), go(target));

    let need = Need::Thread(id("dm-old"));
    assert_eq!(opening.step(&engine), Step::Ask(need));
    sent(&mut engine, need);
    looked_up(&mut engine, &script, Ok(Vec::new()));
    assert_eq!(opening.step(&engine), Step::Ask(Need::MoreDms));
    sent(&mut engine, Need::MoreDms);
    dms(&mut engine, &script, &["dm-kai"], true);
    assert_eq!(opening.step(&engine), Step::Ask(Need::MoreDms));
    sent(&mut engine, Need::MoreDms);
    dms(&mut engine, &script, &["dm-old"], false);
    let target = Target::Dm {
        channel: id("dm-old"),
    };
    assert_eq!(opening.step(&engine), go(target));

    let mut left = to(None, "dm-left");
    assert!(matches!(left.step(&engine), Step::Ask(Need::Thread(_))));
    sent(&mut engine, Need::Thread(id("dm-left")));
    looked_up(&mut engine, &script, Ok(Vec::new()));
    assert_eq!(left.step(&engine), stop(words::OPEN_GONE));
}

/// A thread in a DM further down than what is loaded.
#[test]
fn a_dms_thread_opens_in_its_dm() {
    let (mut engine, script) = member();
    let mut opening = to(None, "t9");
    let _ = opening.step(&engine);
    sent(&mut engine, Need::Dms);
    dms(&mut engine, &script, &["dm-mei"], true);
    let need = Need::Thread(id("t9"));
    assert_eq!(opening.step(&engine), Step::Ask(need));
    sent(&mut engine, need);
    looked_up(&mut engine, &script, Ok(vec![thread("t9", "dm-old", None)]));
    let target = Target::Thread {
        workspace: None,
        parent: id("dm-old"),
        thread: id("t9"),
    };
    assert_eq!(opening.step(&engine), go(target));
}
