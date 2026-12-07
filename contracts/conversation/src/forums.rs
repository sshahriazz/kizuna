//! Forums (slice 9.5): the payloads of
//! `proto/kizuna/conversation/v1/forums.proto` (the op table is there) and
//! the rules the apps and the server both check.

use kizuna_contract_envelope::text::line;

pub use super::generated::{
    FetchForumPosts, ForumCursor, ForumPost, ForumPostUpdated, ForumPosts, ForumSort, ForumTag,
    ForumTags, SetForumTags, TagIds, ThreadCreated, UpdateForumPost,
};

/// `Command.type`: [`FetchForumPosts`] → [`ForumPosts`] (see the forum).
pub const FETCH_FORUM_POSTS: &str = "conversation.fetch_forum_posts";
/// `Command.type`: [`SetForumTags`] → [`ForumTags`] (manage the forum).
pub const SET_FORUM_TAGS: &str = "conversation.set_forum_tags";
/// `Command.type`: [`UpdateForumPost`] → [`ForumPostUpdated`].
pub const UPDATE_FORUM_POST: &str = "conversation.update_forum_post";
/// `Event.type`: [`ThreadCreated`], a new post.
pub const THREAD_CREATED: &str = "conversation.thread_created";
/// `Event.type`: [`ForumPostUpdated`].
pub const FORUM_POST_UPDATED: &str = "conversation.forum_post_updated";
/// `Event.type`: [`ForumTags`].
pub const FORUM_TAGS_UPDATED: &str = "conversation.forum_tags_updated";
/// [`ForumPosts`] as the reply's `Any`.
pub const FORUM_POSTS_TYPE: &str = "type.googleapis.com/kizuna.conversation.v1.ForumPosts";
/// [`ForumTags`] as the reply's `Any`.
pub const FORUM_TAGS_TYPE: &str = "type.googleapis.com/kizuna.conversation.v1.ForumTags";
/// [`ForumPostUpdated`] as the reply's `Any`.
pub const FORUM_POST_UPDATED_TYPE: &str =
    "type.googleapis.com/kizuna.conversation.v1.ForumPostUpdated";

/// Posts per page when the caller doesn't say.
pub const FORUM_PAGE_DEFAULT: u32 = 30;
/// At most this many posts per page.
pub const FORUM_PAGE_MAX: u32 = 100;
/// The most tags a forum has.
pub const FORUM_TAGS_MAX: usize = 20;
/// The most tags on one post.
pub const POST_TAGS_MAX: usize = 5;
/// The longest tag name, in characters.
pub const FORUM_TAG_NAME_MAX: usize = 32;
/// The longest tag emoji, in characters.
pub const FORUM_TAG_EMOJI_MAX: usize = 32;
/// The longest post title, in characters.
pub const POST_TITLE_MAX: usize = 100;
/// A vote on a post: this reaction on its first message.
pub const VOTE_EMOJI: &str = "👍";

/// An empty title.
pub const NO_TITLE: &str = "Give the post a title.";
/// Past [`POST_TITLE_MAX`].
pub const TITLE_TOO_LONG: &str = "Keep the title to 100 characters or fewer.";
/// A new post somewhere that isn't a forum.
pub const NOT_A_FORUM: &str = "Posts go in a forum channel.";
/// A plain message sent to a forum.
pub const START_A_POST: &str = "In a forum, start a post.";
/// A tag that isn't the forum's (or a malformed one).
pub const NO_SUCH_TAG: &str = "That tag isn't in this forum.";
/// Past [`POST_TAGS_MAX`].
pub const TOO_MANY_POST_TAGS: &str = "A post takes at most 5 tags.";
/// Past [`FORUM_TAGS_MAX`].
pub const TOO_MANY_TAGS: &str = "A forum has at most 20 tags.";
/// An empty tag name.
pub const NO_TAG_NAME: &str = "Give the tag a name.";
/// Past [`FORUM_TAG_NAME_MAX`].
pub const TAG_NAME_TOO_LONG: &str = "Keep the tag to 32 characters or fewer.";
/// Past [`FORUM_TAG_EMOJI_MAX`].
pub const TAG_EMOJI_TOO_LONG: &str = "Use a single emoji.";
/// Two tags of one name.
pub const TAG_TAKEN: &str = "Each tag needs its own name.";
/// No such forum, or not the caller's to see (one answer).
pub const NO_SUCH_FORUM: &str = "That forum isn't there any more.";
/// No such post, or not the caller's to see (one answer).
pub const NO_SUCH_POST: &str = "That post isn't there any more.";
/// Changing a post that isn't theirs, or pinning, without manage.
pub const CANT_CHANGE_POST: &str = "Only its author or a forum manager can change this post.";
/// Setting the tags without manage on the forum.
pub const NO_MANAGE_FORUM: &str = "You can't manage this forum's tags.";

/// A post title as kept: trimmed, one line, not empty.
///
/// # Errors
/// [`NO_TITLE`], [`TITLE_TOO_LONG`], or what [`line`] refuses.
pub fn post_title(raw: &str) -> Result<String, &'static str> {
    let title = line(raw, POST_TITLE_MAX, TITLE_TOO_LONG)?;
    if title.is_empty() {
        return Err(NO_TITLE);
    }
    Ok(title)
}

/// A tag's name and emoji as kept: trimmed lines; the name not empty.
///
/// # Errors
/// [`NO_TAG_NAME`], [`TAG_NAME_TOO_LONG`], [`TAG_EMOJI_TOO_LONG`], or
/// what [`line`] refuses.
pub fn tag(name: &str, emoji: &str) -> Result<(String, String), &'static str> {
    let name = line(name, FORUM_TAG_NAME_MAX, TAG_NAME_TOO_LONG)?;
    if name.is_empty() {
        return Err(NO_TAG_NAME);
    }
    let emoji = line(emoji, FORUM_TAG_EMOJI_MAX, TAG_EMOJI_TOO_LONG)?;
    Ok((name, emoji))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_and_tags_are_trimmed_lines() {
        assert_eq!(post_title("  Dark mode "), Ok("Dark mode".into()));
        assert_eq!(post_title("  "), Err(NO_TITLE));
        assert_eq!(
            post_title(&"a".repeat(POST_TITLE_MAX + 1)),
            Err(TITLE_TOO_LONG)
        );
        assert_eq!(tag(" Design ", ""), Ok(("Design".into(), String::new())));
        assert_eq!(tag("", "🎨"), Err(NO_TAG_NAME));
        assert_eq!(
            tag(&"a".repeat(FORUM_TAG_NAME_MAX + 1), ""),
            Err(TAG_NAME_TOO_LONG)
        );
        assert!(tag("two\nlines", "").is_err());
    }
}
