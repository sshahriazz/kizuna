//! The grid: loading, cards, filters, sorts, failure.

use super::*;

#[test]
fn the_grid_shows_loading_then_its_cards_pinned_first() {
    let mut w = World::new();
    let mut memo = Memo::<ForumModel>::new(&w.engine, args());
    assert_eq!(memo.model().state, ForumState::Loading);
    assert!(memo.model().cards.rows.is_empty());

    let fetch = w.ask(ForumQuery::first(ideas()));
    assert_eq!(memo.model().state, ForumState::Loading, "still on its way");
    w.reply(
        fetch,
        Ok(Reply::Conversation(ConversationReply::ForumPosts(page()))),
    );
    assert_eq!(memo.refresh(&w.engine, &args()), Refresh::Changed);

    let model = memo.model();
    assert_eq!(model.state, ForumState::Ready);
    assert_eq!(model.sort, 0);
    assert!(!model.filtered);
    assert!(model.more, "the page names a next one");
    assert!(!model.loading_more);
    let titles: Vec<&str> = model.cards.rows.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(titles, ["Search as you type", "Gone", "Locked"]);
    let names: Vec<&str> = model.tags.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(
        names,
        ["Design", "Performance", "Bug", "Docs", "Mobile", "Web"]
    );
    assert!(model.tags.iter().all(|t| !t.on && !t.disabled));

    let first = &model.cards.rows[0];
    assert!(first.pinned);
    assert_eq!(first.open.thread, id("search"));
    assert_eq!(first.open.channel, ideas());
    assert_eq!(first.open.root, None, "a post's first message is its own");
    assert_eq!(
        first.tags,
        [
            CardTag {
                emoji: "🎨".into(),
                name: "Design".into()
            },
            CardTag {
                emoji: String::new(),
                name: "Performance".into()
            },
        ],
        "the forum's order"
    );
    assert_eq!(first.excerpt, "About Search as you type");
    assert_eq!(
        first.author.as_ref().map(|f| f.name.as_str()),
        Some("Noah Williams")
    );
    assert!(
        first.meta.starts_with("👍 41 · 23 replies · "),
        "{}",
        first.meta
    );
    assert!(
        first.a11y_label.starts_with(
            "Search as you type, pinned, by Noah Williams, tags: 🎨 Design, Performance, \
             23 replies, 41 votes, last active "
        ),
        "{}",
        first.a11y_label
    );
    assert_eq!(first.key, first.open.thread.to_string());
    assert_ne!(
        first.key, model.cards.rows[1].key,
        "keyed by post, not title"
    );
    assert_eq!(model.cards.rows[1].excerpt, words::FIRST_GONE);
    assert_eq!(model.cards.rows[2].excerpt, words::FIRST_UNREADABLE);
    assert!(
        model.cards.rows[1].meta.starts_with("👍 0 · 0 replies"),
        "{}",
        model.cards.rows[1].meta
    );
}

#[test]
fn the_grid_follows_its_forum_topic_only() {
    let w = World::new();
    let topics = ForumModel::topics(&w.engine, &args());
    assert!(topics.contains(&Topic::Forum(ideas())));
    assert!(topics.contains(&Topic::People));
    assert!(topics.contains(&Topic::Channels(ws())));
    assert!(!topics.contains(&Topic::Threads), "a forum isn't the inbox");
}

#[test]
fn a_filter_asks_again_and_says_when_nothing_matches() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), page());
    let model = ForumModel::build(&w.engine, &args());

    let bug = id("tag-Bug");
    let filtered = model.toggled(bug);
    assert_eq!(filtered.tags, [bug]);
    assert_eq!(filtered.sort, ForumSort::Activity);
    assert_eq!(model.toggled(bug).tags.len(), 1);

    let fetch = w.ask(filtered.clone());
    let model = ForumModel::build(&w.engine, &args());
    assert_eq!(model.state, ForumState::Loading, "a new filter starts over");
    assert!(model.filtered);
    assert!(model.tags.iter().find(|t| t.id == bug).unwrap().on);

    let empty = ForumPage {
        tags: tags(),
        ..ForumPage::default()
    };
    w.reply(
        fetch,
        Ok(Reply::Conversation(ConversationReply::ForumPosts(empty))),
    );
    let model = ForumModel::build(&w.engine, &args());
    assert_eq!(model.state, ForumState::Ready);
    assert!(model.filtered, "No posts with these tags");
    assert!(model.cards.rows.is_empty());
    assert!(!model.more);

    // Off again; and every post.
    assert!(model.toggled(bug).tags.is_empty());
    assert!(model.unfiltered().tags.is_empty());
    assert_eq!(model.unfiltered().sort, model.query.sort);
}

