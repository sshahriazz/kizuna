//! DMs and groups, and threads, in and out of the wire (C21); forums'
//! tests share these.

use kizuna_client_core::backend::{
    ConversationCommand, ConversationReply, Dm, DmPage, DmQuery, FollowedThread, FollowedThreads,
    LastMessage, Thread, ThreadFollowing, ThreadsQuery,
};
use kizuna_contract_conversation::{self as conversation, group_dms, threads};
use kizuna_contract_envelope::Message as _;

use super::*;

pub(super) const ME: [u8; 16] = [1; 16];
pub(super) const MEI: [u8; 16] = [2; 16];
pub(super) const ROOM: [u8; 16] = [3; 16];
pub(super) const SPACE: [u8; 16] = [4; 16];
pub(super) const GENERAL: [u8; 16] = [5; 16];
pub(super) const ROOT: [u8; 16] = [6; 16];
pub(super) const THREAD: [u8; 16] = [8; 16];
pub(super) const BUG: [u8; 16] = [10; 16];

fn conv(command: ConversationCommand) -> Command {
    Command::Conversation(command)
}

pub(super) fn wire_last() -> conversation::LastMessage {
    conversation::LastMessage {
        id: ROOT.to_vec(),
        author_id: MEI.to_vec(),
        text: "Lunch?".into(),
        created_at_ms: 50,
        unreadable: false,
    }
}

pub(super) fn app_last() -> LastMessage {
    LastMessage {
        id: id(&ROOT),
        author: id(&MEI),
        text: "Lunch?".into(),
        created_at_ms: 50,
        unreadable: false,
    }
}

fn wire_dm() -> conversation::Dm {
    conversation::Dm {
        channel_id: ROOM.to_vec(),
        participant_ids: vec![MEI.to_vec()],
        created_by: ME.to_vec(),
        created_at_ms: 10,
        last_seq: 4,
        last_message: Some(wire_last()),
        activity_ms: 50,
        group: false,
        name: String::new(),
    }
}

fn app_dm() -> Dm {
    Dm {
        channel: id(&ROOM),
        participants: vec![id(&MEI)],
        created_by: Some(id(&ME)),
        created_at_ms: 10,
        last_seq: 4,
        last_message: Some(app_last()),
        activity_ms: 50,
        group: false,
        name: String::new(),
    }
}

