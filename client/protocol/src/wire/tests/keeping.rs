//! Saved and scheduled messages, drafts, held messages, a workspace's
//! numbers, typing and search in and out of the wire (C22).

use std::time::Duration;

use kizuna_client_core::backend::body::{Marks, Span};
use kizuna_client_core::backend::{
    Draft, DraftChange, DraftHead, DraftPushed, DraftUpdate, Formatted, FormattedLine, HeldMessage,
    HeldPage, HeldQuery, HeldStatus, MessageHit, MessageMatches, MessagingCommand, MessagingReply,
    SavedChange, SavedEntry, SavedItem, SavedPage, SavedQuery, SavedUpdate, ScheduledMessage,
    ScheduledStatus, SearchQuery, Typing, WorkspaceStats,
};
use kizuna_contract_envelope::Message as _;
use kizuna_contract_messaging::{self as messaging, drafts, held, saved, scheduled, search};
use kizuna_contract_messaging::{stats, typing};

use super::message_changes::{ADA, GENERAL, MESSAGE, OTHER, cmd, kept, said};
use super::*;

const SPACE: [u8; 16] = [7; 16];

#[test]
fn saving_and_reminders() {
    let save = cmd(MessagingCommand::SetSaved(SavedChange {
        channel: id(&GENERAL),
        message: id(&MESSAGE),
        saved: true,
        remind_at_ms: Some(5_000),
        done: false,
    }));
    let asked: saved::SetSaved = sent(&save, saved::SET_SAVED);
    assert_eq!((asked.saved, asked.remind_at_ms), (true, 5_000));
    let item = saved::SavedItem {
        channel_id: GENERAL.to_vec(),
        message_id: MESSAGE.to_vec(),
        remind_at_ms: 5_000,
        reminded_at_ms: 0,
        done_at_ms: 0,
        saved_at_ms: 1_000,
    };
    let kept_item = SavedItem {
        channel: id(&GENERAL),
        message: id(&MESSAGE),
        remind_at_ms: Some(5_000),
        reminded_at_ms: None,
        done_at_ms: None,
        saved_at_ms: 1_000,
    };
    let updated = saved::SavedUpdated {
        item: Some(item.clone()),
        removed: false,
        reminder: true,
    };
    let update = SavedUpdate {
        item: kept_item.clone(),
        removed: false,
        reminder: true,
    };
    assert_eq!(
        result(&save, yes(saved::SAVED_UPDATED_TYPE, &updated)),
        Ok(Reply::Messaging(MessagingReply::Saved(update.clone())))
    );
    assert_eq!(
        pushed(saved::SAVED_UPDATED, &updated.encode_to_vec()),
        Some(Push::SavedUpdated(update))
    );
    let list = cmd(MessagingCommand::FetchSaved(SavedQuery {
        done: false,
        before: Some((1_000, id(&OTHER))),
        limit: 0,
    }));
    let asked: saved::FetchSaved = sent(&list, saved::FETCH_SAVED);
    assert_eq!(asked.before_message_id, OTHER);
    let page = saved::SavedItems {
        entries: vec![saved::SavedEntry {
            item: Some(item),
            message: Some(said(7)),
        }],
        more: true,
    };
    assert_eq!(
        result(&list, yes(saved::SAVED_ITEMS_TYPE, &page)),
        Ok(Reply::Messaging(MessagingReply::SavedPage(SavedPage {
            entries: vec![SavedEntry {
                item: kept_item,
                message: Some(kept(7)),
            }],
            more: true,
        })))
    );
}

