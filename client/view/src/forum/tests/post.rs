//! A new post's choices, a post opened as its thread, and the composer in a forum.

use super::*;

#[test]
fn a_new_post_takes_at_most_five_tags_in_the_forums_order() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), page());

    let none = NewPostModel::build(&w.engine, &new_post_args(&[]));
    assert_eq!(none.place, "#ideas");
    assert_eq!(none.tags.len(), 6);
    assert!(none.tags.iter().all(|t| !t.on && !t.disabled));

    let five = new_post_args(&["Web", "Design", "Bug", "Docs", "Mobile"]);
    assert_eq!(five.chosen.len(), POST_TAGS_MAX);
    let model = NewPostModel::build(&w.engine, &five);
    let performance = model.tags.iter().find(|t| t.name == "Performance").unwrap();
    assert!(
        !performance.on && performance.disabled,
        "a sixth can't be chosen"
    );
    assert!(model.tags.iter().filter(|t| t.on).all(|t| !t.disabled));
    assert_eq!(
        five.toggled(id("tag-Performance")),
        five.chosen,
        "unchanged"
    );
    assert_eq!(five.toggled(id("tag-Web")).len(), 4, "one off");

    let post = five.post(&w.engine, "  Dark mode ").unwrap();
    assert_eq!(post.title, "Dark mode", "trimmed");
    let order: Vec<_> = ["Design", "Bug", "Docs", "Mobile", "Web"]
        .iter()
        .map(|n| id(&format!("tag-{n}")))
        .collect();
    assert_eq!(post.tags, order);

    // The title's rule, in the server's words, before anything is sent.
    assert_eq!(five.post(&w.engine, "   "), Err(post_rules::NO_TITLE));
    let long = "t".repeat(post_rules::POST_TITLE_MAX + 1);
    assert_eq!(five.post(&w.engine, &long), Err(post_rules::TITLE_TOO_LONG));
}

#[test]
fn a_post_opens_as_a_thread_titled_by_it_without_also_send() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), page());
    let open = ForumModel::build(&w.engine, &args()).cards.rows[0].open;
    let panel_args = PanelArgs {
        open,
        post: None,
        now: Minute::of_unix_ms(NOW_MS),
        calendar: Arc::new(Calendar::default()),
    };
    assert!(PanelModel::topics(&w.engine, &panel_args).contains(&Topic::Forum(ideas())));
    let panel = PanelModel::build(&w.engine, &panel_args);
    assert_eq!(panel.title, "Search as you type");
    assert_eq!(panel.also_send, None, "a forum takes posts only");
    assert!(panel.place_line.contains("#ideas"), "{}", panel.place_line);
    assert!(
        panel.place_line.contains("23 replies"),
        "{}",
        panel.place_line
    );
    assert_eq!(
        panel.post,
        Some(PostHead {
            title: "Search as you type".into(),
            reply_count: 23
        }),
        "what the host keeps"
    );
}

#[test]
fn a_posts_thread_keeps_its_head_when_the_store_drops_the_post() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), page());
    let open = ForumModel::build(&w.engine, &args()).cards.rows[0].open;
    let known = PanelModel::build(
        &w.engine,
        &PanelArgs {
            open,
            post: None,
            now: Minute::of_unix_ms(NOW_MS),
            calendar: Arc::new(Calendar::default()),
        },
    )
    .post;

    // Another filter: the store shows other posts (none yet).
    let bugs = ForumQuery {
        tags: vec![id("tag-Bug")],
        ..ForumQuery::first(ideas())
    };
    w.ask(bugs);
    let kept = PanelArgs {
        open,
        post: known,
        now: Minute::of_unix_ms(NOW_MS),
        calendar: Arc::new(Calendar::default()),
    };
    let panel = PanelModel::build(&w.engine, &kept);
    assert_eq!(panel.post, None, "the store doesn't show it");
    assert_eq!(panel.title, "Search as you type", "the last known");
    assert!(
        panel.place_line.contains("23 replies"),
        "{}",
        panel.place_line
    );

    // Opened with nothing known (the threads inbox): "Thread".
    let unknown = PanelArgs { post: None, ..kept };
    assert_eq!(PanelModel::build(&w.engine, &unknown).title, "Thread");
}

