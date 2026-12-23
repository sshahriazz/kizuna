//! Opening from what this device kept, then syncing (O5): a run keeps the
//! rail, the sidebar, the channels opened and their windows; the next run
//! shows them before any connection (offline too), then catches up as a
//! new connection does: the lists fetched again, the opened channels
//! subscribed, one resync from where each kept window ends. Another
//! person's are never shown; a damaged one is dropped; signing out wipes
//! them; sleeping writes them at once. The DM list comes back too, and
//! the DMs opened with it (S8).

use kizuna_client_core::backend::{
    ChannelCursor, ChannelDelta, ChannelDeltas, ChannelGone, ChannelKind, ChannelList, ChannelRef,
    ChannelSaved, ConversationCommand, ConversationReply, DirectoryReply, Dm, DmPage, DmQuery,
    History, HistoryAnchor, LastMessage, MessagingCommand, MessagingReply, Push, Reply, Workspace,
    WorkspaceAbout, WorkspaceChannels, WorkspaceKind, WorkspacePolicy, WorkspaceVisibility,
};
use kizuna_client_engine::local_store::Table;
use kizuna_client_engine::{ConversationIntent, Effect, Intent, Outcome, SNAPSHOT_EVERY, Topic};
use kizuna_client_store::SavedMark;

use crate::kept_outbox::Disk;
use crate::support::commands::{history, my_workspaces, profiles, subscribe, subscribe_presence};
use crate::support::*;

const WALL: i64 = 1_800_000_000_000;

fn acme() -> Workspace {
    Workspace {
        id: id("acme"),
        slug: "acme".into(),
        name: "Acme".into(),
        kind: WorkspaceKind::Team,
        owner_id: ada(),
        default_channel: Some(ChannelRef {
            id: ch("general"),
            name: "general".into(),
        }),
        member_count: 2,
        created_at_ms: 1,
        joined_at_ms: 1,
        visibility: WorkspaceVisibility::Private,
        about: WorkspaceAbout::default(),
    }
}

fn acme_channels() -> WorkspaceChannels {
    let channel = |name: &str, position| kizuna_client_core::backend::Channel {
        id: ch(name),
        workspace_id: id("acme"),
        kind: ChannelKind::Text,
        category_id: None,
        name: name.into(),
        topic: String::new(),
        position,
        member_count: 2,
        is_private: false,
        created_by: None,
        created_at_ms: 1,
        can_post: true,
        can_mention_everyone: false,
        joined: true,
        hidden: false,
        slowmode_seconds: 0,
    };
    WorkspaceChannels {
        workspace_id: id("acme"),
        categories: Vec::new(),
        channels: vec![channel("general", 0), channel("design", 1)],
        channel_list: ChannelList::Joined,
        may_create_channels: true,
        may_create_categories: false,
    }
}

/// The command sent since last asked that is `which`, by its id.
fn sent(script: &Script, which: &Command) -> CommandId {
    script
        .take_sent()
        .into_iter()
        .find(|(_, c)| c == which)
        .map(|(id, _)| id)
        .unwrap_or_else(|| panic!("{which:?} wasn't sent"))
}

/// A run as `who` keeping its store in `disk`, its backend in `status`.
fn run(status: Status, n: u8, who: StoredSession, disk: &Disk) -> (Engine, Script) {
    let script = Script::run(status, n);
    let mut e = Engine::new(Box::new(script.clone()), Mode::Live { account: Some(who) });
    e.poll(at(0));
    assert!(e.open_local(Box::new(disk.clone()), WALL, at(0)));
    (e, script)
}