#[test]
fn dms_and_groups_go_out_and_come_back() {
    let open = conv(ConversationCommand::OpenDm {
        people: vec![id(&MEI)],
    });
    let asked: conversation::OpenDm = sent(&open, conversation::OPEN_DM);
    assert_eq!(asked.principal_ids, [MEI.to_vec()]);
    assert_eq!(
        result(&open, yes(conversation::DM_TYPE, &wire_dm())),
        Ok(Reply::Conversation(ConversationReply::Dm(app_dm())))
    );
    assert_eq!(
        result(&open, yes(conversation::DMS_TYPE, &wire_dm())),
        Err(BackendError::NotUnderstood)
    );

    let fetch = conv(ConversationCommand::FetchDms(DmQuery {
        query: "mei".into(),
        limit: 20,
        after: Some((id(&ROOM), 50)),
    }));
    let asked: conversation::FetchDms = sent(&fetch, conversation::FETCH_DMS);
    assert_eq!(
        asked,
        conversation::FetchDms {
            query: "mei".into(),
            limit: 20,
            after_channel_id: ROOM.to_vec(),
            after_activity_ms: 50,
        }
    );
    let first: conversation::FetchDms = sent(
        &conv(ConversationCommand::FetchDms(DmQuery::default())),
        conversation::FETCH_DMS,
    );
    assert!(first.after_channel_id.is_empty() && first.after_activity_ms == 0);
    let page = conversation::Dms {
        dms: vec![wire_dm()],
        more: true,
    };
    assert_eq!(
        result(&fetch, yes(conversation::DMS_TYPE, &page)),
        Ok(Reply::Conversation(ConversationReply::Dms(DmPage {
            dms: vec![app_dm()],
            more: true,
        })))
    );
    let mut broken = page;
    broken.dms[0].participant_ids.push(vec![0; 3]);
    assert_eq!(
        result(&fetch, yes(conversation::DMS_TYPE, &broken)),
        Err(BackendError::NotUnderstood),
        "a bad id"
    );

    let add = conv(ConversationCommand::AddToGroupDm {
        channel: id(&ROOM),
        people: vec![id(&ME), id(&MEI)],
    });
    let asked: group_dms::AddToGroupDm = sent(&add, group_dms::ADD_TO_GROUP_DM);
    assert_eq!(asked.principal_ids, [ME.to_vec(), MEI.to_vec()]);
    let rename = conv(ConversationCommand::RenameGroupDm {
        channel: id(&ROOM),
        name: "Plans".into(),
    });
    let asked: group_dms::RenameGroupDm = sent(&rename, group_dms::RENAME_GROUP_DM);
    assert_eq!(
        (asked.channel_id, asked.name.as_str()),
        (ROOM.to_vec(), "Plans")
    );
    let group = conversation::Dm {
        group: true,
        name: "Plans".into(),
        ..wire_dm()
    };
    for command in [&add, &rename] {
        let Ok(Reply::Conversation(ConversationReply::Dm(dm))) =
            result(command, yes(conversation::DM_TYPE, &group))
        else {
            panic!("the group")
        };
        assert!(dm.group && dm.name == "Plans");
    }
    let leave = conv(ConversationCommand::LeaveGroupDm { channel: id(&ROOM) });
    let asked: group_dms::LeaveGroupDm = sent(&leave, group_dms::LEAVE_GROUP_DM);
    assert_eq!(asked.channel_id, ROOM.to_vec());
    // The server's yes is empty (`google.protobuf.Empty`).
    assert_eq!(
        result(
            &leave,
            Some(reply::Result::Ok(kizuna_contract_envelope::Any {
                type_url: "type.googleapis.com/google.protobuf.Empty".into(),
                value: Vec::new(),
            }))
        ),
        Ok(Reply::Conversation(ConversationReply::LeftDm {
            channel: id(&ROOM)
        }))
    );

    let updated = group_dms::DmUpdated { dm: Some(group) }.encode_to_vec();
    let Some(Push::DmUpdated(dm)) = pushed(group_dms::DM_UPDATED, &updated) else {
        panic!("the group, pushed")
    };
    assert!(dm.group);
    assert_eq!(
        pushed(
            group_dms::DM_UPDATED,
            &group_dms::DmUpdated::default().encode_to_vec()
        ),
        None,
        "no DM"
    );
    let left = group_dms::DmLeft {
        channel_id: ROOM.to_vec(),
    };
    assert_eq!(
        pushed(group_dms::DM_LEFT, &left.encode_to_vec()),
        Some(Push::DmLeft { channel: id(&ROOM) })
    );
    assert_eq!(pushed(group_dms::DM_LEFT, b"\xff"), None);
}

pub(super) fn wire_thread() -> threads::Thread {
    threads::Thread {
        id: THREAD.to_vec(),
        channel_id: GENERAL.to_vec(),
        root_message_id: ROOT.to_vec(),
        workspace_id: SPACE.to_vec(),
        created_by: ME.to_vec(),
        created_at_ms: 60,
        following: true,
    }
}

pub(super) fn app_thread() -> Thread {
    Thread {
        id: id(&THREAD),
        channel: id(&GENERAL),
        root: Some(id(&ROOT)),
        workspace: Some(id(&SPACE)),
        created_by: Some(id(&ME)),
        created_at_ms: 60,
        following: true,
    }
}