#[test]
fn a_sort_keeps_the_filter() {
    let mut w = World::new();
    let design = id("tag-Design");
    let query = ForumQuery {
        tags: vec![design],
        ..ForumQuery::first(ideas())
    };
    w.load(query, page());
    let model = ForumModel::build(&w.engine, &args());
    let sorted = model.sorted(ForumSort::Votes);
    assert_eq!(sorted.sort, ForumSort::Votes);
    assert_eq!(sorted.tags, [design]);
    assert_eq!(sorted.after, None);

    w.load(sorted, page());
    let model = ForumModel::build(&w.engine, &args());
    assert_eq!(model.sort, 3);
    assert_eq!(words::sort_label(words::SORTS[model.sort]), "Most votes");
}

#[test]
fn a_failed_first_page_says_why() {
    let mut w = World::new();
    let fetch = w.ask(ForumQuery::first(ideas()));
    let down: BackendError = ApiError::new(ErrorCode::Unavailable, "The server is down.")
        .with_retry_after(HOLD_MAX.saturating_mul(2))
        .into();
    w.reply(fetch, Err(down));
    let model = ForumModel::build(&w.engine, &args());
    assert_eq!(model.state, ForumState::Failed);
    assert_eq!(model.error.as_deref(), Some("The server is down."));
    assert!(!model.more_failed, "no cards show");
}

/// The server is down for longer than the engine holds a fetch: its answer at once.
fn down(words: &str) -> BackendError {
    ApiError::new(ErrorCode::Unavailable, words)
        .with_retry_after(HOLD_MAX.saturating_mul(2))
        .into()
}

#[test]
fn the_next_page_loads_at_the_end_and_a_failed_one_asks_for_itself_again() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), page());
    assert!(ForumModel::build(&w.engine, &args()).more);

    w.handle(Intent::Conversation(
        ConversationIntent::FetchMoreForumPosts { forum: ideas() },
    ));
    let (fetch, query) = w.script.fetch();
    assert!(query.after.is_some(), "the next page");
    let model = ForumModel::build(&w.engine, &args());
    assert!(model.loading_more, "Loading more posts…");
    assert_eq!(model.cards.total, 3, "the cards stay");

    w.reply(fetch, Err(down("Down.")));
    let model = ForumModel::build(&w.engine, &args());
    assert!(!model.loading_more);
    assert!(model.more_failed && !model.refresh_failed);
    assert_eq!(model.error.as_deref(), Some("Down."));

    // Try again asks for that page again.
    w.handle(Intent::Conversation(
        ConversationIntent::FetchMoreForumPosts { forum: ideas() },
    ));
    let (fetch, again) = w.script.fetch();
    assert_eq!(again, query);
    let more = ForumPage {
        posts: vec![post("old", "Old idea", 600)],
        tags: tags(),
        next: None,
    };
    w.reply(
        fetch,
        Ok(Reply::Conversation(ConversationReply::ForumPosts(more))),
    );
    let model = ForumModel::build(&w.engine, &args());
    assert_eq!(model.cards.total, 4);
    assert!(!model.more && !model.more_failed && !model.loading_more);
}

#[test]
fn the_first_page_asked_again_is_not_loading_more_and_its_failure_is_its_own() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), page());
    // As after reconnecting: the first page again, the cards still shown.
    let fetch = w.ask(ForumQuery::first(ideas()));
    let model = ForumModel::build(&w.engine, &args());
    assert_eq!(model.state, ForumState::Ready);
    assert!(!model.loading_more, "not the next page");
    w.reply(fetch, Err(down("Down.")));
    let model = ForumModel::build(&w.engine, &args());
    assert!(model.refresh_failed && !model.more_failed);
    assert_eq!(model.cards.total, 3);
}

/// `count` posts, newest first, with more after them.
fn long_page(count: usize) -> ForumPage {
    let posts: Vec<ForumPost> = (0..count)
        .map(|i| {
            post(
                &format!("p{i}"),
                &format!("Post {i}"),
                i64::try_from(i).unwrap(),
            )
        })
        .collect();
    let last = posts.last().unwrap();
    let next = Some(ForumCursor {
        pinned: false,
        key: last.last_activity_ms,
        post: last.thread.id,
    });
    ForumPage {
        posts,
        tags: tags(),
        next,
    }
}

#[test]
fn pages_go_on_past_two_hundred_cards_built_near_the_screen() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), long_page(450));
    let near_end = ForumArgs {
        window: Window::around(&(430..438), 450),
        ..args()
    };
    let model = ForumModel::build(&w.engine, &near_end);
    assert_eq!(model.cards.total, 450);
    assert!(model.more && !model.full);
    assert!(model.cards.rows.len() <= 100, "{}", model.cards.rows.len());
    assert_eq!(
        model.cards.get(449).map(|c| c.title.as_str()),
        Some("Post 449")
    );
    assert!(model.cards.get(100).is_none(), "far off: not built");
}

#[test]
fn past_a_thousand_the_grid_says_how_to_find_the_rest() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), long_page(POSTS_MAX));
    let model = ForumModel::build(&w.engine, &args());
    assert!(model.full && !model.more);
}