/// Ada's first run: Acme on the rail, its channels in the sidebar,
/// #general open with three messages; then written.
fn first_run(disk: &Disk) {
    let (mut e, script) = run(connected(), 1, account(), disk);
    assert!(!e.opened_from_cache(), "nothing kept yet");
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(1));
    let fetch = sent(&script, &my_workspaces());
    script.say(Event::Reply(
        fetch,
        Ok(Reply::Directory(DirectoryReply::MyWorkspaces {
            workspaces: vec![acme()],
            policy: WorkspacePolicy {
                admins_only: false,
                may_create: true,
            },
        })),
    ));
    e.poll(at(2));
    let Outcome::Sent(channels) = e.handle(
        Intent::FetchChannels {
            workspace: id("acme"),
        },
        at(2),
    ) else {
        panic!("sent")
    };
    let reply = ConversationReply::Channels(acme_channels());
    script.say(Event::Reply(channels, Ok(Reply::Conversation(reply))));
    e.handle(
        Intent::OpenChannel {
            channel: ch("general"),
        },
        at(3),
    );
    e.poll(at(3));
    let page = sent(&script, &history(ch("general"), HistoryAnchor::Latest));
    script.say(Event::Reply(
        page,
        Ok(Reply::Messaging(MessagingReply::History(History {
            messages: (1..=3).map(|n| message("general", n, ada())).collect(),
            last_seq: 3,
            saved: vec![done_saved()],
            ..History::default()
        }))),
    ));
    e.poll(at(4));
    assert!(disk.snapshots().is_empty(), "gathered, not written yet");
    let update = e.poll(at(4) + SNAPSHOT_EVERY);
    assert!(warnings(&update).is_empty(), "written without a word");
    assert_eq!(disk.snapshots().len(), 4, "rail, opened, sidebar, window");
}

/// The first run's second message, saved and done (G37).
fn done_saved() -> kizuna_client_core::backend::SavedItem {
    kizuna_client_core::backend::SavedItem {
        channel: ch("general"),
        message: id("general-2"),
        remind_at_ms: None,
        reminded_at_ms: None,
        done_at_ms: Some(3),
        saved_at_ms: 2,
    }
}

fn seqs(e: &Engine, channel: &str) -> Vec<u64> {
    e.messages()
        .get(ch(channel))
        .iter()
        .map(|m| m.seq)
        .collect()
}