#[test]
fn threads_go_out_and_come_back() {
    let create = conv(ConversationCommand::CreateThread {
        channel: id(&GENERAL),
        message: id(&ROOT),
    });
    let asked: threads::CreateThread = sent(&create, threads::CREATE_THREAD);
    assert_eq!(
        (asked.channel_id, asked.message_id),
        (GENERAL.to_vec(), ROOT.to_vec())
    );
    assert_eq!(
        result(&create, yes(threads::THREAD_TYPE, &wire_thread())),
        Ok(Reply::Conversation(ConversationReply::Thread(app_thread())))
    );

    let follow = conv(ConversationCommand::SetThreadFollowing {
        thread: id(&THREAD),
        following: false,
    });
    let asked: threads::SetThreadFollowing = sent(&follow, threads::SET_THREAD_FOLLOWING);
    assert!(!asked.following);
    let now = threads::ThreadFollowing {
        thread_id: THREAD.to_vec(),
        following: false,
    };
    let want = ThreadFollowing {
        thread: id(&THREAD),
        following: false,
    };
    assert_eq!(
        result(&follow, yes(threads::THREAD_FOLLOWING_TYPE, &now)),
        Ok(Reply::Conversation(ConversationReply::ThreadFollowing(
            want
        )))
    );
    assert_eq!(
        pushed(threads::CHANNEL_MEMBER_UPDATED, &now.encode_to_vec()),
        Some(Push::ThreadFollowing(want))
    );

    // By their ids (G86).
    let by_id = conv(ConversationCommand::FetchThreads {
        threads: vec![id(&THREAD), id(&GENERAL)],
    });
    let asked: threads::FetchThreads = sent(&by_id, threads::FETCH_THREADS);
    assert_eq!(asked.thread_ids, [THREAD.to_vec(), GENERAL.to_vec()]);
    let found = threads::Threads {
        threads: vec![wire_thread()],
    };
    assert_eq!(
        result(&by_id, yes(threads::THREADS_TYPE, &found)),
        Ok(Reply::Conversation(ConversationReply::Threads(vec![
            app_thread()
        ])))
    );

    let inbox = conv(ConversationCommand::FetchFollowedThreads(ThreadsQuery {
        workspace: Some(id(&SPACE)),
        before: Some((60, id(&THREAD))),
        limit: 10,
    }));
    let asked: threads::FetchFollowedThreads = sent(&inbox, threads::FETCH_FOLLOWED_THREADS);
    assert_eq!(
        asked,
        threads::FetchFollowedThreads {
            workspace_id: SPACE.to_vec(),
            before_activity_ms: 60,
            before_thread_id: THREAD.to_vec(),
            limit: 10,
        }
    );
    let page = threads::FollowedThreads {
        threads: vec![threads::FollowedThread {
            thread: Some(wire_thread()),
            reply_count: 2,
            last_reply_at_ms: 70,
            recent_author_ids: vec![MEI.to_vec()],
            last_message_seq: 3,
            last_read_seq: 1,
            unread: true,
            activity_ms: 70,
            root: Some(wire_last()),
        }],
        more: false,
        unread_count: 1,
    };
    assert_eq!(
        result(&inbox, yes(threads::FOLLOWED_THREADS_TYPE, &page)),
        Ok(Reply::Conversation(ConversationReply::FollowedThreads(
            FollowedThreads {
                threads: vec![FollowedThread {
                    thread: app_thread(),
                    reply_count: 2,
                    last_reply_at_ms: 70,
                    recent_authors: vec![id(&MEI)],
                    last_message_seq: 3,
                    last_read_seq: 1,
                    unread: true,
                    activity_ms: 70,
                    root: Some(app_last()),
                }],
                more: false,
                unread_count: 1,
            }
        )))
    );
    let mut rowless = page;
    rowless.threads[0].thread = None;
    assert_eq!(
        result(&inbox, yes(threads::FOLLOWED_THREADS_TYPE, &rowless)),
        Err(BackendError::NotUnderstood),
        "a row without its thread"
    );
}
