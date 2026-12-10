//! Conversation's commands about forums: a forum's posts, its tags, and
//! changing a post. Posts are made by their first message
//! ([`forum_post`]: `messaging.send_message` with the post's title).

use kizuna_client_core::backend::{
    ChannelId, ChannelKind, ConversationCommand, ConversationReply, ErrorCode, ForumPage,
    ForumPostChange, ForumQuery, ForumTag, TagDraft, WorkspaceKind,
};
use kizuna_contract_conversation::forums;

use super::{channel_named, channels, create, forum_post, sorted, unknown};
use crate::Failure;
use crate::world::World;
use crate::{Scenario, ensure, same, want};

pub(super) const SCENARIOS: &[Scenario] = &[
    Scenario {
        name: "fetch_forum_posts",
        covers: &[forums::FETCH_FORUM_POSTS],
        run: fetch_forum_posts,
    },
    Scenario {
        name: "set_forum_tags",
        covers: &[forums::SET_FORUM_TAGS],
        run: set_forum_tags,
    },
    Scenario {
        name: "update_forum_post",
        covers: &[forums::UPDATE_FORUM_POST],
        run: update_forum_post,
    },
];

/// A forum, #ideas, in a new team of the person's, and the team's
/// #general (not a forum).
fn a_forum(w: &mut dyn World) -> Result<(ChannelId, ChannelId), Failure> {
    let team = create(w, "Studio", WorkspaceKind::Team)?;
    let made = w.me().conversation(ConversationCommand::CreateChannel {
        workspace: team.id,
        name: "ideas".into(),
        kind: ChannelKind::Forum,
        category: None,
        private: false,
        topic: String::new(),
        members: Vec::new(),
    })?;
    let forum = want!(made, ConversationReply::ChannelCreated(c) => c.id);
    Ok((forum, channel_named(&channels(w, team.id)?, "general")?))
}

fn draft(name: &str) -> TagDraft {
    TagDraft {
        id: None,
        name: name.into(),
        emoji: String::new(),
    }
}

fn set(forum: ChannelId, tags: Vec<TagDraft>) -> ConversationCommand {
    ConversationCommand::SetForumTags { forum, tags }
}

/// `forum`'s tags once set to `drafts`.
fn tags(
    w: &mut dyn World,
    forum: ChannelId,
    drafts: Vec<TagDraft>,
) -> Result<Vec<ForumTag>, Failure> {
    let set = w.me().conversation(set(forum, drafts))?;
    let tags = want!(set, ConversationReply::ForumTags(t) => t);
    same!(tags.forum, forum, "the forum's tags");
    Ok(tags.tags)
}

fn page(w: &mut dyn World, query: ForumQuery) -> Result<ForumPage, Failure> {
    let fetched = w
        .me()
        .conversation(ConversationCommand::FetchForumPosts(query))?;
    Ok(want!(fetched, ConversationReply::ForumPosts(page) => page))
}

fn posts(page: &ForumPage) -> Vec<ChannelId> {
    page.posts.iter().map(|p| p.thread.id).collect()
}

fn fetch_forum_posts(w: &mut dyn World) -> Result<(), Failure> {
    let me = w.my_id();
    let (forum, general) = a_forum(w)?;
    same!(
        page(w, ForumQuery::first(forum))?,
        ForumPage::default(),
        "a new forum: no posts, no tags"
    );
    let dark = forum_post(w, forum, "Dark mode")?;
    let offline = forum_post(w, forum, "Offline")?;
    let all = page(w, ForumQuery::first(forum))?;
    same!(
        (sorted(posts(&all)), all.next),
        (sorted(vec![dark, offline]), None),
        "both, on one page"
    );
    let of_dark = all
        .posts
        .iter()
        .find(|p| p.thread.id == dark)
        .ok_or_else(|| Failure::new("Dark mode not on the page"))?;
    same!(
        (
            of_dark.title.as_str(),
            of_dark.thread.channel,
            of_dark.thread.created_by,
            of_dark.tags.len(),
            of_dark.pinned_at_ms,
            of_dark.reply_count
        ),
        ("Dark mode", forum, Some(me), 0, None::<i64>, 0),
        "the post"
    );
    let one = page(
        w,
        ForumQuery {
            limit: 1,
            ..ForumQuery::first(forum)
        },
    )?;
    ensure!(
        one.posts.len() == 1 && one.next.is_some(),
        "a page of one, more after it: {one:?}"
    );
    let rest = page(
        w,
        ForumQuery {
            after: one.next,
            ..ForumQuery::first(forum)
        },
    )?;
    same!(
        ([posts(&one), posts(&rest)].concat(), rest.next),
        (posts(&all), None),
        "the pages, in the forum's order"
    );
    let bug = tags(w, forum, vec![draft("Bug")])?;
    let bug = bug
        .first()
        .map(|t| t.id)
        .ok_or_else(|| Failure::new("no Bug tag"))?;
    let tagged = page(
        w,
        ForumQuery {
            tags: vec![bug],
            ..ForumQuery::first(forum)
        },
    )?;
    same!(posts(&tagged), Vec::<ChannelId>::new(), "none has the tag");
    let nowhere = page(
        w,
        ForumQuery {
            tags: vec![unknown()],
            ..ForumQuery::first(forum)
        },
    )?;
    same!(
        posts(&nowhere),
        Vec::<ChannelId>::new(),
        "a tag the forum hasn't: nothing"
    );
    w.me().refused(
        ConversationCommand::FetchForumPosts(ForumQuery::first(general)),
        ErrorCode::NotFound,
        forums::NO_SUCH_FORUM,
    )
}