fn warnings(update: &Update) -> Vec<&str> {
    update
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Warn(line) => Some(line.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn offline_the_next_run_opens_on_the_last_state() {
    let disk = Disk::default();
    first_run(&disk);

    let (mut e, script) = run(Status::Offline, 2, account(), &disk);
    assert!(e.opened_from_cache());
    let rail: Vec<&str> = e
        .workspaces()
        .list()
        .iter()
        .map(|w| w.name.as_str())
        .collect();
    assert_eq!(rail, ["Acme"]);
    let sidebar = e.channels().get(id("acme")).expect("the sidebar's list");
    assert_eq!(sidebar, &acme_channels());
    assert_eq!(e.messages().open(), Some(ch("general")));
    assert_eq!(seqs(&e, "general"), [1, 2, 3]);
    let window = e.messages().window(ch("general")).unwrap();
    assert!(window.is_loaded() && window.at_latest());
    // Its saved marks with it, the done one too.
    let saved = done_saved();
    assert_eq!(e.saved().mark(id("general-2")), SavedMark::Saved(&saved));
    assert_eq!(e.saved().mark(id("general-1")), SavedMark::NotSaved);
    let update = e.poll(at(1));
    for topic in [
        Topic::Workspaces,
        Topic::Channels(id("acme")),
        Topic::Subscriptions,
        Topic::Messages(ch("general")),
    ] {
        assert!(update.topics.contains(&topic), "{topic:?} shows");
    }
    assert!(warnings(&update).is_empty(), "{update:?}");
    let asked: Vec<Command> = script.take_sent().into_iter().map(|(_, c)| c).collect();
    assert!(
        !asked
            .iter()
            .any(|c| matches!(c, Command::Messaging(MessagingCommand::FetchHistory { .. }))),
        "the window is loaded: no page asked for: {asked:?}"
    );
}

/// The second run: connected, caught up (every mark unknown), the resync
/// asked; its id.
fn caught_up(disk: &Disk) -> (Engine, Script, CommandId) {
    let (mut e, script) = run(Status::Connecting, 2, account(), disk);
    e.poll(at(1));
    script.take_sent();
    script.say(Event::Status(connected()));
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(2));
    let resync = script
        .take_sent()
        .into_iter()
        .find_map(|(id, c)| {
            matches!(
                c,
                Command::Messaging(MessagingCommand::FetchChannelDeltas { .. })
            )
            .then_some(id)
        })
        .expect("a resync");
    (e, script, resync)
}

/// G37: a catch-up leaves every mark unknown; the window kept then holds
/// no marks, so the next run, offline, shows them unknown, never "not
/// saved" (which would offer Save on a done one and reopen it).
#[test]
fn marks_unknown_when_kept_come_back_unknown() {
    let disk = Disk::default();
    first_run(&disk);
    let (mut e, _script, _) = caught_up(&disk);
    assert_eq!(e.saved().mark(id("general-2")), SavedMark::Unknown);
    e.poll(at(2) + SNAPSHOT_EVERY);

    let (e, _) = run(Status::Offline, 3, account(), &disk);
    assert_eq!(seqs(&e, "general"), [1, 2, 3], "the window came back");
    for m in ["general-1", "general-2", "general-3"] {
        assert_eq!(e.saved().mark(id(m)), SavedMark::Unknown, "{m}");
    }
}

/// The catch-up's resync lists every saved item of the open channel: the
/// window's marks are known again, kept, and come back offline.
#[test]
fn a_resync_s_whole_list_makes_the_window_s_marks_known_and_kept() {
    let disk = Disk::default();
    first_run(&disk);
    let (mut e, script, resync) = caught_up(&disk);
    script.say(Event::Reply(
        resync,
        Ok(Reply::Messaging(MessagingReply::Deltas(ChannelDeltas {
            saved: vec![ChannelSaved {
                channel: ch("general"),
                items: vec![done_saved()],
            }],
            ..ChannelDeltas::default()
        }))),
    ));
    assert!(e.poll(at(3)).topics.contains(&Topic::Saved));
    let done = done_saved();
    assert_eq!(e.saved().mark(id("general-2")), SavedMark::Saved(&done));
    assert_eq!(e.saved().mark(id("general-1")), SavedMark::NotSaved);
    e.poll(at(3) + SNAPSHOT_EVERY);

    let (e, _) = run(Status::Offline, 3, account(), &disk);
    assert_eq!(e.saved().mark(id("general-2")), SavedMark::Saved(&done));
    assert_eq!(e.saved().mark(id("general-3")), SavedMark::NotSaved);
}

#[test]
fn then_the_connection_catches_up_from_where_each_window_ends() {
    let disk = Disk::default();
    first_run(&disk);
    let (mut e, script) = run(Status::Connecting, 2, account(), &disk);
    e.poll(at(1));
    script.take_sent();

    script.say(Event::Status(connected()));
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(2));
    let asked: Vec<(CommandId, Command)> = script.take_sent();
    let has = |which: &Command| asked.iter().find(|(_, c)| c == which).map(|(id, _)| *id);
    let fetch = has(&my_workspaces()).expect("the rail fetched again");
    has(&Command::Conversation(ConversationCommand::FetchChannels {
        workspace: id("acme"),
    }))
    .expect("the sidebar fetched again");
    has(&subscribe(vec![ch("general")])).expect("the opened subscribed");
    let deltas = has(&Command::Messaging(MessagingCommand::FetchChannelDeltas {
        cursors: vec![ChannelCursor {
            channel: ch("general"),
            last_seq: 3,
            open: true,
        }],
    }))
    .expect("one resync from where the kept window ends");

    // What came while away arrives as deltas.
    script.say(Event::Reply(
        deltas,
        Ok(Reply::Messaging(MessagingReply::Deltas(ChannelDeltas {
            channels: vec![ChannelDelta {
                head: head("general", 4),
                messages: vec![message("general", 4, id("bob"))],
                reload: false,
                quoted: Vec::new(),
                updated: Vec::new(),
                threads: Vec::new(),
                saved: Vec::new(),
                followed: Vec::new(),
            }],
            refused: Vec::new(),
            saved: Vec::new(),
        }))),
    ));
    // The server no longer lists Acme: it goes, and its channels.
    script.say(Event::Reply(
        fetch,
        Ok(Reply::Directory(DirectoryReply::MyWorkspaces {
            workspaces: Vec::new(),
            policy: WorkspacePolicy {
                admins_only: false,
                may_create: true,
            },
        })),
    ));
    e.poll(at(3));
    assert!(e.workspaces().list().is_empty());
    assert!(e.channels().get(id("acme")).is_none(), "forgotten with it");
    assert!(
        e.messages().window(ch("general")).is_none() && e.messages().open().is_none(),
        "and its windows"
    );
    // And what is kept follows.
    e.poll(at(3) + SNAPSHOT_EVERY);
    let (e, _) = run(Status::Offline, 3, account(), &disk);
    assert!(
        e.workspaces().list().is_empty(),
        "the rail as the server said"
    );
    assert!(e.channels().get(id("acme")).is_none());
    assert!(e.messages().open().is_none(), "#general doesn't come back");
    assert!(seqs(&e, "general").is_empty());
    assert!(
        !disk
            .snapshots()
            .iter()
            .any(|row| row.key == key(b'm', "general"))
    );
}