#[test]
fn a_sent_post_is_followed_until_the_server_has_it() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), page());
    let args = new_post_args(&["Design"]);
    let post = args.post(&w.engine, "Offline mode").unwrap();
    let (local, sent) = w.post(post);
    let sending = NewPostArgs {
        sent: Some(local),
        ..args.clone()
    };
    assert!(NewPostModel::topics(&w.engine, &sending).contains(&Topic::Messages(ideas())));
    let mut memo = Memo::<NewPostModel>::new(&w.engine, sending.clone());
    assert_eq!(memo.model().state, PostState::Sending);
    assert_eq!(
        NewPostModel::build(&w.engine, &args).state,
        PostState::Writing
    );

    w.posted(sent);
    assert_eq!(memo.refresh(&w.engine, &sending), Refresh::Changed);
    assert_eq!(memo.model().state, PostState::Posted);
}

#[test]
fn a_refused_post_says_why_and_goes_again_or_is_discarded() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), page());
    let args = new_post_args(&[]);
    let (local, sent) = w.post(args.post(&w.engine, "Offline mode").unwrap());
    let refused: BackendError = ApiError::new(ErrorCode::Forbidden, "You can't post here.").into();
    w.reply(sent, Err(refused));
    let sending = NewPostArgs {
        sent: Some(local),
        ..args
    };
    assert_eq!(
        NewPostModel::build(&w.engine, &sending).state,
        PostState::Failed("You can't post here.".into())
    );
    assert_eq!(
        words::post_failed("You can't post here."),
        "Couldn't post. You can't post here."
    );

    // Try again: on its way again, under the same key.
    w.handle(Intent::RetryMessage { local });
    assert_eq!(
        NewPostModel::build(&w.engine, &sending).state,
        PostState::Sending
    );
    let again = w.script.last_send();
    assert_eq!(again, sent, "the same command, so never posted twice");
    let refused: BackendError = ApiError::new(ErrorCode::Forbidden, "Still no.").into();
    w.reply(again, Err(refused));

    // Discard: gone; the host writes again (the title and tags are its own).
    w.handle(Intent::DiscardMessage { local });
    assert!(w.engine.messages().outgoing_message(local).is_none());
}

#[test]
fn the_composer_asks_for_a_post_in_a_forum_and_a_reply_in_one() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), page());
    let in_forum = ComposerArgs {
        workspace: Some(ws()),
        channel: ideas(),
        mode: composer::Mode::Write,
        edit_in: None,
        now: Moment::ZERO,
    };
    assert_eq!(
        ComposerModel::build(&w.engine, &in_forum).placeholder,
        composer::words::WRITE_POST
    );
    let in_post = ComposerArgs {
        channel: id("search"),
        ..in_forum
    };
    assert!(ComposerModel::topics(&w.engine, &in_post).contains(&Topic::Forum(ideas())));
    assert_eq!(
        ComposerModel::build(&w.engine, &in_post).placeholder,
        composer::words::REPLY
    );
}

#[test]
fn a_post_a_moderator_rejected_says_why_and_can_only_be_discarded() {
    let mut w = World::new();
    w.load(ForumQuery::first(ideas()), page());
    let args = new_post_args(&[]);
    let (local, sent) = w.post(args.post(&w.engine, "Offline mode").unwrap());
    let held = kizuna_client_core::backend::HeldId::from_bytes([7; 16]);
    let reply = MessagingReply::MessageHeld {
        id: held,
        created_at_ms: NOW_MS,
    };
    w.reply(sent, Ok(Reply::Messaging(reply)));
    let sending = NewPostArgs {
        sent: Some(local),
        ..args
    };
    assert_eq!(
        NewPostModel::build(&w.engine, &sending).state,
        PostState::Held
    );

    let decided = kizuna_client_core::backend::HeldMessage {
        id: held,
        workspace: ws(),
        channel: ideas(),
        author: ada(),
        text: None,
        reply_to: None,
        matched: "spam".into(),
        status: kizuna_client_core::backend::HeldStatus::Rejected,
        held_at_ms: NOW_MS,
        decided_by: Some(noah()),
        decided_at_ms: Some(NOW_MS),
        reason: "Off topic.".into(),
        message: None,
    };
    w.say(Push::HeldMessageUpdated(Box::new(decided)));
    assert_eq!(
        NewPostModel::build(&w.engine, &sending).state,
        PostState::Rejected("Off topic.".into()),
        "not Failed: nothing to try again"
    );
    assert_eq!(
        words::post_rejected("Off topic."),
        "A moderator didn't approve this post. Off topic."
    );
    assert_eq!(words::post_rejected(""), words::POST_REJECTED);

    // Discard is all there is.
    w.handle(Intent::DiscardMessage { local });
    assert!(w.engine.messages().outgoing_message(local).is_none());
}
