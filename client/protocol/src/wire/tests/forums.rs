//! Forums in and out of the wire (C21).

use kizuna_client_core::backend::{
    ConversationCommand, ConversationReply, ForumCursor, ForumPage, ForumPost, ForumPostChange,
    ForumPostUpdated, ForumQuery, ForumSort, ForumTag, ForumTags, TagDraft,
};
use kizuna_contract_conversation::forums;
use kizuna_contract_envelope::Message as _;

use super::talk::{BUG, GENERAL, THREAD, app_last, app_thread, wire_last, wire_thread};
use super::*;

fn conv(command: ConversationCommand) -> Command {
    Command::Conversation(command)
}

fn wire_post() -> forums::ForumPost {
    forums::ForumPost {
        thread: Some(wire_thread()),
        title: "Dark mode".into(),
        tag_ids: vec![BUG.to_vec()],
        pinned_at_ms: 0,
        reply_count: 1,
        last_activity_ms: 80,
        votes: 2,
        recent_author_ids: Vec::new(),
        last_message_seq: 2,
        first: Some(wire_last()),
    }
}

fn app_post() -> ForumPost {
    ForumPost {
        thread: app_thread(),
        title: "Dark mode".into(),
        tags: vec![id(&BUG)],
        pinned_at_ms: None,
        reply_count: 1,
        last_activity_ms: 80,
        votes: 2,
        recent_authors: Vec::new(),
        last_message_seq: 2,
        first: Some(app_last()),
    }
}

#[test]
fn forums_go_out_and_come_back() {
    let fetch = conv(ConversationCommand::FetchForumPosts(ForumQuery {
        sort: ForumSort::Votes,
        tags: vec![id(&BUG)],
        after: Some(ForumCursor {
            pinned: false,
            key: 2,
            post: id(&THREAD),
        }),
        limit: 5,
        ..ForumQuery::first(id(&GENERAL))
    }));
    let asked: forums::FetchForumPosts = sent(&fetch, forums::FETCH_FORUM_POSTS);
    assert_eq!(
        asked,
        forums::FetchForumPosts {
            channel_id: GENERAL.to_vec(),
            sort: ForumSort::Votes.into(),
            tag_ids: vec![BUG.to_vec()],
            after: Some(forums::ForumCursor {
                pinned: false,
                key: 2,
                post_id: THREAD.to_vec(),
            }),
            limit: 5,
        }
    );
    let wire_tag = forums::ForumTag {
        id: BUG.to_vec(),
        channel_id: GENERAL.to_vec(),
        name: "Bug".into(),
        emoji: "🐞".into(),
        position: 0,
    };
    let tag = ForumTag {
        id: id(&BUG),
        channel: id(&GENERAL),
        name: "Bug".into(),
        emoji: "🐞".into(),
        position: 0,
    };
    let page = forums::ForumPosts {
        posts: vec![wire_post()],
        tags: vec![wire_tag.clone()],
        next: Some(forums::ForumCursor {
            pinned: true,
            key: 80,
            post_id: THREAD.to_vec(),
        }),
    };
    assert_eq!(
        result(&fetch, yes(forums::FORUM_POSTS_TYPE, &page)),
        Ok(Reply::Conversation(ConversationReply::ForumPosts(
            ForumPage {
                posts: vec![app_post()],
                tags: vec![tag.clone()],
                next: Some(ForumCursor {
                    pinned: true,
                    key: 80,
                    post: id(&THREAD),
                }),
            }
        )))
    );

    let set = conv(ConversationCommand::SetForumTags {
        forum: id(&GENERAL),
        tags: vec![
            TagDraft {
                id: Some(id(&BUG)),
                name: "Bug".into(),
                emoji: "🐞".into(),
            },
            TagDraft {
                id: None,
                name: "Idea".into(),
                emoji: String::new(),
            },
        ],
    });
    let asked: forums::SetForumTags = sent(&set, forums::SET_FORUM_TAGS);
    let drafts: Vec<(Vec<u8>, &str)> = asked
        .tags
        .iter()
        .map(|t| (t.id.clone(), t.name.as_str()))
        .collect();
    assert_eq!(drafts, [(BUG.to_vec(), "Bug"), (Vec::new(), "Idea")]);
    let now = forums::ForumTags {
        channel_id: GENERAL.to_vec(),
        tags: vec![wire_tag],
    };
    let want = ForumTags {
        forum: id(&GENERAL),
        tags: vec![tag],
    };
    assert_eq!(
        result(&set, yes(forums::FORUM_TAGS_TYPE, &now)),
        Ok(Reply::Conversation(ConversationReply::ForumTags(
            want.clone()
        )))
    );
    assert_eq!(
        pushed(forums::FORUM_TAGS_UPDATED, &now.encode_to_vec()),
        Some(Push::ForumTagsUpdated(want))
    );

    let mut change = ForumPostChange::of(id(&THREAD));
    change.pinned = Some(true);
    let update = conv(ConversationCommand::UpdateForumPost(change));
    let asked: forums::UpdateForumPost = sent(&update, forums::UPDATE_FORUM_POST);
    assert_eq!(
        asked,
        forums::UpdateForumPost {
            post_id: THREAD.to_vec(),
            title: None,
            tags: None,
            pinned: Some(true),
        },
        "tags unset: kept"
    );
    let mut clear = ForumPostChange::of(id(&THREAD));
    clear.tags = Some(Vec::new());
    let asked: forums::UpdateForumPost = sent(
        &conv(ConversationCommand::UpdateForumPost(clear)),
        forums::UPDATE_FORUM_POST,
    );
    assert_eq!(asked.tags, Some(forums::TagIds::default()), "cleared");
    let changed = forums::ForumPostUpdated {
        channel_id: GENERAL.to_vec(),
        post_id: THREAD.to_vec(),
        title: "Dark mode".into(),
        tag_ids: Vec::new(),
        pinned_at_ms: 90,
    };
    let want = ForumPostUpdated {
        forum: id(&GENERAL),
        post: id(&THREAD),
        title: "Dark mode".into(),
        tags: Vec::new(),
        pinned_at_ms: Some(90),
    };
    assert_eq!(
        result(&update, yes(forums::FORUM_POST_UPDATED_TYPE, &changed)),
        Ok(Reply::Conversation(ConversationReply::ForumPostUpdated(
            want.clone()
        )))
    );
    assert_eq!(
        pushed(forums::FORUM_POST_UPDATED, &changed.encode_to_vec()),
        Some(Push::ForumPostUpdated(want))
    );

    let made = forums::ThreadCreated {
        post: Some(wire_post()),
    };
    assert_eq!(
        pushed(forums::THREAD_CREATED, &made.encode_to_vec()),
        Some(Push::ForumPostCreated(Box::new(app_post())))
    );
    let threadless = forums::ThreadCreated {
        post: Some(forums::ForumPost {
            thread: None,
            ..wire_post()
        }),
    };
    assert_eq!(
        pushed(forums::THREAD_CREATED, &threadless.encode_to_vec()),
        None
    );
}