/// `kind`'s key for Ada, of `channel` (empty: none).
fn key(kind: u8, channel: &str) -> Vec<u8> {
    let mut key = ada().as_bytes().to_vec();
    key.push(kind);
    if !channel.is_empty() {
        key.extend_from_slice(ch(channel).as_bytes());
    }
    key
}

/// After the next run's `gone`, #general's window is forgotten, and
/// isn't kept for the run after.
fn goes_and_isn_t_kept(disk: &Disk, mut e: Engine) {
    assert!(e.messages().window(ch("general")).is_none());
    assert_eq!(e.messages().open(), None);
    e.poll(at(10) + SNAPSHOT_EVERY);
    assert!(
        !disk
            .snapshots()
            .iter()
            .any(|row| row.key == key(b'm', "general"))
    );
    let (e, _) = run(Status::Offline, 3, account(), disk);
    assert_eq!(e.messages().open(), None);
    assert!(seqs(&e, "general").is_empty());
}

#[test]
fn a_channel_refused_goes_with_what_was_kept() {
    let disk = Disk::default();
    first_run(&disk);
    let (mut e, script) = run(Status::Connecting, 2, account(), &disk);
    e.poll(at(1));
    script.take_sent();
    script.say(Event::Status(connected()));
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(2));
    let asked = script.take_sent();
    let (subscribing, _) = asked
        .iter()
        .find(|(_, c)| *c == subscribe(vec![ch("general")]))
        .expect("subscribed");
    script.say(Event::Reply(
        *subscribing,
        Ok(Reply::Messaging(MessagingReply::Subscribed {
            channels: Vec::new(),
            refused: vec![ch("general")],
        })),
    ));
    e.poll(at(10));
    goes_and_isn_t_kept(&disk, e);
}

#[test]
fn a_channel_archived_goes_with_what_was_kept() {
    let disk = Disk::default();
    first_run(&disk);
    let (mut e, script) = run(Status::Offline, 2, account(), &disk);
    script.say(Event::Pushed(Push::ChannelArchived(ChannelGone {
        workspace: id("acme"),
        channel: ch("general"),
    })));
    e.poll(at(10));
    goes_and_isn_t_kept(&disk, e);
}

/// An opened channel no kept list holds isn't opened again, and is kept
/// no more.
#[test]
fn only_channels_the_kept_lists_hold_open_again() {
    let disk = Disk::default();
    first_run(&disk);
    let opened = format!("[\"{}\",\"{}\"]", ch("general"), ch("stray"));
    disk.put_in(Table::Snapshots, key(b'o', ""), opened.as_bytes());

    let (mut e, _) = run(Status::Offline, 2, account(), &disk);
    assert_eq!(e.messages().wanted(), [ch("general")]);
    e.poll(at(1));
    e.poll(at(1) + SNAPSHOT_EVERY);
    let row = disk
        .snapshots()
        .into_iter()
        .find(|row| row.key == key(b'o', ""))
        .expect("the opened kept");
    assert_eq!(row.value, format!("[\"{}\"]", ch("general")).into_bytes());
}