fn set_forum_tags(w: &mut dyn World) -> Result<(), Failure> {
    let (forum, general) = a_forum(w)?;
    let made = tags(w, forum, vec![draft(" Bug "), draft("Idea")])?;
    let named: Vec<(&str, i32, ChannelId)> = made
        .iter()
        .map(|t| (t.name.as_str(), t.position, t.channel))
        .collect();
    same!(
        named,
        [("Bug", 0, forum), ("Idea", 1, forum)],
        "two tags, in order"
    );
    let bug = made
        .first()
        .map(|t| t.id)
        .ok_or_else(|| Failure::new("no Bug tag"))?;
    let kept = tags(
        w,
        forum,
        vec![TagDraft {
            id: Some(bug),
            ..draft("Bugs")
        }],
    )?;
    same!(
        kept.iter()
            .map(|t| (t.id, t.name.as_str()))
            .collect::<Vec<_>>(),
        [(bug, "Bugs")],
        "Bug renamed, Idea gone"
    );
    same!(
        page(w, ForumQuery::first(forum))?.tags,
        kept,
        "the forum's tags now"
    );
    w.me().refused(
        set(forum, vec![draft("bug"), draft("Bug")]),
        ErrorCode::Invalid,
        forums::TAG_TAKEN,
    )?;
    w.me().refused(
        set(general, vec![draft("Bug")]),
        ErrorCode::NotFound,
        forums::NO_SUCH_FORUM,
    )
}

fn update_forum_post(w: &mut dyn World) -> Result<(), Failure> {
    let (forum, _) = a_forum(w)?;
    let made = tags(w, forum, vec![draft("Bug"), draft("Idea")])?;
    let (bug, idea) = match made.as_slice() {
        [bug, idea] => (bug.id, idea.id),
        other => return Err(Failure::new(format!("two tags, got {other:?}"))),
    };
    let post = forum_post(w, forum, "Dark mode")?;
    let mut change = ForumPostChange::of(post);
    change.title = Some("  Dark theme ".into());
    change.tags = Some(vec![idea, bug]);
    change.pinned = Some(true);
    let updated = want!(
        w.me().conversation(ConversationCommand::UpdateForumPost(change))?,
        ConversationReply::ForumPostUpdated(u) => u
    );
    same!(
        (
            updated.forum,
            updated.post,
            updated.title.as_str(),
            updated.tags.clone()
        ),
        (forum, post, "Dark theme", vec![bug, idea]),
        "retitled, tagged in the forum's order"
    );
    ensure!(updated.pinned_at_ms.is_some(), "pinned: {updated:?}");
    let listed = page(w, ForumQuery::first(forum))?;
    let it = listed
        .posts
        .iter()
        .find(|p| p.thread.id == post)
        .ok_or_else(|| Failure::new("the post not listed"))?;
    same!(
        (it.title.as_str(), it.tags.clone(), it.pinned_at_ms),
        ("Dark theme", vec![bug, idea], updated.pinned_at_ms),
        "as listed"
    );
    let mut unpin = ForumPostChange::of(post);
    unpin.pinned = Some(false);
    let unpinned = want!(
        w.me().conversation(ConversationCommand::UpdateForumPost(unpin))?,
        ConversationReply::ForumPostUpdated(u) => u
    );
    same!(unpinned.pinned_at_ms, None::<i64>, "unpinned");
    w.me().refused(
        ConversationCommand::UpdateForumPost(ForumPostChange::of(unknown())),
        ErrorCode::NotFound,
        forums::NO_SUCH_POST,
    )
}