#[test]
fn scheduled_messages() {
    let schedule = cmd(MessagingCommand::ScheduleMessage {
        channel: id(&GENERAL),
        text: "later".into(),
        formatted: Some(Formatted {
            lines: vec![FormattedLine::paragraph(vec![Span::Text {
                text: "later".into(),
                marks: Marks {
                    bold: true,
                    ..Marks::default()
                },
            }])],
        }),
        send_at_ms: 9_000,
    });
    let asked: scheduled::ScheduleMessage = sent(&schedule, scheduled::SCHEDULE_MESSAGE);
    assert_eq!(asked.send_at_ms, 9_000);
    let body = asked.body.expect("its words");
    assert_eq!(body.text, "later");
    assert!(body.rich.is_some(), "with their formatting");
    let _: scheduled::RescheduleMessage = sent(
        &cmd(MessagingCommand::RescheduleMessage {
            id: id(&OTHER),
            send_at_ms: 9_500,
        }),
        scheduled::RESCHEDULE_MESSAGE,
    );
    let _: scheduled::CancelScheduledMessage = sent(
        &cmd(MessagingCommand::CancelScheduledMessage { id: id(&OTHER) }),
        scheduled::CANCEL_SCHEDULED_MESSAGE,
    );
    let waiting = scheduled::ScheduledMessage {
        id: OTHER.to_vec(),
        channel_id: GENERAL.to_vec(),
        body: Some(messaging::Body {
            text: "later".into(),
            rich: None,
        }),
        send_at_ms: 9_000,
        status: scheduled::ScheduledStatus::Failed.into(),
        message_id: Vec::new(),
        failure: scheduled::FAILED_GAVE_UP.into(),
        created_at_ms: 1_000,
    };
    let kept_waiting = ScheduledMessage {
        id: id(&OTHER),
        channel: id(&GENERAL),
        text: Some("later".into()),
        send_at_ms: 9_000,
        status: ScheduledStatus::Failed,
        message: None,
        failure: scheduled::FAILED_GAVE_UP.into(),
        created_at_ms: 1_000,
    };
    let updated = scheduled::ScheduledUpdated {
        scheduled: Some(waiting.clone()),
    };
    assert_eq!(
        result(&schedule, yes(scheduled::SCHEDULED_UPDATED_TYPE, &updated)),
        Ok(Reply::Messaging(MessagingReply::Scheduled(
            kept_waiting.clone()
        )))
    );
    assert_eq!(
        pushed(scheduled::SCHEDULED_UPDATED, &updated.encode_to_vec()),
        Some(Push::ScheduledUpdated(kept_waiting.clone()))
    );
    let list = cmd(MessagingCommand::FetchScheduled);
    let _: scheduled::FetchScheduled = sent(&list, scheduled::FETCH_SCHEDULED);
    let all = scheduled::ScheduledMessages {
        scheduled: vec![waiting],
    };
    assert_eq!(
        result(&list, yes(scheduled::SCHEDULED_MESSAGES_TYPE, &all)),
        Ok(Reply::Messaging(MessagingReply::ScheduledList(vec![
            kept_waiting
        ])))
    );
}

#[test]
fn drafts_sync_as_updates() {
    let update = cmd(MessagingCommand::UpdateDraft(DraftChange {
        channel: id(&GENERAL),
        update: vec![1, 2, 3],
        replaces_seq: 0,
        clear: false,
    }));
    let asked: messaging::UpdateDraft = sent(&update, drafts::UPDATE_DRAFT);
    assert_eq!(asked.update, [1, 2, 3]);
    let saved = messaging::DraftSaved {
        seq: 4,
        compact: true,
    };
    assert_eq!(
        result(&update, yes(drafts::DRAFT_SAVED_TYPE, &saved)),
        Ok(Reply::Messaging(MessagingReply::DraftSaved {
            seq: 4,
            compact: true,
        }))
    );
    let head = messaging::DraftHead {
        channel_id: GENERAL.to_vec(),
        workspace_id: SPACE.to_vec(),
        last_seq: 4,
        cleared_seq: 0,
        empty: false,
        updated_at_ms: 1_000,
    };
    let kept_head = DraftHead {
        channel: id(&GENERAL),
        workspace: Some(id(&SPACE)),
        last_seq: 4,
        cleared_seq: 0,
        empty: false,
        updated_at_ms: 1_000,
    };
    let heads = cmd(MessagingCommand::FetchDrafts);
    let _: messaging::FetchDrafts = sent(&heads, drafts::FETCH_DRAFTS);
    let list = messaging::Drafts {
        drafts: vec![head.clone()],
    };
    assert_eq!(
        result(&heads, yes(drafts::DRAFTS_TYPE, &list)),
        Ok(Reply::Messaging(MessagingReply::Drafts(vec![kept_head])))
    );
    let one = cmd(MessagingCommand::FetchDraft {
        channel: id(&GENERAL),
        after_seq: 2,
    });
    let asked: messaging::FetchDraft = sent(&one, drafts::FETCH_DRAFT);
    assert_eq!(asked.after_seq, 2);
    let draft = messaging::Draft {
        head: Some(head),
        updates: vec![messaging::DraftUpdate {
            seq: 3,
            update: vec![9],
        }],
    };
    assert_eq!(
        result(&one, yes(drafts::DRAFT_TYPE, &draft)),
        Ok(Reply::Messaging(MessagingReply::Draft(Draft {
            head: Some(kept_head),
            updates: vec![DraftUpdate {
                seq: 3,
                update: vec![9],
            }],
        })))
    );
    let pushed_update = messaging::DraftUpdated {
        channel_id: GENERAL.to_vec(),
        seq: 5,
        update: vec![7],
        replaces_seq: 4,
        cleared: false,
    };
    assert_eq!(
        pushed(drafts::DRAFT_UPDATED, &pushed_update.encode_to_vec()),
        Some(Push::DraftUpdated(DraftPushed {
            channel: id(&GENERAL),
            seq: 5,
            update: vec![7],
            replaces_seq: 4,
            cleared: false,
        }))
    );
}