/// What came back isn't written again: the next change is.
#[test]
fn a_restore_isn_t_written_again() {
    let disk = Disk::default();
    first_run(&disk);
    let (mut e, _) = run(Status::Offline, 2, account(), &disk);
    // Changed under it: a rewrite would put Acme back.
    disk.put_in(Table::Snapshots, key(b'r', ""), b"[]");
    e.poll(at(1));
    e.poll(at(1) + SNAPSHOT_EVERY);
    let rail = disk
        .snapshots()
        .into_iter()
        .find(|row| row.key == key(b'r', ""))
        .expect("the rail");
    assert_eq!(rail.value, b"[]");
}

#[test]
fn another_persons_are_never_shown() {
    let disk = Disk::default();
    first_run(&disk);
    let mut bob = account();
    let who: PersonId = id("bob");
    bob.principal.id = who.to_string();
    let (mut e, _) = run(Status::Offline, 2, bob, &disk);
    assert!(!e.opened_from_cache());
    assert!(e.workspaces().list().is_empty());
    assert_eq!(e.messages().open(), None);
    let update = e.poll(at(1));
    assert!(
        warnings(&update).iter().any(|w| w.contains("someone else")),
        "{update:?}"
    );
    assert!(disk.snapshots().is_empty(), "deleted unread");
}

#[test]
fn a_damaged_snapshot_is_dropped_and_the_rest_shown() {
    let disk = Disk::default();
    first_run(&disk);
    let mut window = ada().as_bytes().to_vec();
    window.push(b'w');
    window.extend_from_slice(ch("general").as_bytes());
    disk.put_in(Table::Snapshots, window.clone(), b"{\"messages\":7}");

    let (mut e, _) = run(Status::Offline, 2, account(), &disk);
    assert!(e.opened_from_cache(), "the rail came back");
    assert_eq!(e.messages().open(), Some(ch("general")));
    assert!(
        e.messages()
            .window(ch("general"))
            .is_some_and(|w| !w.is_loaded()),
        "no page from it: its newest is wanted"
    );
    let update = e.poll(at(1));
    assert!(
        warnings(&update)
            .iter()
            .any(|w| w.contains("can't be read")),
        "{update:?}"
    );
    assert!(
        !disk.snapshots().iter().any(|row| row.key == window),
        "gone"
    );
}

#[test]
fn signing_out_wipes_them() {
    let disk = Disk::default();
    first_run(&disk);
    let (mut e, _) = run(Status::Offline, 2, account(), &disk);
    assert!(e.opened_from_cache());
    e.handle(Intent::SignOut, at(1));
    assert!(disk.wiped());
    assert!(!e.opened_from_cache());
    assert!(e.workspaces().list().is_empty());
}

#[test]
fn sleeping_writes_them_at_once() {
    let disk = Disk::default();
    let (mut e, script) = run(connected(), 1, account(), &disk);
    script.say(Event::Pushed(Push::WorkspaceCreated(acme())));
    e.poll(at(1));
    assert!(disk.snapshots().is_empty());
    e.handle(Intent::Lifecycle(Lifecycle::Suspend), at(2));
    assert_eq!(disk.snapshots().len(), 2, "the rail and the opened (none)");
}

/// Ada's DM with Mei: two messages, the last Mei's.
fn with_mei() -> Dm {
    Dm {
        channel: ch("with-mei"),
        participants: vec![id("mei")],
        created_by: Some(id("mei")),
        created_at_ms: 1,
        last_seq: 2,
        last_message: Some(LastMessage {
            id: id("with-mei-2"),
            author: id("mei"),
            text: "message 2".into(),
            created_at_ms: 20,
            unreadable: false,
        }),
        activity_ms: 20,
        group: false,
        name: String::new(),
    }
}

