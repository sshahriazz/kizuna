//! Forums (slice 9.5): the grid, a forum's tags, and a post's title, tags
//! and pin. Changes go to the forum's subscribers here who can see it. A
//! post is made by its first message (`messaging.send_message` with
//! `new_post`; [`channels::deliver`] tells `conversation.thread_created`).
//! Split from [`super`] to keep it small.

use kizuna_contract_conversation::Message as _;
use kizuna_contract_conversation::forums::{
    FORUM_POST_UPDATED, FORUM_POST_UPDATED_TYPE, FORUM_POSTS_TYPE, FORUM_TAGS_TYPE,
    FORUM_TAGS_UPDATED, FetchForumPosts, SetForumTags, UpdateForumPost,
};
use kizuna_contract_envelope::{Command, v1::reply};
use uuid::Uuid;

use super::{Commands, invalid, ok, refused, signed_in};
#[cfg(doc)]
use crate::gateway::channels;
use crate::gateway::registry::Push;
use crate::workspaces;

/// Tells forum `forum`'s subscribers here who can see it `kind`.
async fn tell_forum(commands: &Commands, (workspace, forum): (Uuid, Uuid), push: &Push) {
    let listeners = commands
        .workspaces
        .listeners(Some(workspace), forum, &commands.sessions.principals())
        .await;
    commands
        .sessions
        .publish_to_subscribed(forum, &listeners, push);
}

/// `conversation.fetch_forum_posts` (see the forum): a page of posts.
pub(super) async fn fetch_forum_posts(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = FetchForumPosts::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .fetch_forum_posts(caller.principal, &asked)
        .await
    {
        Ok(page) => ok(FORUM_POSTS_TYPE, page.encode_to_vec()),
        Err(err) => refused(&err),
    }
}

/// `conversation.set_forum_tags` (manage the forum): its tags now.
pub(super) async fn set_forum_tags(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = SetForumTags::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .set_forum_tags(caller.principal, &asked)
        .await
    {
        Ok((tags, changed, workspace)) => {
            let payload = tags.encode_to_vec();
            if changed && let Ok(forum) = Uuid::from_slice(&tags.channel_id) {
                let push = Push::new(FORUM_TAGS_UPDATED, payload.clone());
                tell_forum(commands, (workspace, forum), &push).await;
            }
            ok(FORUM_TAGS_TYPE, payload)
        }
        Err(err) => refused(&err),
    }
}

/// `conversation.update_forum_post` (its author or the forum's managers;
/// a pin, the managers): the post now.
pub(super) async fn update_forum_post(command: &Command, commands: &Commands) -> reply::Result {
    let caller = match signed_in(commands) {
        Ok(caller) => caller,
        Err(refused) => return refused,
    };
    let Ok(asked) = UpdateForumPost::decode(command.payload.as_slice()) else {
        return invalid(workspaces::MALFORMED);
    };
    match commands
        .workspaces
        .update_forum_post(caller.principal, &asked)
        .await
    {
        Ok((post, changed, workspace)) => {
            let payload = post.encode_to_vec();
            if changed && let Ok(forum) = Uuid::from_slice(&post.channel_id) {
                let push = Push::new(FORUM_POST_UPDATED, payload.clone());
                tell_forum(commands, (workspace, forum), &push).await;
            }
            ok(FORUM_POST_UPDATED_TYPE, payload)
        }
        Err(err) => refused(&err),
    }
}