#[test]
fn held_messages_numbers_typing_and_search() {
    let page = cmd(MessagingCommand::FetchHeldMessages(HeldQuery {
        workspace: id(&SPACE),
        after: None,
        limit: 0,
    }));
    let _: held::FetchHeldMessages = sent(&page, held::FETCH_HELD_MESSAGES);
    let one = held::HeldMessage {
        id: OTHER.to_vec(),
        workspace_id: SPACE.to_vec(),
        channel_id: GENERAL.to_vec(),
        author_id: ADA.to_vec(),
        body: Some(messaging::Body {
            text: "hmm".into(),
            rich: None,
        }),
        matched: "hmm".into(),
        status: held::HeldStatus::Pending.into(),
        held_at_ms: 1_000,
        ..held::HeldMessage::default()
    };
    let kept_one = HeldMessage {
        id: id(&OTHER),
        workspace: id(&SPACE),
        channel: id(&GENERAL),
        author: id(&ADA),
        text: Some("hmm".into()),
        reply_to: None,
        matched: "hmm".into(),
        status: HeldStatus::Pending,
        held_at_ms: 1_000,
        decided_by: None,
        decided_at_ms: None,
        reason: String::new(),
        message: None,
    };
    let list = held::HeldMessages {
        held: vec![one.clone()],
        more: false,
        total: 1,
    };
    assert_eq!(
        result(&page, yes(held::HELD_MESSAGES_TYPE, &list)),
        Ok(Reply::Messaging(MessagingReply::HeldPage(HeldPage {
            held: vec![kept_one.clone()],
            more: false,
            total: 1,
        })))
    );
    let review = cmd(MessagingCommand::ReviewHeldMessage {
        id: id(&OTHER),
        approve: true,
        reason: String::new(),
    });
    let asked: held::ReviewHeldMessage = sent(&review, held::REVIEW_HELD_MESSAGE);
    assert!(asked.approve);
    assert_eq!(
        result(&review, yes(held::HELD_MESSAGE_TYPE, &one)),
        Ok(Reply::Messaging(MessagingReply::Held(Box::new(
            kept_one.clone()
        ))))
    );
    assert_eq!(
        pushed(held::HELD_MESSAGE_UPDATED, &one.encode_to_vec()),
        Some(Push::HeldMessageUpdated(Box::new(kept_one)))
    );

    let numbers = cmd(MessagingCommand::FetchWorkspaceStats {
        workspace: id(&SPACE),
    });
    let _: messaging::FetchWorkspaceStats = sent(&numbers, stats::FETCH_WORKSPACE_STATS);
    let counted = messaging::WorkspaceStats {
        workspace_id: SPACE.to_vec(),
        messages_this_week: 120,
        channel_count: 4,
        member_count: 9,
        as_of_ms: 2_000,
    };
    assert_eq!(
        result(&numbers, yes(stats::WORKSPACE_STATS_TYPE, &counted)),
        Ok(Reply::Messaging(MessagingReply::WorkspaceStats(
            WorkspaceStats {
                workspace: id(&SPACE),
                messages_this_week: 120,
                channel_count: 4,
                member_count: 9,
                as_of_ms: 2_000,
            }
        )))
    );

    let typing_now = cmd(MessagingCommand::StartTyping {
        channel: id(&GENERAL),
    });
    let _: typing::StartTyping = sent(&typing_now, typing::START_TYPING);
    assert_eq!(
        result(
            &typing_now,
            yes("type.googleapis.com/google.protobuf.Empty", &())
        ),
        Ok(Reply::Messaging(MessagingReply::Typed))
    );
    let started = typing::TypingStarted {
        channel_id: GENERAL.to_vec(),
        principal_id: ADA.to_vec(),
        expires_in_ms: 6_000,
    };
    assert_eq!(
        pushed(typing::TYPING_STARTED, &started.encode_to_vec()),
        Some(Push::TypingStarted(Typing {
            channel: id(&GENERAL),
            person: id(&ADA),
            expires_in: Duration::from_secs(6),
        }))
    );

    let find = cmd(MessagingCommand::SearchMessages(SearchQuery {
        query: "hi".into(),
        ..SearchQuery::default()
    }));
    let asked: search::SearchMessages = sent(&find, search::SEARCH_MESSAGES);
    assert_eq!(asked.query, "hi");
    let found = search::MessageMatches {
        hits: vec![search::MessageHit {
            message: Some(said(7)),
            snippet: "hi".into(),
            highlights: vec![search::Highlight { start: 0, end: 2 }],
            channel_id: GENERAL.to_vec(),
        }],
        next_cursor: String::new(),
    };
    assert_eq!(
        result(&find, yes(search::MESSAGE_MATCHES_TYPE, &found)),
        Ok(Reply::Messaging(MessagingReply::Matches(MessageMatches {
            hits: vec![MessageHit {
                message: kept(7),
                snippet: "hi".into(),
                highlights: vec![(0, 2)],
                channel: id(&GENERAL),
            }],
            next_cursor: None,
        })))
    );
}