/// Ada's first run: her DM list fetched, the DM with Mei open with two
/// messages; then written. No workspace at all.
fn first_run_with_a_dm(disk: &Disk) {
    let (mut e, script) = run(connected(), 1, account(), disk);
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(1));
    script.take_sent();
    let Outcome::Sent(fetch) = e.handle(Intent::Conversation(ConversationIntent::FetchDms), at(1))
    else {
        panic!("sent")
    };
    let page = DmPage {
        dms: vec![with_mei()],
        more: false,
    };
    script.say(Event::Reply(
        fetch,
        Ok(Reply::Conversation(ConversationReply::Dms(page))),
    ));
    e.poll(at(2));
    e.handle(
        Intent::OpenChannel {
            channel: ch("with-mei"),
        },
        at(3),
    );
    e.poll(at(3));
    let page = sent(&script, &history(ch("with-mei"), HistoryAnchor::Latest));
    script.say(Event::Reply(
        page,
        Ok(Reply::Messaging(MessagingReply::History(History {
            messages: (1..=2).map(|n| message("with-mei", n, id("mei"))).collect(),
            last_seq: 2,
            ..History::default()
        }))),
    ));
    e.poll(at(4));
    e.poll(at(4) + SNAPSHOT_EVERY);
    assert!(
        disk.snapshots().iter().any(|row| row.key == key(b'd', "")),
        "the DM list kept"
    );
}

#[test]
fn the_dms_and_a_dm_opened_come_back_offline() {
    let disk = Disk::default();
    first_run_with_a_dm(&disk);

    let (mut e, script) = run(Status::Offline, 2, account(), &disk);
    assert_eq!(e.dms().list(), [with_mei()]);
    assert!(
        e.dms().wanted() && !e.dms().loaded(),
        "fetched on connecting"
    );
    assert_eq!(
        e.messages().open(),
        Some(ch("with-mei")),
        "outside any list"
    );
    assert_eq!(seqs(&e, "with-mei"), [1, 2]);
    let update = e.poll(at(1));
    for topic in [
        Topic::Dms,
        Topic::Subscriptions,
        Topic::Messages(ch("with-mei")),
    ] {
        assert!(update.topics.contains(&topic), "{topic:?} shows");
    }
    assert!(warnings(&update).is_empty(), "{update:?}");

    // Connected: the list again, Mei's name and presence, the DM's resync.
    script.say(Event::Status(connected()));
    script.say(Event::Welcome(welcome(true)));
    e.poll(at(2));
    let asked: Vec<Command> = script.take_sent().into_iter().map(|(_, c)| c).collect();
    for command in [
        Command::Conversation(ConversationCommand::FetchDms(DmQuery::default())),
        profiles(vec![id("mei")]),
        subscribe_presence(vec![id("mei")]),
        subscribe(vec![ch("with-mei")]),
        Command::Messaging(MessagingCommand::FetchChannelDeltas {
            cursors: vec![ChannelCursor {
                channel: ch("with-mei"),
                last_seq: 2,
                open: true,
            }],
        }),
    ] {
        assert!(asked.contains(&command), "{command:?} in {asked:?}");
    }
}

#[test]
fn a_dm_left_isn_t_kept_nor_opened_again() {
    let disk = Disk::default();
    first_run_with_a_dm(&disk);
    let (mut e, script) = run(Status::Offline, 2, account(), &disk);
    script.say(Event::Pushed(Push::DmLeft {
        channel: ch("with-mei"),
    }));
    e.poll(at(1));
    assert!(e.dms().list().is_empty());
    assert_eq!(e.messages().open(), None, "its window goes with it");
    e.poll(at(1) + SNAPSHOT_EVERY);
    assert!(
        !disk.snapshots().iter().any(|row| row.key == key(b'd', "")),
        "an empty list isn't kept"
    );
    let (e, _) = run(Status::Offline, 3, account(), &disk);
    assert!(e.dms().list().is_empty());
    assert_eq!(e.messages().open(), None);
    assert!(
        !disk
            .snapshots()
            .iter()
            .any(|row| row.key == key(b'm', "with-mei"))
    );
}
